use std::collections::HashMap;
use std::sync::Arc;

use crate::error::Error;
use crate::helpers::{Grid, Homography, Luma, Point, QRCode, RGB, Raster};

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
    limits: Vec<i32>,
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

    /// Uses [`Self::THRESHOLDS`]' first value if `threshold` is not between 0 and 1.
    pub fn new(raster: &Raster, inverted: bool, threshold: f64) -> QRLocator {
        Self::from_luma(Arc::new(raster.to_luma()), inverted, threshold)
    }

    /// The same as [`Self::new`], for several locators that share an image.
    pub fn from_luma(luma: Arc<Luma>, inverted: bool, threshold: f64) -> QRLocator {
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
            limits: Self::tile_limits(&luma, inverted, threshold, tile),
            finders: Vec::new(),
            luma,
        };
        locator.finders = locator.search();
        locator
    }

    /// Yields the possible places of QR codes, the likelier ones first.
    ///
    /// Symbols with three finder patterns come first, then those of which
    /// one is covered. A place that is about the same as an earlier one is left out.
    pub fn locate(raster: &Raster) -> impl Iterator<Item = QRLocation> + use<> {
        let luma = Arc::new(raster.to_luma());
        let luma_side = luma.width().min(luma.height());
        let kinds = Self::THRESHOLDS
            .into_iter()
            .flat_map(|threshold| [(threshold, false), (threshold, true)])
            // An image with less than one pixel per module shows none.
            .filter(move |_| luma_side as f64 >= Self::MIN_MODULE * QRCode::MIN_SIZE as f64);
        let mut locators = Vec::new();
        let mut known: Vec<QRLocation> = Vec::new();
        let places = kinds.map(Some).chain([None]).flat_map(
            move |kind| -> Box<dyn Iterator<Item = QRLocation>> {
                match kind {
                    Some((threshold, inverted)) => {
                        let locator = Self::from_luma(luma.clone(), inverted, threshold);
                        if locator.finders.len() >= 2 {
                            locators.push(locator.clone());
                        }
                        Box::new(locator.into_locations())
                    }
                    None => Box::new(
                        std::mem::take(&mut locators)
                            .into_iter()
                            .flat_map(Self::into_partial_locations),
                    ),
                }
            },
        );
        places.filter(move |location| {
            let new = !known.iter().any(|other| location.is_near(other));
            if new {
                known.push(*location);
            }
            new
        })
    }

    fn tile_limits(luma: &Luma, inverted: bool, threshold: f64, tile: usize) -> Vec<i32> {
        let columns = luma.width().div_ceil(tile);
        let rows = luma.height().div_ceil(tile);
        let step = (tile / 24).max(1);
        let mut ranges = vec![(255, 0); rows * columns];
        for y in (0..luma.height()).step_by(step) {
            for (x, &value) in luma.row(y).iter().enumerate().step_by(step) {
                let (low, high) = &mut ranges[y / tile * columns + x / tile];
                *low = i32::from(value).min(*low);
                *high = i32::from(value).max(*high);
            }
        }
        let mut out = Vec::with_capacity(ranges.len());
        for row in 0..rows {
            for column in 0..columns {
                let (mut least, mut most) = (255, 0);
                for r in row.saturating_sub(1)..rows.min(row + 2) {
                    for c in column.saturating_sub(1)..columns.min(column + 2) {
                        let (low, high) = ranges[r * columns + c];
                        least = low.min(least);
                        most = high.max(most);
                    }
                }
                let way = (f64::from(most - least) * threshold).ceil() as i32;
                out.push(match (most - least < Self::MIN_CONTRAST, inverted) {
                    (true, true) => 256,
                    (true, false) => -1,
                    (false, true) => least + way,
                    (false, false) => most - way,
                });
            }
        }
        out
    }

    /// The luma from which (inverted) or up to which a pixel is dark; `None` outside the image.
    fn limit(&self, x: i64, y: i64) -> Option<i32> {
        let (x, y) = (usize::try_from(x).ok()?, usize::try_from(y).ok()?);
        if x >= self.luma.width() || y >= self.luma.height() {
            return None;
        }
        Some(self.limits[y / self.tile * self.columns + x / self.tile])
    }

    /// Whether the pixel is dark; pixels outside the image are not.
    pub fn dark(&self, x: i64, y: i64) -> bool {
        self.limit(x, y).is_some_and(|limit| {
            // The place is inside the image, so it is not negative.
            let value = i32::from(self.luma.row(y as usize)[x as usize]);
            (value == limit) || (value > limit) == self.inverted
        })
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

    /// Where the brightness passes `limit` between the centers of two
    /// neighboring pixels with these values, as a share of the way.
    fn crossing(limit: i32, before: u8, after: u8) -> f64 {
        let (before, after) = (i32::from(before), i32::from(after));
        if before == after {
            return 0.5;
        }
        (f64::from(limit - before) / f64::from(after - before)).clamp(0.0, 1.0)
    }

    // Finder patterns

    /// The module size if five runs have the proportions 1:1:3:1:1 of a finder pattern.
    pub fn module_of(runs: [f64; 5]) -> Option<f64> {
        let module = runs.iter().sum::<f64>() / 7.0;
        if module < Self::MIN_MODULE {
            return None;
        }
        let slack = module * 0.6;
        let fits = |i: usize, modules: f64| {
            (runs[i] - modules * module).abs() < slack * if i == 2 { 2.0 } else { 1.0 }
        };
        ([0, 1, 3, 4].into_iter().all(|i| fits(i, 1.0)) && fits(2, 3.0)).then_some(module)
    }

    /// The (center, module size) of a finder pattern on the horizontal or
    /// vertical line through (x, y), measured along that line.
    fn cross(&self, x: i64, y: i64, vertical: bool, longest: f64) -> Option<(f64, f64)> {
        let (dx, dy) = if vertical { (0, 1) } else { (1, 0) };
        if !self.dark(x, y) {
            return None;
        }
        let start = x * dx + y * dy;
        let mut sides = [[0.0; 3]; 2];
        for (side, sign) in sides.iter_mut().zip([-1, 1]) {
            let mut distance = 1;
            for (state, edge) in side.iter_mut().enumerate() {
                let (mut px, mut py) = (x + sign * distance * dx, y + sign * distance * dy);
                while self.dark(px, py) == (state != 1) {
                    distance += 1;
                    if distance as f64 > longest {
                        return None;
                    }
                    (px, py) = (px + sign * dx, py + sign * dy);
                }
                *edge = (start + sign * distance) as f64 + 0.5
                    - sign as f64 * (1.0 - self.edge((px, py), (px - sign * dx, py - sign * dy)));
                distance += 1;
            }
        }
        let [[a, b, c], [d, e, f]] = sides;
        let module = Self::module_of([b - c, a - b, d - a, e - d, f - e])?;
        Some(((c + f) / 2.0, module))
    }

    /// How far the edge between two neighboring pixels, one of them dark, is
    /// from the center of `before`, in pixels.
    fn edge(&self, (x, y): (i64, i64), before: (i64, i64)) -> f64 {
        // The dark one of the two is always inside the image; the image ends half a pixel on.
        let Some(limit) = self
            .limit(x, y)
            .filter(|_| self.limit(before.0, before.1).is_some())
        else {
            return 0.5;
        };
        let value = |(x, y): (i64, i64)| self.luma.row(y as usize)[x as usize];
        Self::crossing(limit, value(before), value((x, y)))
    }

    /// The finder pattern candidates, those crossed most often first.
    pub fn finders(&self) -> &[QRFinder] {
        &self.finders
    }

    fn search(&self) -> Vec<QRFinder> {
        let step = (self.luma.height() / Self::SCAN_LINES).max(1);
        let mut found = self.scan(step);
        if found.len() < 3 && step > 1 {
            found = self.scan(1);
        }
        found.sort_by_key(|finder| std::cmp::Reverse(finder.hits));
        found.truncate(Self::MAX_FINDERS);
        found
    }

    /// The places in a row where dark and light change, with the ends of the
    /// row, and whether it starts dark.
    fn edges(&self, y: usize, out: &mut Vec<f64>) -> bool {
        let row = self.luma.row(y);
        let limits = &self.limits[y / self.tile * self.columns..];
        let is_dark = |value: u8, limit: i32| {
            let value = i32::from(value);
            (value == limit) || (value > limit) == self.inverted
        };
        out.clear();
        out.push(0.0);
        let first = is_dark(row[0], limits[0]);
        let mut last = first;
        let mut x = 0;
        for (part, &limit) in row.chunks(self.tile).zip(limits) {
            for &value in part {
                if is_dark(value, limit) != last {
                    last = !last;
                    // The first pixel does not differ from itself, so x > 0.
                    out.push(x as f64 - 0.5 + Self::crossing(limit, row[x - 1], value));
                }
                x += 1;
            }
        }
        out.push(row.len() as f64);
        first
    }

    /// The candidates crossed by at least [`Self::MIN_HITS`] of the lines `step` pixels apart.
    fn scan(&self, step: usize) -> Vec<QRFinder> {
        let mut found: Vec<QRFinder> = Vec::new();
        let mut cells = HashMap::new();
        let mut starts = Vec::new();
        for y in (step / 2..self.luma.height()).step_by(step) {
            let first = self.edges(y, &mut starts);
            let y = y as i64;
            for edges in starts.windows(6).skip(usize::from(!first)).step_by(2) {
                let runs = std::array::from_fn(|i| edges[i + 1] - edges[i]);
                if Self::module_of(runs).is_none() {
                    continue;
                }
                let x = ((edges[2] + edges[3]) / 2.0) as i64;
                let longest = edges[5] - edges[0];
                let Some(vertical) = self.cross(x, y, true, longest) else {
                    continue;
                };
                let Some(horizontal) = self.cross(x, vertical.0.floor() as i64, false, longest)
                else {
                    continue;
                };
                Self::merge(
                    &mut found,
                    &mut cells,
                    QRFinder {
                        x: horizontal.0,
                        y: vertical.0,
                        module: (horizontal.1 + vertical.1) / 2.0,
                        hits: 1,
                    },
                );
            }
        }
        found.retain(|finder| finder.hits >= Self::MIN_HITS);
        found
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
    pub fn into_locations(self) -> impl Iterator<Item = QRLocation> {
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
    pub fn into_partial_locations(self) -> impl Iterator<Item = QRLocation> {
        let mut triples = Vec::new();
        for (i, a) in self.finders.iter().enumerate() {
            for b in &self.finders[..i] {
                triples.extend(self.complete(a, b));
            }
        }
        // Stable: of equal scores, the finder patterns crossed more often come first.
        triples.sort_by_key(|&(score, _)| std::cmp::Reverse(score));
        triples.truncate(Self::MAX_PAIRS);
        triples.into_iter().flat_map(move |(_, triple)| {
            // Only searched for once it is needed, as that takes far longer than the rest.
            let fits = self.uncover(triple).into_iter();
            fits.flat_map(|triple| self.fit_both(triple))
                .collect::<Vec<_>>()
        })
    }

    /// The symbols with these finder patterns: the corner, and the other two
    /// in any order. Each is followed by the same ones moved to where they fit best.
    fn fit_both(&self, [corner, a, b]: [QRFinder; 3]) -> impl Iterator<Item = QRLocation> + use<> {
        let turn = (a.x - corner.x) * (b.y - corner.y) - (a.y - corner.y) * (b.x - corner.x);
        let (right, bottom) = if turn > 0.0 { (a, b) } else { (b, a) };
        let fits = self.fit(&corner, &right, &bottom);
        let refined = (!fits.is_empty()).then(|| (self.clone(), fits.clone()));
        // Only computed if the places as they are cannot be read.
        let refined = refined.into_iter().flat_map(|(locator, fits)| {
            fits.into_iter()
                .map(move |location| locator.refine(&location))
        });
        // The patterns are the same in a mirrored symbol, whose rows are the columns seen.
        fits.into_iter().chain(refined).flat_map(|location| {
            let mirrored = QRLocation {
                transform: location.transform.transposed(),
                ..location
            };
            [location, mirrored]
        })
    }

    /// The triples (the corner first) that two finder patterns can belong
    /// to, with the number of modules of the two that are as they should be.
    /// The third one is where it should be, whether it is seen there or not.
    fn complete(&self, a: &QRFinder, b: &QRFinder) -> Vec<(usize, [QRFinder; 3])> {
        let least = a.module.min(b.module);
        let distance = a.distance(b);
        if distance < 9.0 * least || a.module.max(b.module) > 1.5 * least {
            return Vec::new();
        }
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let modules = [self.span(a, b), self.span(b, a)];
        let module = (modules[0] + modules[1]) / 2.0;
        let size = distance / module + 7.0;
        if size > Self::MAX_ESTIMATE {
            return Vec::new();
        }
        // How well both match a finder pattern whose rows run along this unit vector.
        let resemblance = |(x, y): Point, scale: f64| {
            let matches = [(a, modules[0]), (b, modules[1])].map(|(finder, module)| {
                let (x, y) = (x * module * scale, y * module * scale);
                self.resemblance(finder, (x, y), (-y, x))
            });
            let score = matches.iter().sum::<usize>();
            (score >= 2 * Self::FINDER_MATCHES).then_some(score)
        };
        let mut out = Vec::new();
        // Side by side: the third one is beside either of them.
        let unit = (dx / distance, dy / distance);
        if let Some(score) = resemblance(unit, 1.0) {
            for sign in [1.0, -1.0] {
                let (x, y) = (-dy * sign, dx * sign);
                let beside = QRFinder {
                    x: a.x + x,
                    y: a.y + y,
                    module,
                    hits: 0,
                };
                if self.alternates(a, b, &beside, size) {
                    for (corner, other) in [(a, b), (b, a)] {
                        let third = QRFinder {
                            x: corner.x + x,
                            y: corner.y + y,
                            ..beside
                        };
                        out.push((score, [*corner, *other, third]));
                    }
                }
            }
        }
        // On the diagonal: the third one is the corner between them. The
        // module size and the distance both look larger by the same factor.
        let scale = std::f64::consts::FRAC_1_SQRT_2;
        let unit = ((unit.0 - unit.1) * scale, (unit.0 + unit.1) * scale);
        if let Some(score) = resemblance(unit, scale) {
            for sign in [1.0, -1.0] {
                let corner = QRFinder {
                    x: (a.x + b.x - dy * sign) / 2.0,
                    y: (a.y + b.y + dx * sign) / 2.0,
                    module: module * scale,
                    hits: 0,
                };
                if self.alternates(&corner, a, b, size) && self.alternates(&corner, b, a, size) {
                    out.push((score, [corner, *a, *b]));
                }
            }
        }
        out
    }

    /// Finder patterns of which one is not seen, with that one where the
    /// modules look like one, and as it is given, as what covers it may look
    /// like one elsewhere.
    fn uncover(&self, triple: [QRFinder; 3]) -> Vec<[QRFinder; 3]> {
        let [corner, a, _] = triple;
        let Some(hidden) = triple.iter().position(|finder| finder.hits == 0) else {
            return vec![triple];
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
        let reach = ((distance / finder.module + 7.0) / 5.0).max(4.0) as i32;
        let place = self.pattern(
            &Homography::from_axes((finder.x, finder.y), (x, y), (-y, x)),
            (0.0, 0.0),
            &Self::FINDER,
            Self::FINDER_MATCHES,
            reach,
        );
        let Ok(Some(((x, y), _))) = place else {
            return vec![triple];
        };
        let mut found = triple;
        found[hidden] = QRFinder { x, y, ..finder };
        if finder.distance(&found[hidden]) < finder.module / 2.0 {
            return vec![found];
        }
        vec![found, triple]
    }

    /// The number of modules, of 81, that are as they should be if `finder`
    /// is a finder pattern whose modules have these sides.
    fn resemblance(&self, finder: &QRFinder, right: Point, down: Point) -> usize {
        let transform = Homography::from_axes((finder.x, finder.y), right, down);
        self.matches(&transform, (0.0, 0.0), &Self::FINDER, 0)
            .unwrap_or(0)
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
    fn genuine(&self, corner: &QRFinder, right: &QRFinder, bottom: &QRFinder) -> bool {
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
        let seen = sides.iter().filter(|(finder, _, _)| finder.hits > 0);
        let (count, matches) = seen.fold((0, 0), |(count, matches), &(finder, x, y)| {
            let (x, y) = (side(corner, right, x), side(corner, bottom, y));
            (count + 1, matches + self.resemblance(finder, x, y))
        });
        matches >= count * Self::FINDER_MATCHES
    }

    /// The symbols with these finder patterns, by how well their timing patterns match.
    fn fit(&self, corner: &QRFinder, right: &QRFinder, bottom: &QRFinder) -> Vec<QRLocation> {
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
            return Vec::new();
        }
        if !self.genuine(corner, right, bottom) {
            return Vec::new();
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
            let Ok(transform) = self.transform(size, corner, right, bottom) else {
                continue;
            };
            let score = self.timing_score(size, &transform);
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
        fits.into_iter().map(|(_, location)| location).collect()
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
            // Perspective moves the pattern in proportion to the size.
            let reach = (size / 5).max(4) as i32;
            let found = self.pattern(
                &affine,
                expected,
                &Self::ALIGNMENT,
                Self::ALIGNMENT_MATCHES,
                reach,
            )?;
            if let Some((place, _)) = found {
                source[3] = expected;
                target[3] = place;
                return Homography::from_points(&source, &target);
            }
        }
        target[3] = affine.apply(far, far)?;
        self.settle(&source, &target, size)
    }

    /// The pixel at the center of the pattern of concentric squares nearest
    /// to the module coordinates `expected`, and the number of its modules
    /// that are as they should be; `None` if fewer than `least` are anywhere.
    ///
    /// `rings` tells, by distance from the center, which modules are dark.
    /// Places up to `reach` modules away are tried.
    fn pattern(
        &self,
        transform: &Homography,
        expected: Point,
        rings: &[bool],
        least: usize,
        reach: i32,
    ) -> Result<Option<(Point, usize)>, Error> {
        // Half module steps, the nearest first, so that of the places that
        // match equally well the nearest counts.
        let steps = -2 * reach..=2 * reach;
        let mut offsets: Vec<(i32, i32)> = steps
            .clone()
            .flat_map(|i| steps.clone().map(move |j| (i, j)))
            .collect();
        offsets.sort_by_key(|(i, j)| i * i + j * j);
        let total = (rings.len() * 2 - 1).pow(2);
        let mut found = None;
        let mut enough = least;
        for (i, j) in offsets {
            let place = (
                expected.0 + f64::from(j) / 2.0,
                expected.1 + f64::from(i) / 2.0,
            );
            let score = self.matches(transform, place, rings, enough)?;
            if score >= enough {
                found = Some((place, score));
                enough = score + 1;
            }
            if score == total {
                break;
            }
        }
        let Some(((mut x, mut y), best)) = found else {
            return Ok(None);
        };
        let core = rings.iter().take_while(|&&dark| dark).count() * 2 - 1;
        for _ in 0..2 {
            x += self.offset(transform, (x, y), (1.0, 0.0), core as f64)?;
            y += self.offset(transform, (x, y), (0.0, 1.0), core as f64)?;
        }
        Ok(Some((transform.apply(x, y)?, best)))
    }

    /// The number of modules of a pattern of concentric squares around
    /// `center` that are as they should be; less than `least`, but not
    /// exact, if fewer than that are.
    fn matches(
        &self,
        transform: &Homography,
        (x, y): Point,
        rings: &[bool],
        least: usize,
    ) -> Result<usize, Error> {
        let radius = rings.len() as i32 - 1;
        let total = (rings.len() * 2 - 1).pow(2);
        let mut misses = 0;
        for row in -radius..=radius {
            for column in -radius..=radius {
                let point = transform.apply(x + f64::from(column), y + f64::from(row))?;
                let ring = row.abs().max(column.abs()) as usize;
                if self.dark_at(point) != rings[ring] {
                    misses += 1;
                    if total - misses < least {
                        return Ok(total - misses);
                    }
                }
            }
        }
        Ok(total - misses)
    }

    /// `location` with the corners of the symbol moved to where the modules
    /// with known values differ the most in brightness.
    fn refine(&self, location: &QRLocation) -> QRLocation {
        let QRLocation {
            size, transform, ..
        } = *location;
        let Ok(function) = QRCode::version_of(size).and_then(QRCode::function_modules) else {
            return *location;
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
        // Only modules that are as they should be count; the others may be covered.
        let seen = |transform: &Homography| -> Vec<(f64, f64, f64)> {
            let right = |&(x, y, sign): &(f64, f64, f64)| {
                let point = transform.apply(x, y);
                point.is_ok_and(|point| self.dark_at(point) == ((sign > 0.0) == self.inverted))
            };
            modules.iter().copied().filter(right).collect()
        };
        let contrast = |transform: &Homography, modules: &[(f64, f64, f64)]| {
            let mut total = 0.0;
            for &(x, y, sign) in modules {
                let (x, y) = transform.apply(x, y)?;
                total += sign * self.luma.at(x, y);
            }
            Ok::<f64, Error>(total)
        };
        let far = size as f64;
        let source = [(0.0, 0.0), (far, 0.0), (0.0, far), (far, far)];
        let mut target = [(0.0, 0.0); 4];
        for (place, &(x, y)) in target.iter_mut().zip(&source) {
            let Ok(point) = transform.apply(x, y) else {
                return *location;
            };
            *place = point;
        }
        let mut best = transform;
        let mut step = (target[1].0 - target[0].0).hypot(target[1].1 - target[0].1) / far / 2.0;
        for _ in 0..Self::REFINE_ROUNDS {
            let modules = seen(&best);
            let Ok(mut most) = contrast(&best, &modules) else {
                return *location;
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
                    let Ok(value) = contrast(&candidate, &modules) else {
                        continue;
                    };
                    if value > most {
                        (best, most, target) = (candidate, value, moved);
                    }
                }
            }
            step *= 0.7;
        }
        QRLocation {
            transform: best,
            ..*location
        }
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
        let mut score = self.uniformity(&best, size)?;
        let mut target = *target;
        let mut step = module / 2.0;
        for reach in [(size / 5).clamp(4, 8) as i32, 1, 1, 1] {
            let center = target[3];
            for i in -reach..=reach {
                for j in -reach..=reach {
                    let mut moved = target;
                    moved[3] = (
                        center.0 + f64::from(j) * step,
                        center.1 + f64::from(i) * step,
                    );
                    let Ok(candidate) = Homography::from_points(source, &moved) else {
                        continue;
                    };
                    let Ok(value) = self.uniformity(&candidate, size) else {
                        continue;
                    };
                    if value > score {
                        best = candidate;
                        score = value;
                        target = moved;
                    }
                }
            }
            step /= 2.0;
        }
        Ok(best)
    }

    /// How many points of the modules in the fourth quarter are as dark as
    /// the center of their module.
    fn uniformity(&self, transform: &Homography, size: usize) -> Result<u32, Error> {
        let mut score = 0;
        let step = (size / 16).max(1);
        for row in (size / 2..size).step_by(step) {
            for column in (size / 2..size).step_by(step) {
                let (x, y) = (column as f64, row as f64);
                let center = self.dark_at(transform.apply(x + 0.5, y + 0.5)?);
                for (dx, dy) in [(0.15, 0.15), (0.85, 0.15), (0.15, 0.85), (0.85, 0.85)] {
                    let point = transform.apply(x + dx, y + dy)?;
                    score += u32::from(self.dark_at(point) == center);
                }
            }
        }
        Ok(score)
    }

    /// The share of the timing pattern modules that are as they should be.
    fn timing_score(&self, size: usize, transform: &Homography) -> f64 {
        let mut matches = 0;
        for i in 8..size - 8 {
            let along = i as f64 + 0.5;
            for (x, y) in [(along, 6.5), (6.5, along)] {
                let dark = transform.apply(x, y).map(|point| self.dark_at(point));
                matches += usize::from(dark == Ok(i % 2 == 0));
            }
        }
        matches as f64 / (2 * (size - 16)) as f64
    }

    /// The color of each module: the mean of nine points around its center,
    /// or, if modules are only a few pixels large, the colors that best
    /// explain the pixels they share.
    pub fn sample(raster: &Raster, location: &QRLocation) -> Result<Grid<RGB>, Error> {
        if Self::side(location)? < Self::MIXED_SIDE {
            return Ok(Self::separate(raster, location));
        }
        let clamp = |value: f64, size: usize| (value.floor().max(0.0) as usize).min(size - 1);
        let mut out = Grid::new(location.size, [0; 3]);
        for row in 0..location.size {
            for column in 0..location.size {
                let mut total = [0u32; 3];
                for dy in [0.3, 0.5, 0.7] {
                    for dx in [0.3, 0.5, 0.7] {
                        let (x, y) = location
                            .transform
                            .apply(column as f64 + dx, row as f64 + dy)?;
                        let color =
                            raster.pixel(clamp(x, raster.width()), clamp(y, raster.height()));
                        for (sum, value) in total.iter_mut().zip(color) {
                            *sum += u32::from(value);
                        }
                    }
                }
                // The mean of values up to 255.
                out[(row, column)] = total.map(|sum| ((sum + 4) / 9) as u8);
            }
        }
        Ok(out)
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
    fn separate(raster: &Raster, location: &QRLocation) -> Grid<RGB> {
        const POINTS: usize = QRLocator::MIXED_POINTS;
        // One module more on each side, as the pixels at the border show both.
        let across = location.size + 2;
        let inside = |value: f64, size: usize| {
            (value >= 0.0 && value < size as f64).then_some(value as usize)
        };
        let along =
            |module: usize, i: usize| module as f64 - 1.0 + (i as f64 + 0.5) / POINTS as f64;
        // The pixels are numbered in the order they are met.
        let mut numbers = HashMap::new();
        let mut seen: Vec<[f64; 3]> = Vec::new();
        let mut counts: Vec<f64> = Vec::new();
        // The pixels under each point of each module, module by module.
        let mut points = vec![[None; POINTS * POINTS]; across * across];
        for (module, places) in points.iter_mut().enumerate() {
            for (i, place) in places.iter_mut().enumerate() {
                let point = location.transform.apply(
                    along(module % across, i % POINTS),
                    along(module / across, i / POINTS),
                );
                let pixel = point.ok().and_then(|(x, y)| {
                    Some((inside(x, raster.width())?, inside(y, raster.height())?))
                });
                *place = pixel.map(|(x, y)| {
                    let number = *numbers.entry((x, y)).or_insert(seen.len());
                    if number == seen.len() {
                        seen.push(raster.pixel(x, y).map(f64::from));
                        counts.push(0.0);
                    }
                    counts[number] += 1.0;
                    number
                });
            }
        }
        let mut colors = vec![[0.0f64; 3]; points.len()];
        // What the pixels show beyond the colors found so far.
        let mut rest = seen.clone();
        for _ in 0..Self::MIXED_ROUNDS {
            for (color, places) in colors.iter_mut().zip(&points) {
                let mut total = [0.0; 3];
                let mut count: f64 = 0.0;
                for &pixel in places.iter().flatten() {
                    for (sum, value) in total.iter_mut().zip(rest[pixel]) {
                        *sum += value;
                    }
                    count += 1.0;
                }
                for (value, sum) in color.iter_mut().zip(total) {
                    *value = (*value + sum / count.max(1.0)).clamp(0.0, 255.0);
                }
            }
            rest.copy_from_slice(&seen);
            for (color, places) in colors.iter().zip(&points) {
                for &pixel in places.iter().flatten() {
                    for (left, value) in rest[pixel].iter_mut().zip(color) {
                        *left -= value / counts[pixel];
                    }
                }
            }
        }
        Grid::from_fn(location.size, |row, column| {
            // The values are kept between 0 and 255.
            colors[(row + 1) * across + column + 1].map(|value| (value + 0.5).floor() as u8)
        })
    }
}
