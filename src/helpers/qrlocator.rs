use std::collections::HashMap;
use std::sync::Arc;

use crate::error::Error;
use crate::helpers::{Grid, Homography, Luma, Mirrored, Point, Processor, QRCode, RGB, Raster};
use crate::kernels::QRLocatorKernels;
use mibri::kernel::{Float, UInt2};
use mibri::{Buffer, Invocation};

/// Calls a method with the numbers that the device computes with.
macro_rules! in_reals {
    ($processor:expr, $owner:ident $access:tt $name:ident ($($argument:expr),* $(,)?)) => {
        if $processor.has_float64() {
            $owner $access $name::<f64>($($argument),*)
        } else {
            $owner $access $name::<f32>($($argument),*)
        }
    };
}

/// A pattern of concentric squares, and where to look for it.
struct QRPattern<'a> {
    /// By distance from the center, which modules are dark.
    rings: &'a [bool],
    /// The matching modules from which on it is taken as found.
    least: usize,
    /// Where its center should be, in modules, and how far away it may be.
    expected: Point,
    reach: i32,
}

/// Where a QR code is in an image.
#[derive(Clone, Copy, Debug)]
pub struct QRLocation {
    /// The size in modules.
    pub size: usize,
    /// The map from module coordinates (x right, y down, from the outer
    /// corner of the top left module) to pixels.
    pub transform: Homography,
    /// Whether the dark modules are the lighter ones.
    pub inverted: bool,
}

impl QRLocation {
    /// Locations whose corners all differ by less than this many modules show the same colors.
    pub const SAME: f64 = 0.1;

    /// The four corners of the symbol in pixels; `None` if one is at infinity.
    pub fn corners(&self) -> Option<[Point; 4]> {
        let far = self.size as f64;
        let mut out = [(0.0, 0.0), (far, 0.0), (0.0, far), (far, far)];
        for corner in &mut out {
            *corner = self.transform.apply(corner.0, corner.1).ok()?;
        }
        Some(out)
    }

    /// Whether this is the other location seen in a mirror: the same place
    /// with rows and columns exchanged.
    pub fn mirrors(&self, other: &QRLocation) -> bool {
        self.size == other.size && self.transform == other.transform.transposed()
    }

    /// Whether reading at either location gives about the same colors.
    pub fn is_near(&self, other: &QRLocation) -> bool {
        let (Some(a), Some(b)) = (self.corners(), other.corners()) else {
            return false;
        };
        let distance = |(x0, y0): Point, (x1, y1): Point| (x1 - x0).hypot(y1 - y0);
        let module = distance(a[0], a[1]).min(distance(a[0], a[2])) / self.size as f64;
        self.size == other.size
            && self.inverted == other.inverted
            && a.into_iter()
                .zip(b)
                .all(|(a, b)| distance(a, b) < Self::SAME * module)
    }
}

/// A finder pattern candidate.
#[derive(Clone, Copy, Debug)]
pub struct QRFinder {
    /// The center in pixels.
    pub x: f64,
    pub y: f64,
    /// The module size estimated there, in pixels.
    pub module: f64,
    /// The number of scan lines that crossed it; 0 for one that was not seen
    /// whole, but follows from the others.
    pub hits: u32,
}

impl QRFinder {
    fn distance(&self, other: &QRFinder) -> f64 {
        (other.x - self.x).hypot(other.y - self.y)
    }
}

/// Two finder patterns that may belong to one symbol.
struct QRPair {
    a: QRFinder,
    b: QRFinder,
    /// The module size of each along the line between them.
    modules: [f64; 2],
    /// The mean of both.
    module: f64,
    /// The size in modules, if they are side by side or on the diagonal.
    size: f64,
}

impl QRPair {
    /// On the diagonal, the module size and the distance both look larger by the same factor.
    const DIAGONAL: f64 = std::f64::consts::FRAC_1_SQRT_2;

    /// `None` if they cannot belong together.
    fn new(locator: &QRLocator, a: QRFinder, b: QRFinder) -> Option<QRPair> {
        let least = a.module.min(b.module);
        let distance = a.distance(&b);
        if distance < 9.0 * least || a.module.max(b.module) > 1.5 * least {
            return None;
        }
        let modules = [locator.span(&a, &b), locator.span(&b, &a)];
        let module = (modules[0] + modules[1]) / 2.0;
        let size = distance / module + 7.0;
        (size <= QRLocator::MAX_ESTIMATE).then_some(QRPair {
            a,
            b,
            modules,
            module,
            size,
        })
    }

    /// Both finder patterns with the sides that their modules have if they
    /// are side by side, and then if they are on the diagonal.
    fn axes(&self) -> [(QRFinder, Point, Point); 4] {
        let distance = self.a.distance(&self.b);
        let unit = (
            (self.b.x - self.a.x) / distance,
            (self.b.y - self.a.y) / distance,
        );
        let scale = Self::DIAGONAL;
        let turned = ((unit.0 - unit.1) * scale, (unit.0 + unit.1) * scale);
        let sides = |finder: QRFinder, module: f64, (x, y): Point, scale: f64| {
            let (x, y) = (x * module * scale, y * module * scale);
            (finder, (x, y), (-y, x))
        };
        let [first, second] = self.modules;
        [
            sides(self.a, first, unit, 1.0),
            sides(self.b, second, unit, 1.0),
            sides(self.a, first, turned, scale),
            sides(self.b, second, turned, scale),
        ]
    }
}

/// Finds QR codes in an image, in both polarities and any orientation.
///
/// A pixel counts as dark (in the sense of the standard) if it lies further
/// than the threshold on the way from the background to the darkest value
/// around it, so values in between, such as the layers of an RCQR, count as
/// light. Between the centers of pixels the brightness is interpolated, which
/// places edges more finely than whole pixels.
#[derive(Clone, Debug)]
pub struct QRLocator {
    luma: Arc<Luma>,
    inverted: bool,
    tile: usize,
    columns: usize,
    /// For each tile, the luma from which (inverted) or up to which a pixel is dark.
    limits: Mirrored<i32>,
    finders: Vec<QRFinder>,
}

impl QRLocator {
    /// Beyond the middle: composites of layers may reach it (spec/v1.md section 4).
    pub const THRESHOLDS: [f64; 3] = [0.6, 0.75, 0.45];
    pub const TILES: usize = 16;
    pub const MIN_CONTRAST: i32 = 24;
    /// A finder pattern is three modules high at its center, so a real one is crossed more than once.
    pub const MIN_HITS: u32 = 2;
    /// Side of the cells, in pixels, by which candidates are looked up.
    const CELL: i64 = 32;
    /// Smaller modules, in pixels, cannot be told apart.
    pub const MIN_MODULE: f64 = 1.0;
    pub const MAX_FINDERS: usize = 12;
    pub const MAX_TRIPLES: usize = 10;
    /// The most symbols of which one finder pattern is missing.
    pub const MAX_PAIRS: usize = 10;
    pub const SCAN_LINES: usize = 400;
    /// The largest size estimated for a symbol, in modules; it has 177 at most.
    pub const MAX_ESTIMATE: f64 = 200.0;
    /// By distance from the center, whether the modules around it are dark.
    const FINDER: [bool; 5] = [true, true, false, true, false];
    const ALIGNMENT: [bool; 3] = [true, false, true];
    /// The matching modules, of 81 and 25, from which on a pattern is taken as found.
    const FINDER_MATCHES: usize = 60;
    const ALIGNMENT_MATCHES: usize = 22;
    /// Modules with sides below this many pixels share so many of them that
    /// their colors have to be separated.
    pub const MIXED_SIDE: f64 = 2.0;
    const REFINE_ROUNDS: usize = 8;
    const MIXED_POINTS: usize = 4;
    const MIXED_ROUNDS: usize = 6;
    /// The places for a pattern that are compared first. It mostly is where it should be.
    const NEAR_PLACES: usize = 64;
    /// The candidates per scan line for which there is room at first.
    const ROOM: usize = 16;
    /// The most candidates for which there is room at first. More are rare in a real image.
    const MAX_ROOM: usize = 1 << 16;

    /// Uses [`Self::THRESHOLDS`]' first value if `threshold` is not between 0 and 1.
    pub fn new(raster: &Raster, inverted: bool, threshold: f64) -> Result<QRLocator, Error> {
        Self::from_luma(Arc::new(raster.to_luma()?), inverted, threshold)
    }

    /// The same as [`Self::new`], for several locators that share an image.
    pub fn from_luma(luma: Arc<Luma>, inverted: bool, threshold: f64) -> Result<QRLocator, Error> {
        let threshold = if threshold > 0.0 && threshold < 1.0 {
            threshold
        } else {
            Self::THRESHOLDS[0]
        };
        let tile = luma.width().max(luma.height()).div_ceil(Self::TILES).max(8);
        let mut locator = QRLocator {
            inverted,
            tile,
            columns: luma.width().div_ceil(tile),
            limits: Self::tile_limits(&luma, inverted, threshold, tile)?,
            finders: Vec::new(),
            luma,
        };
        locator.finders = locator.search()?;
        Ok(locator)
    }

    /// Yields the possible places of QR codes, the likelier ones first.
    ///
    /// Symbols with three finder patterns come first, then those of which
    /// one is covered. A place that is about the same as an earlier one is
    /// left out. An error, which only a failure of the device can be, is the last.
    pub fn locate(
        raster: &Raster,
    ) -> Result<impl Iterator<Item = Result<QRLocation, Error>> + use<>, Error> {
        let luma = Arc::new(raster.to_luma()?);
        let luma_side = luma.width().min(luma.height());
        let kinds = Self::THRESHOLDS
            .into_iter()
            .flat_map(|threshold| [(threshold, false), (threshold, true)])
            // An image with less than one pixel per module shows none.
            .filter(move |_| luma_side as f64 >= Self::MIN_MODULE * QRCode::MIN_SIZE as f64);
        let mut locators = Vec::new();
        let mut known: Vec<QRLocation> = Vec::new();
        let places = kinds.map(Some).chain([None]).flat_map(
            move |kind| -> Box<dyn Iterator<Item = Result<QRLocation, Error>>> {
                match kind {
                    Some((threshold, inverted)) => {
                        match Self::from_luma(luma.clone(), inverted, threshold) {
                            Ok(locator) => {
                                if locator.finders.len() >= 2 {
                                    locators.push(locator.clone());
                                }
                                Box::new(locator.into_locations())
                            }
                            Err(e) => Box::new(std::iter::once(Err(e))),
                        }
                    }
                    None => Box::new(
                        std::mem::take(&mut locators)
                            .into_iter()
                            .flat_map(Self::into_partial_locations),
                    ),
                }
            },
        );
        let places = places.filter(move |location| {
            let Ok(location) = location else {
                return true;
            };
            let new = !known.iter().any(|other| location.is_near(other));
            if new {
                known.push(*location);
            }
            new
        });
        let mut failed = false;
        Ok(places.take_while(move |location| !std::mem::replace(&mut failed, location.is_err())))
    }

    fn tile_limits(
        luma: &Luma,
        inverted: bool,
        threshold: f64,
        tile: usize,
    ) -> Result<Mirrored<i32>, Error> {
        let processor = Processor::shared()?;
        let tiles = [luma.width().div_ceil(tile), luma.height().div_ceil(tile)];
        // By the difference between the brightest and the darkest pixel, so that every
        // device rounds alike.
        let ways: Vec<i32> = (0..256)
            .map(|difference| (f64::from(difference) * threshold).ceil() as i32)
            .collect();
        let ranges = processor.buffer(tiles[0] * tiles[1])?;
        let limits = processor.buffer(tiles[0] * tiles[1])?;
        let size = [Processor::count(tiles[0])?, Processor::count(tiles[1])?];
        let mut commands = processor.commands();
        let kernel = QRLocatorKernels::tile_ranges(
            luma.buffer()?,
            Processor::count(luma.width())?,
            Processor::count(luma.height())?,
            Processor::count(tile)?,
            Processor::count((tile / 24).max(1))?,
            &ranges,
        );
        commands.dispatch(kernel, size)?;
        let kernel = QRLocatorKernels::tile_limits(
            &ranges,
            &processor.upload(&ways)?,
            Self::MIN_CONTRAST as u32,
            u32::from(inverted),
            &limits,
        );
        commands.dispatch(kernel, size)?;
        commands.submit()?;
        Mirrored::from_buffer(limits)
    }

    /// The luma from which (inverted) or up to which a pixel is dark; `None` outside the image.
    fn limit(&self, x: i64, y: i64) -> Option<i32> {
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        if x >= self.luma.width() || y >= self.luma.height() {
            return None;
        }
        Some(self.limits[y / self.tile * self.columns + x / self.tile])
    }

    fn dark_at(&self, (x, y): Point) -> bool {
        self.limit(x.floor() as i64, y.floor() as i64)
            .is_some_and(|limit| {
                let (value, limit) = (self.luma.at(x, y), f64::from(limit));
                if self.inverted {
                    value >= limit
                } else {
                    value <= limit
                }
            })
    }

    // Finder patterns

    /// The finder pattern candidates, those crossed most often first.
    pub fn finders(&self) -> &[QRFinder] {
        &self.finders
    }

    fn search(&self) -> Result<Vec<QRFinder>, Error> {
        let processor = Processor::shared()?;
        let step = (self.luma.height() / Self::SCAN_LINES).max(1);
        let mut found = in_reals!(processor, self.scan(processor, step))?;
        if found.len() < 3 && step > 1 {
            found = in_reals!(processor, self.scan(processor, 1))?;
        }
        found.sort_by_key(|finder| std::cmp::Reverse(finder.hits));
        found.truncate(Self::MAX_FINDERS);
        Ok(found)
    }

    /// The candidates crossed by at least [`Self::MIN_HITS`] of the lines `step` pixels apart.
    fn scan<T: Float>(&self, processor: &Processor, step: usize) -> Result<Vec<QRFinder>, Error> {
        let lines = (self.luma.height() - step / 2).div_ceil(step);
        let mut room = (lines * Self::ROOM).min(Self::MAX_ROOM);
        let (places, values) = loop {
            let count = processor.upload(&[0u32])?;
            let places = processor.buffer::<UInt2>(room)?;
            let values = processor.buffer::<T>(room * 3)?;
            let kernel = QRLocatorKernels::scan(
                self.luma.buffer()?,
                self.limits.buffer()?,
                Processor::count(self.luma.width())?,
                Processor::count(self.luma.height())?,
                Processor::count(self.tile)?,
                u32::from(self.inverted),
                Processor::count(step)?,
                T::from_f64(Self::MIN_MODULE),
                &count,
                &places,
                &values,
            );
            processor.run(kernel, Processor::count(lines)?)?;
            let count = count.read()?[0] as usize;
            if count == 0 {
                return Ok(Vec::new());
            }
            if count <= room {
                let values = Processor::read_reals(&values.slice(..count * 3))?;
                break (places.slice(..count).read()?, values);
            }
            room = count;
        };
        // The device finds them in any order, and that in which they are merged matters.
        let mut order: Vec<usize> = (0..places.len()).collect();
        order.sort_unstable_by_key(|&i| (places[i].x(), places[i].y()));
        let mut found: Vec<QRFinder> = Vec::new();
        let mut cells = HashMap::new();
        for i in order {
            let new = QRFinder {
                x: values[i * 3],
                y: values[i * 3 + 1],
                module: values[i * 3 + 2],
                hits: 1,
            };
            Self::merge(&mut found, &mut cells, new);
        }
        found.retain(|finder| finder.hits >= Self::MIN_HITS);
        Ok(found)
    }

    /// Adds `new` to the candidate at its place, or to `found` if there is none.
    ///
    /// `cells` holds the indexes of the candidates that reach into each cell
    /// of the image, so that only those nearby are compared.
    fn merge(
        found: &mut Vec<QRFinder>,
        cells: &mut HashMap<(i64, i64), Vec<usize>>,
        new: QRFinder,
    ) {
        let cell = |value: f64| (value.floor() as i64).div_euclid(Self::CELL);
        let near = cells.get(&(cell(new.x), cell(new.y)));
        let same = near.into_iter().flatten().copied().find(|&i| {
            let old = &found[i];
            (old.x - new.x).abs().max((old.y - new.y).abs()) < 2.0 * old.module
        });
        let Some(same) = same else {
            let reach = 2.0 * new.module;
            for column in cell(new.x - reach)..=cell(new.x + reach) {
                for row in cell(new.y - reach)..=cell(new.y + reach) {
                    cells.entry((column, row)).or_default().push(found.len());
                }
            }
            found.push(new);
            return;
        };
        let old = &mut found[same];
        let hits = f64::from(old.hits);
        let total = hits + 1.0;
        old.x = (old.x * hits + new.x) / total;
        old.y = (old.y * hits + new.y) / total;
        old.module = (old.module * hits + new.module) / total;
        old.hits += 1;
    }

    // Symbols

    /// Yields the possible places of QR codes of this polarity with three
    /// finder patterns, the likelier ones first.
    pub fn into_locations(self) -> impl Iterator<Item = Result<QRLocation, Error>> {
        let mut triples = Vec::new();
        for (i, &corner) in self.finders.iter().enumerate() {
            for (j, &a) in self.finders.iter().enumerate() {
                for (k, &b) in self.finders.iter().enumerate().skip(j + 1) {
                    if i == j || i == k {
                        continue;
                    }
                    if let Some(score) = Self::triple_score(&corner, &a, &b) {
                        triples.push((score, [corner, a, b]));
                    }
                }
            }
        }
        triples.sort_by(|a, b| a.0.total_cmp(&b.0));
        triples.truncate(Self::MAX_TRIPLES);
        triples
            .into_iter()
            .flat_map(move |(_, triple)| self.fit_both(triple))
    }

    /// Yields the possible places of QR codes of this polarity of which only
    /// two finder patterns are seen, the likelier ones first.
    ///
    /// The third one is searched for where the other two and their timing
    /// patterns place it, and may be covered entirely.
    pub fn into_partial_locations(self) -> impl Iterator<Item = Result<QRLocation, Error>> {
        let (triples, problem) = match self.partial_triples() {
            Ok(triples) => (triples, None),
            Err(e) => (Vec::new(), Some(Err(e))),
        };
        let places = triples.into_iter().flat_map(move |triple| {
            // Only searched for once it is needed, as that takes far longer than the rest.
            let fits = match self.uncover(triple) {
                Ok(triples) => triples,
                Err(e) => return vec![Err(e)],
            };
            fits.into_iter()
                .flat_map(|triple| self.fit_both(triple))
                .collect()
        });
        places.chain(problem)
    }

    /// The likeliest triples that two of the finder patterns can belong to.
    fn partial_triples(&self) -> Result<Vec<[QRFinder; 3]>, Error> {
        let mut pairs = Vec::new();
        let mut axes = Vec::new();
        for (i, a) in self.finders.iter().enumerate() {
            for b in &self.finders[..i] {
                if let Some(pair) = QRPair::new(self, *a, *b) {
                    axes.extend(pair.axes());
                    pairs.push(pair);
                }
            }
        }
        let scores = self.resemblances(&axes)?;
        let mut triples: Vec<(usize, [QRFinder; 3])> = pairs
            .iter()
            .zip(scores.chunks(4))
            .flat_map(|(pair, scores)| {
                self.complete(pair, scores[0] + scores[1], scores[2] + scores[3])
            })
            .collect();
        // Stable: of equal scores, the finder patterns crossed more often come first.
        triples.sort_by_key(|&(score, _)| std::cmp::Reverse(score));
        triples.truncate(Self::MAX_PAIRS);
        Ok(triples.into_iter().map(|(_, triple)| triple).collect())
    }

    /// The symbols with these finder patterns: the corner, and the other two
    /// in any order. Each is followed by the same ones moved to where they fit best.
    fn fit_both(
        &self,
        [corner, a, b]: [QRFinder; 3],
    ) -> impl Iterator<Item = Result<QRLocation, Error>> + use<> {
        let turn = (a.x - corner.x) * (b.y - corner.y) - (a.y - corner.y) * (b.x - corner.x);
        let (right, bottom) = if turn > 0.0 { (a, b) } else { (b, a) };
        let (fits, problem) = match self.fit(&corner, &right, &bottom) {
            Ok(fits) => (fits, None),
            Err(e) => (Vec::new(), Some(Err(e))),
        };
        let refined = (!fits.is_empty()).then(|| (self.clone(), fits.clone()));
        // Only computed if the places as they are cannot be read.
        let refined = refined.into_iter().flat_map(|(locator, fits)| {
            fits.into_iter()
                .map(move |location| locator.refine(&location))
        });
        // The patterns are the same in a mirrored symbol, whose rows are the columns seen.
        let places = fits.into_iter().map(Ok).chain(refined);
        let places = places.flat_map(|location| {
            let mirrored = location.map(|location| QRLocation {
                transform: location.transform.transposed(),
                ..location
            });
            // An error is not needed twice.
            [Some(location), mirrored.ok().map(Ok)]
        });
        places.flatten().chain(problem)
    }

    /// The triples (the corner first) that two finder patterns can belong
    /// to, with the number of modules of the two that are as they should be.
    /// The third one is where it should be, whether it is seen there or not.
    ///
    /// `beside` and `across` are these numbers if the two are side by side,
    /// and if they are on the diagonal.
    fn complete(&self, pair: &QRPair, beside: usize, across: usize) -> Vec<(usize, [QRFinder; 3])> {
        let QRPair {
            ref a,
            ref b,
            module,
            size,
            ..
        } = *pair;
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let mut out = Vec::new();
        // Side by side: the third one is beside either of them.
        if beside >= 2 * Self::FINDER_MATCHES {
            for sign in [1.0, -1.0] {
                let (x, y) = (-dy * sign, dx * sign);
                let side = QRFinder {
                    x: a.x + x,
                    y: a.y + y,
                    module,
                    hits: 0,
                };
                if self.alternates(a, b, &side, size) {
                    for (corner, other) in [(a, b), (b, a)] {
                        let third = QRFinder {
                            x: corner.x + x,
                            y: corner.y + y,
                            ..side
                        };
                        out.push((beside, [*corner, *other, third]));
                    }
                }
            }
        }
        // On the diagonal: the third one is the corner between them.
        if across >= 2 * Self::FINDER_MATCHES {
            for sign in [1.0, -1.0] {
                let corner = QRFinder {
                    x: (a.x + b.x - dy * sign) / 2.0,
                    y: (a.y + b.y + dx * sign) / 2.0,
                    module: module * QRPair::DIAGONAL,
                    hits: 0,
                };
                if self.alternates(&corner, a, b, size) && self.alternates(&corner, b, a, size) {
                    out.push((across, [corner, *a, *b]));
                }
            }
        }
        out
    }

    /// Finder patterns of which one is not seen, with that one where the
    /// modules look like one, and as it is given, as what covers it may look
    /// like one elsewhere.
    fn uncover(&self, triple: [QRFinder; 3]) -> Result<Vec<[QRFinder; 3]>, Error> {
        let [corner, a, _] = triple;
        let Some(hidden) = triple.iter().position(|finder| finder.hits == 0) else {
            return Ok(vec![triple]);
        };
        let finder = triple[hidden];
        // The one on the same side of the symbol. The pattern looks the same from all four sides.
        let neighbor = if hidden == 0 { a } else { corner };
        let distance = finder.distance(&neighbor);
        let scale = finder.module / distance;
        let (x, y) = (
            (neighbor.x - finder.x) * scale,
            (neighbor.y - finder.y) * scale,
        );
        let place = self.pattern(
            &Homography::from_axes((finder.x, finder.y), (x, y), (-y, x)),
            &QRPattern {
                rings: &Self::FINDER,
                least: Self::FINDER_MATCHES,
                expected: (0.0, 0.0),
                reach: ((distance / finder.module + 7.0) / 5.0).max(4.0) as i32,
            },
        );
        let (x, y) = match place {
            Ok(Some(place)) => place,
            Err(e) if e.is_of_device() => return Err(e),
            _ => return Ok(vec![triple]),
        };
        let mut found = triple;
        found[hidden] = QRFinder { x, y, ..finder };
        if finder.distance(&found[hidden]) < finder.module / 2.0 {
            return Ok(vec![found]);
        }
        Ok(vec![found, triple])
    }

    /// For each finder pattern, whose modules have these sides, the number of
    /// modules, of 81, that are as they should be.
    fn resemblances(&self, finders: &[(QRFinder, Point, Point)]) -> Result<Vec<usize>, Error> {
        let maps: Vec<Homography> = finders
            .iter()
            .map(|(finder, right, down)| Homography::from_axes((finder.x, finder.y), *right, *down))
            .collect();
        let (places, expected) = Self::squares(&Self::FINDER);
        let centers = vec![(0.0, 0.0); maps.len()];
        let matches = self.agreeing(&maps, &centers, &places, &expected, 0)?;
        Ok(matches
            .into_iter()
            .map(|matches| matches.unwrap_or(0))
            .collect())
    }

    /// How far three finders are from a right-angled corner; `None` if too far.
    fn triple_score(corner: &QRFinder, a: &QRFinder, b: &QRFinder) -> Option<f64> {
        let (ax, ay) = (a.x - corner.x, a.y - corner.y);
        let (bx, by) = (b.x - corner.x, b.y - corner.y);
        let lengths = (ax.hypot(ay), bx.hypot(by));
        let least = corner.module.min(a.module).min(b.module);
        let most = corner.module.max(a.module).max(b.module);
        // 14 modules at least, which look like 9.9 at 45 degrees.
        if lengths.0.min(lengths.1) < 9.0 * least || most > 2.0 * least {
            return None;
        }
        let cosine = (ax * bx + ay * by).abs() / (lengths.0 * lengths.1);
        let ratio = lengths.0.max(lengths.1) / lengths.0.min(lengths.1);
        if cosine > 0.4 || ratio > 1.8 {
            return None;
        }
        Some(cosine + (ratio - 1.0) + (most / least - 1.0))
    }

    /// The module size of `finder` along the line to `target`.
    fn span(&self, finder: &QRFinder, target: &QRFinder) -> f64 {
        if finder.hits == 0 {
            return finder.module;
        }
        let length = finder.distance(target);
        let ux = (target.x - finder.x) / length;
        let uy = (target.y - finder.y) / length;
        let mut total = 0.0;
        for sign in [1.0, -1.0] {
            let mut distance = 0.0;
            for state in [true, false, true] {
                while distance < 8.0 * finder.module
                    && self.dark_at((
                        finder.x + sign * distance * ux,
                        finder.y + sign * distance * uy,
                    )) == state
                {
                    distance += 0.25;
                }
            }
            total += distance;
        }
        let module = total / 7.0;
        if module > 0.5 * finder.module && module < 2.0 * finder.module {
            module
        } else {
            finder.module
        }
    }

    /// Whether about as many changes between dark and light lie between
    /// `corner` and `other`, on the side of `side`, as in a timing pattern of
    /// a symbol of `size` modules.
    fn alternates(&self, corner: &QRFinder, other: &QRFinder, side: &QRFinder, size: f64) -> bool {
        let near = self.span(corner, other);
        let far = self.span(other, corner);
        let mut across = self.span(corner, side);
        let length = corner.distance(other);
        let (ux, uy) = ((other.x - corner.x) / length, (other.y - corner.y) / length);
        let length = corner.distance(side);
        let (vx, vy) = ((side.x - corner.x) / length, (side.y - corner.y) / length);
        // The timing pattern is three modules from the line between the centers.
        let x = corner.x + 4.0 * near * ux + 3.0 * across * vx;
        let y = corner.y + 4.0 * near * uy + 3.0 * across * vy;
        across *= far / near;
        let dx = other.x - 4.0 * far * ux + 3.0 * across * vx - x;
        let dy = other.y - 4.0 * far * uy + 3.0 * across * vy - y;
        let steps = (4.0 * size).ceil().max(1.0) as usize;
        let mut changes = 0;
        let mut last = self.dark_at((x, y));
        for i in 1..=steps {
            let way = i as f64 / steps as f64;
            let dark = self.dark_at((x + dx * way, y + dy * way));
            changes += u32::from(dark != last);
            last = dark;
        }
        let expected = size - 15.0;
        (0.7 * expected - 1.0..=1.3 * expected + 1.0).contains(&f64::from(changes))
    }

    /// Whether those of the finder patterns that were seen look like finder
    /// patterns not only along a line, but in all of their modules.
    fn genuine(
        &self,
        corner: &QRFinder,
        right: &QRFinder,
        bottom: &QRFinder,
    ) -> Result<bool, Error> {
        let side = |from: &QRFinder, to: &QRFinder, module: f64| {
            let scale = module / from.distance(to);
            ((to.x - from.x) * scale, (to.y - from.y) * scale)
        };
        let across = self.span(corner, right);
        let down = self.span(corner, bottom);
        // Of the other two, the side that does not lead to the corner is
        // taken to be larger or smaller in the same proportion as the one that does.
        let far = self.span(right, corner);
        let low = self.span(bottom, corner);
        let sides = [
            (corner, across, down),
            (right, far, down * far / across),
            (bottom, across * low / down, low),
        ];
        let seen: Vec<(QRFinder, Point, Point)> = sides
            .into_iter()
            .filter(|(finder, _, _)| finder.hits > 0)
            .map(|(finder, x, y)| (*finder, side(corner, right, x), side(corner, bottom, y)))
            .collect();
        let matches: usize = self.resemblances(&seen)?.into_iter().sum();
        Ok(matches >= seen.len() * Self::FINDER_MATCHES)
    }

    /// The symbols with these finder patterns, by how well their timing patterns match.
    fn fit(
        &self,
        corner: &QRFinder,
        right: &QRFinder,
        bottom: &QRFinder,
    ) -> Result<Vec<QRLocation>, Error> {
        let mut estimate = 0.0;
        for other in [right, bottom] {
            let module = (self.span(corner, other) + self.span(other, corner)) / 2.0;
            estimate += corner.distance(other) / module / 2.0;
        }
        // Checked before the fourth corner is searched for, which takes far longer.
        if estimate + 7.0 > Self::MAX_ESTIMATE
            || !(self.alternates(corner, right, bottom, estimate + 7.0)
                && self.alternates(corner, bottom, right, estimate + 7.0))
        {
            return Ok(Vec::new());
        }
        if !self.genuine(corner, right, bottom)? {
            return Ok(Vec::new());
        }
        let nearest = ((estimate + 7.0 - 17.0) / 4.0 + 0.5).floor() as i64;
        let mut fits = Vec::new();
        // The error of the estimate grows with the size.
        let offsets: &[i64] = if nearest >= 10 {
            &[0, -1, 1, -2, 2]
        } else {
            &[0, -1, 1]
        };
        for offset in offsets {
            let Some(size) = usize::try_from(nearest + offset)
                .ok()
                .and_then(|version| QRCode::size_of(version).ok())
            else {
                continue;
            };
            let transform = match self.transform(size, corner, right, bottom) {
                Ok(transform) => transform,
                Err(e) if e.is_of_device() => return Err(e),
                Err(_) => continue,
            };
            let score = self.timing_score(size, &transform)?;
            if score >= 0.7 {
                fits.push((
                    score,
                    QRLocation {
                        size,
                        transform,
                        inverted: self.inverted,
                    },
                ));
            }
        }
        // Stable: of equal scores, the size nearest the estimate comes first.
        fits.sort_by(|a, b| b.0.total_cmp(&a.0));
        Ok(fits.into_iter().map(|(_, location)| location).collect())
    }

    /// The map from modules to pixels, using the alignment pattern in the
    /// fourth corner if there is one.
    fn transform(
        &self,
        size: usize,
        corner: &QRFinder,
        right: &QRFinder,
        bottom: &QRFinder,
    ) -> Result<Homography, Error> {
        let far = size as f64 - 3.5;
        let mut source = [(3.5, 3.5), (far, 3.5), (3.5, far), (far, far)];
        let mut target = [
            (corner.x, corner.y),
            (right.x, right.y),
            (bottom.x, bottom.y),
            (right.x + bottom.x - corner.x, right.y + bottom.y - corner.y),
        ];
        let affine = Homography::from_points(&source, &target)?;
        if QRCode::version_of(size)? > 1 {
            let expected = (size as f64 - 6.5, size as f64 - 6.5);
            let pattern = QRPattern {
                rings: &Self::ALIGNMENT,
                least: Self::ALIGNMENT_MATCHES,
                expected,
                // Perspective moves the pattern in proportion to the size.
                reach: (size / 5).max(4) as i32,
            };
            if let Some(place) = self.pattern(&affine, &pattern)? {
                source[3] = expected;
                target[3] = place;
                return Homography::from_points(&source, &target);
            }
        }
        target[3] = affine.apply(far, far)?;
        self.settle(&source, &target, size)
    }

    /// The modules of a pattern of concentric squares as places around its
    /// center, and whether each is dark.
    fn squares(rings: &[bool]) -> (Vec<Point>, Vec<bool>) {
        let radius = rings.len() as i32 - 1;
        let around =
            (-radius..=radius).flat_map(|row| (-radius..=radius).map(move |column| (row, column)));
        around
            .map(|(row, column)| {
                let ring = row.abs().max(column.abs()) as usize;
                ((f64::from(column), f64::from(row)), rings[ring])
            })
            .unzip()
    }

    /// The pixel at the center of the pattern nearest to where it should
    /// be; `None` if it is nowhere.
    fn pattern(&self, transform: &Homography, pattern: &QRPattern) -> Result<Option<Point>, Error> {
        // Half module steps, the nearest first, so that of the places that
        // match equally well the nearest counts.
        let steps = -2 * pattern.reach..=2 * pattern.reach;
        let mut offsets: Vec<(i32, i32)> = steps
            .clone()
            .flat_map(|i| steps.clone().map(move |j| (i, j)))
            .collect();
        offsets.sort_by_key(|(i, j)| i * i + j * j);
        let centers: Vec<Point> = offsets
            .into_iter()
            .map(|(i, j)| {
                (
                    pattern.expected.0 + f64::from(j) / 2.0,
                    pattern.expected.1 + f64::from(i) / 2.0,
                )
            })
            .collect();
        let (places, expected) = Self::squares(pattern.rings);
        let maps = std::slice::from_ref(transform);
        let mut found = None;
        let mut enough = pattern.least;
        let (near, far) = centers.split_at(centers.len().min(Self::NEAR_PLACES));
        for centers in [near, far] {
            if centers.is_empty() || enough > places.len() {
                break;
            }
            let matches = self.agreeing(maps, centers, &places, &expected, enough)?;
            for (&center, matches) in centers.iter().zip(matches) {
                let matches = matches.ok_or(Error::Infinity)?;
                if matches >= enough {
                    found = Some(center);
                    enough = matches + 1;
                }
                if matches == places.len() {
                    break;
                }
            }
        }
        let Some((mut x, mut y)) = found else {
            return Ok(None);
        };
        let core = pattern.rings.iter().take_while(|&&dark| dark).count() * 2 - 1;
        for _ in 0..2 {
            x += self.offset(transform, (x, y), (1.0, 0.0), core as f64)?;
            y += self.offset(transform, (x, y), (0.0, 1.0), core as f64)?;
        }
        transform.apply(x, y).map(Some)
    }

    /// For each center, how many of the places around it are as dark as they
    /// should be; `None` if one is at infinity. There is a map from modules to
    /// pixels for each center, or one for all of them.
    ///
    /// Numbers below `least` are not exact.
    fn agreeing(
        &self,
        maps: &[Homography],
        centers: &[Point],
        places: &[Point],
        expected: &[bool],
        least: usize,
    ) -> Result<Vec<Option<usize>>, Error> {
        if centers.is_empty() || places.is_empty() {
            return Ok(vec![Some(0); centers.len()]);
        }
        let processor = Processor::shared()?;
        let out = processor.buffer(centers.len())?;
        let expected: Vec<u8> = expected.iter().map(|&dark| u8::from(dark)).collect();
        let expected = processor.upload(&expected)?;
        let least = Processor::count(least)?;
        let kernel = in_reals!(
            processor,
            self.agreeing_kernel(processor, maps, centers, places, &expected, least, &out)
        )?;
        processor.run(kernel, Processor::count(centers.len())?)?;
        Ok(Self::finite(out.read()?))
    }

    #[allow(clippy::too_many_arguments)]
    fn agreeing_kernel<T: Float>(
        &self,
        processor: &Processor,
        maps: &[Homography],
        centers: &[Point],
        places: &[Point],
        expected: &Buffer<u8>,
        least: u32,
        out: &Buffer<u32>,
    ) -> Result<Invocation, Error> {
        Ok(QRLocatorKernels::agreeing::<T>(
            self.luma.buffer()?,
            self.limits.buffer()?,
            Processor::count(self.luma.width())?,
            Processor::count(self.luma.height())?,
            Processor::count(self.tile)?,
            u32::from(self.inverted),
            &Self::upload_maps(processor, maps)?,
            &Self::upload_points(processor, centers)?,
            &Self::upload_points(processor, places)?,
            expected,
            least,
            out,
        ))
    }

    fn upload_maps<T: Float>(
        processor: &Processor,
        maps: &[Homography],
    ) -> Result<Buffer<T>, Error> {
        processor.upload_reals(maps.iter().flat_map(|map| map.matrix))
    }

    fn upload_points<T: Float>(
        processor: &Processor,
        points: &[Point],
    ) -> Result<Buffer<T>, Error> {
        processor.upload_reals(points.iter().flat_map(|&(x, y)| [x, y]))
    }

    /// What kernels counted, with `None` where a place was at infinity.
    fn finite(counts: Vec<u32>) -> Vec<Option<usize>> {
        let counts = counts.into_iter();
        counts
            .map(|count| (count != QRLocatorKernels::INFINITE).then_some(count as usize))
            .collect()
    }

    /// The brightness at each place through a map, and whether it is dark,
    /// which is `None` at infinity.
    fn looks<T: Float>(
        &self,
        processor: &Processor,
        map: &Homography,
        places: &[Point],
    ) -> Result<(Vec<f64>, Vec<Option<bool>>), Error> {
        let values = processor.buffer::<T>(places.len())?;
        let darks = processor.buffer::<u8>(places.len())?;
        let kernel = QRLocatorKernels::looks(
            self.luma.buffer()?,
            self.limits.buffer()?,
            Processor::count(self.luma.width())?,
            Processor::count(self.luma.height())?,
            Processor::count(self.tile)?,
            u32::from(self.inverted),
            &Self::upload_maps(processor, std::slice::from_ref(map))?,
            &Self::upload_points(processor, places)?,
            &values,
            &darks,
        );
        processor.run(kernel, Processor::count(places.len())?)?;
        let darks = darks.read()?.into_iter();
        let darks = darks.map(|dark| (dark < 2).then_some(dark == 1)).collect();
        Ok((Processor::read_reals(&values)?, darks))
    }

    /// `location` with the corners of the symbol moved to where the modules
    /// with known values differ the most in brightness.
    fn refine(&self, location: &QRLocation) -> Result<QRLocation, Error> {
        let QRLocation {
            size, transform, ..
        } = *location;
        let Ok(function) = QRCode::version_of(size).and_then(QRCode::function_modules) else {
            return Ok(*location);
        };
        let sign = |dark: bool| if dark == self.inverted { 1.0 } else { -1.0 };
        let known = function.cells().iter().enumerate();
        let mut modules: Vec<(f64, f64, f64)> = known
            .filter_map(|(i, &value)| {
                let (row, column) = (i / size, i % size);
                Some((column as f64 + 0.5, row as f64 + 0.5, sign(value?)))
            })
            .collect();
        // The nearest modules of the quiet zone are light. Without them, the
        // corners would be drawn towards the middle.
        for i in 0..size {
            let along = i as f64 + 0.5;
            for beside in [-0.5, size as f64 + 0.5] {
                modules.push((along, beside, sign(false)));
                modules.push((beside, along, sign(false)));
            }
        }
        let processor = Processor::shared()?;
        let looks = |map: &Homography, modules: &[(f64, f64, f64)]| {
            let places: Vec<Point> = modules.iter().map(|&(x, y, _)| (x, y)).collect();
            in_reals!(processor, self.looks(processor, map, &places))
        };
        // Only modules that are as they should be count; the others may be covered.
        let seen = |map: &Homography| -> Result<Vec<(f64, f64, f64)>, Error> {
            let (_, darks) = looks(map, &modules)?;
            let modules = modules.iter().zip(darks);
            Ok(modules
                .filter(|((_, _, sign), dark)| *dark == Some((*sign > 0.0) == self.inverted))
                .map(|(module, _)| *module)
                .collect())
        };
        // `None` if one of the modules is at infinity.
        let contrast = |map: &Homography, modules: &[(f64, f64, f64)]| {
            if modules.is_empty() {
                return Ok(Some(0.0));
            }
            let (values, darks) = looks(map, modules)?;
            let values = modules.iter().zip(values);
            let total = values.fold(0.0, |total, ((_, _, sign), value)| total + sign * value);
            Ok::<_, Error>(darks.iter().all(Option::is_some).then_some(total))
        };
        let far = size as f64;
        let source = [(0.0, 0.0), (far, 0.0), (0.0, far), (far, far)];
        let mut target = [(0.0, 0.0); 4];
        for (place, &(x, y)) in target.iter_mut().zip(&source) {
            let Ok(point) = transform.apply(x, y) else {
                return Ok(*location);
            };
            *place = point;
        }
        let mut best = transform;
        let mut step = (target[1].0 - target[0].0).hypot(target[1].1 - target[0].1) / far / 2.0;
        for _ in 0..Self::REFINE_ROUNDS {
            let modules = seen(&best)?;
            let Some(mut most) = contrast(&best, &modules)? else {
                return Ok(*location);
            };
            // How the fourth corner follows each of the others without a change of perspective.
            for (corner, follows) in [(0, -1.0), (1, 1.0), (2, 1.0), (3, 0.0)] {
                for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    let mut moved = target;
                    moved[corner].0 += dx * step;
                    moved[corner].1 += dy * step;
                    moved[3].0 += dx * step * follows;
                    moved[3].1 += dy * step * follows;
                    let Ok(candidate) = Homography::from_points(&source, &moved) else {
                        continue;
                    };
                    let Some(value) = contrast(&candidate, &modules)? else {
                        continue;
                    };
                    if value > most {
                        (best, most, target) = (candidate, value, moved);
                    }
                }
            }
            step *= 0.7;
        }
        Ok(QRLocation {
            transform: best,
            ..*location
        })
    }

    /// How far the middle of the dark square at (x, y) is along (dx, dy), in
    /// modules; 0 if what is there is not about `width` modules wide.
    fn offset(
        &self,
        transform: &Homography,
        (x, y): Point,
        (dx, dy): Point,
        width: f64,
    ) -> Result<f64, Error> {
        let mut ends = [0.0; 2];
        for (end, sign) in ends.iter_mut().zip([1.0, -1.0]) {
            while *end < width / 2.0 + 1.0
                && self.dark_at(transform.apply(x + sign * *end * dx, y + sign * *end * dy)?)
            {
                *end += 0.0625;
            }
        }
        let seen = ends[0] + ends[1];
        Ok(if (width - 0.5..=width + 0.75).contains(&seen) {
            (ends[0] - ends[1]) / 2.0
        } else {
            0.0
        })
    }

    /// The map that takes `source` to `target`, with the last target moved to
    /// where the modules of the fourth quarter are most uniform.
    fn settle(
        &self,
        source: &[Point; 4],
        target: &[Point; 4],
        size: usize,
    ) -> Result<Homography, Error> {
        let module =
            (target[1].0 - target[0].0).hypot(target[1].1 - target[0].1) / (size - 7) as f64;
        let mut best = Homography::from_points(source, target)?;
        let score = self.uniformities(std::slice::from_ref(&best), size)?[0];
        let mut score = score.ok_or(Error::Infinity)?;
        let mut target = *target;
        let mut step = module / 2.0;
        for reach in [(size / 5).clamp(4, 8) as i32, 1, 1, 1] {
            let center = target[3];
            let mut corners = Vec::new();
            let mut candidates = Vec::new();
            for i in -reach..=reach {
                for j in -reach..=reach {
                    let corner = (
                        center.0 + f64::from(j) * step,
                        center.1 + f64::from(i) * step,
                    );
                    let moved = [target[0], target[1], target[2], corner];
                    if let Ok(candidate) = Homography::from_points(source, &moved) {
                        corners.push(corner);
                        candidates.push(candidate);
                    }
                }
            }
            let values = self.uniformities(&candidates, size)?;
            for ((candidate, corner), value) in candidates.into_iter().zip(corners).zip(values) {
                if let Some(value) = value.filter(|&value| value > score) {
                    best = candidate;
                    score = value;
                    target[3] = corner;
                }
            }
            step /= 2.0;
        }
        Ok(best)
    }

    /// Through each map, how many points of the modules in the fourth quarter
    /// are as dark as the center of their module; `None` if one is at infinity.
    fn uniformities(&self, maps: &[Homography], size: usize) -> Result<Vec<Option<usize>>, Error> {
        if maps.is_empty() {
            return Ok(Vec::new());
        }
        let processor = Processor::shared()?;
        let out = processor.buffer(maps.len())?;
        let kernel = in_reals!(
            processor,
            self.uniformity_kernel(processor, maps, size, &out)
        )?;
        processor.run(kernel, Processor::count(maps.len())?)?;
        Ok(Self::finite(out.read()?))
    }

    fn uniformity_kernel<T: Float>(
        &self,
        processor: &Processor,
        maps: &[Homography],
        size: usize,
        out: &Buffer<u32>,
    ) -> Result<Invocation, Error> {
        Ok(QRLocatorKernels::uniformity::<T>(
            self.luma.buffer()?,
            self.limits.buffer()?,
            Processor::count(self.luma.width())?,
            Processor::count(self.luma.height())?,
            Processor::count(self.tile)?,
            u32::from(self.inverted),
            &Self::upload_maps(processor, maps)?,
            Processor::count(size)?,
            Processor::count((size / 16).max(1))?,
            out,
        ))
    }

    /// The share of the timing pattern modules that are as they should be.
    fn timing_score(&self, size: usize, transform: &Homography) -> Result<f64, Error> {
        let (places, expected): (Vec<Point>, Vec<bool>) = (8..size - 8)
            .flat_map(|i| {
                let along = i as f64 + 0.5;
                [(along, 6.5), (6.5, along)].map(|place| (place, i % 2 == 0))
            })
            .unzip();
        let maps = std::slice::from_ref(transform);
        let matches = self.agreeing(maps, &[(0.0, 0.0)], &places, &expected, 0)?;
        Ok(matches[0].unwrap_or(0) as f64 / places.len() as f64)
    }

    /// The color of each module: the mean of nine points around its center,
    /// or, if modules are only a few pixels large, the colors that best
    /// explain the pixels they share.
    pub fn sample(raster: &Raster, location: &QRLocation) -> Result<Grid<RGB>, Error> {
        if location.size == 0 {
            return Err(Error::SymbolSize);
        }
        let processor = Processor::shared()?;
        if Self::side(location)? < Self::MIXED_SIDE {
            return in_reals!(processor, Self::separate(processor, raster, location));
        }
        in_reals!(processor, Self::means(processor, raster, location))
    }

    /// The mean color of nine points of each module.
    fn means<T: Float>(
        processor: &Processor,
        raster: &Raster,
        location: &QRLocation,
    ) -> Result<Grid<RGB>, Error> {
        let size = location.size;
        let out = processor.buffer::<u8>(size * size * 3)?;
        let infinite = processor.upload(&[0u32])?;
        let kernel = QRLocatorKernels::sample::<T>(
            raster.buffer()?,
            Processor::count(raster.width())?,
            Processor::count(raster.height())?,
            &Self::upload_maps(processor, std::slice::from_ref(&location.transform))?,
            &out,
            &infinite,
        );
        processor.run(kernel, [Processor::count(size)?; 2])?;
        if infinite.read()?[0] != 0 {
            return Err(Error::Infinity);
        }
        let colors = out.read()?;
        Ok(Grid::from_fn(size, |row, column| {
            let at = (row * size + column) * 3;
            [colors[at], colors[at + 1], colors[at + 2]]
        }))
    }

    /// The length in pixels of the shortest side of the modules in the four corners.
    fn side(location: &QRLocation) -> Result<f64, Error> {
        let last = location.size as f64 - 1.0;
        let mut least = f64::INFINITY;
        for (x, y) in [(0.0, 0.0), (last, 0.0), (0.0, last), (last, last)] {
            let (x0, y0) = location.transform.apply(x, y)?;
            for (dx, dy) in [(1.0, 0.0), (0.0, 1.0)] {
                let (x1, y1) = location.transform.apply(x + dx, y + dy)?;
                least = least.min((x1 - x0).hypot(y1 - y0));
            }
        }
        Ok(least)
    }

    /// The color of each module such that every pixel is about the mean of
    /// the modules it covers, found by simultaneous iterative reconstruction.
    fn separate<T: Float>(
        processor: &Processor,
        raster: &Raster,
        location: &QRLocation,
    ) -> Result<Grid<RGB>, Error> {
        const POINTS: usize = QRLocator::MIXED_POINTS * QRLocator::MIXED_POINTS;
        // One module more on each side, as the pixels at the border show both.
        let across = location.size + 2;
        let modules = across * across;
        let pixels = processor.buffer::<u32>(modules * POINTS)?;
        let kernel = QRLocatorKernels::pixels::<T>(
            Processor::count(raster.width())?,
            Processor::count(raster.height())?,
            &Self::upload_maps(processor, std::slice::from_ref(&location.transform))?,
            Processor::count(across)?,
            Self::MIXED_POINTS as u32,
            &pixels,
        );
        processor.run(kernel, Processor::count(modules * POINTS)?)?;

        // The pixels that are met, numbered in that order, and the modules of the points in each.
        let mut under = pixels.read()?;
        let mut numbers = HashMap::new();
        let mut seen: Vec<u8> = Vec::new();
        let mut over: Vec<Vec<u32>> = Vec::new();
        for (place, pixel) in under.iter_mut().enumerate() {
            if *pixel == QRLocatorKernels::OUTSIDE {
                continue;
            }
            let number = *numbers.entry(*pixel).or_insert(over.len());
            if number == over.len() {
                let at = *pixel as usize;
                seen.extend(raster.pixel(at % raster.width(), at / raster.width()));
                over.push(Vec::new());
            }
            over[number].push(Processor::count(place / POINTS)?);
            *pixel = Processor::count(number)?;
        }
        if over.is_empty() {
            return Ok(Grid::new(location.size, [0; 3]));
        }
        let mut starts = vec![0];
        for modules in &over {
            starts.push(starts[starts.len() - 1] + Processor::count(modules.len())?);
        }

        let colors = processor.upload_reals::<T>(vec![0.0; modules * 3])?;
        // What the pixels show beyond the colors found so far.
        let rest = processor.upload_reals::<T>(seen.iter().copied().map(f64::from))?;
        let (under, seen) = (processor.upload(&under)?, processor.upload(&seen)?);
        let over_all = processor.upload(&over.concat())?;
        let starts = processor.upload(&starts)?;
        let mut commands = processor.commands();
        for _ in 0..Self::MIXED_ROUNDS {
            let kernel = QRLocatorKernels::spread(&rest, &under, POINTS as u32, &colors);
            commands.dispatch(kernel, [3, Processor::count(modules)?])?;
            let kernel = QRLocatorKernels::remain(&seen, &colors, &over_all, &starts, &rest);
            commands.dispatch(kernel, [3, Processor::count(over.len())?])?;
        }
        commands.submit()?;
        let colors = Processor::read_reals(&colors)?;
        Ok(Grid::from_fn(location.size, |row, column| {
            let at = ((row + 1) * across + column + 1) * 3;
            // The values are kept between 0 and 255.
            [0, 1, 2].map(|channel| (colors[at + channel] + 0.5).floor() as u8)
        }))
    }
}
