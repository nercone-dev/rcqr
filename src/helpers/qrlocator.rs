use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use super::warp::Warp;
use crate::error::Error;
use crate::helpers::{Grid, Homography, Luma, Mirrored, Point, Processor, QRCode, QRPatch, QRView, QRViews, RGB, Raster};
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

/// The lines of an image that are searched for finder patterns at once.
#[derive(Clone, Copy)]
struct QRLines {
    /// Every so many rows of the image.
    step: usize,
    /// Whether it is those between them.
    others: bool,
    first: usize,
    count: usize,
}

impl QRLines {
    /// All lines of an image with so many rows, up to `band` at once.
    fn of(height: usize, step: usize, others: bool, band: usize) -> impl Iterator<Item = QRLines> {
        let every = (height - step / 2).div_ceil(step);
        let lines = if others { height - every } else { every };
        (0..lines).step_by(band).map(move |first| QRLines { step, others, first, count: band.min(lines - first) })
    }

    /// The row of the image that a line is, which kernels know, too.
    fn row_of(&self, line: usize) -> usize {
        let (line, middle) = (self.first + line, self.step / 2);
        if !self.others {
            return middle + line * self.step;
        }
        // With a step of 1 there are no others.
        let each = (self.step - 1).max(1);
        let place = line % each;
        line / each * self.step + place + usize::from(place >= middle)
    }
}

/// What the searches of an image for finder patterns, with other limits
/// between dark and light, have in common.
struct QRSearch {
    /// The number of pixels on each side of a tile.
    tile: usize,
    /// The least and the largest luma of each tile.
    ranges: Buffer<UInt2>,
    /// The smallest modules that are looked for, in pixels.
    least: f64,
    /// Every so many rows are searched; `None` for as many as the size of the image asks for.
    step: Option<usize>,
    /// The lines that are searched at once: as many that the memory stays small.
    band: usize,
    /// Memory for these lines, which [`QRLocatorKernels::crossings`] describes.
    dark: Buffer<u8>,
    starts: Buffer<u32>,
    found: Buffer<u32>,
    counts: Buffer<u32>,
}

impl QRSearch {
    fn new(processor: &Processor, luma: &Luma) -> Result<QRSearch, Error> {
        let (width, height) = (luma.width(), luma.height());
        // Kernels count pixels with 32 bits, and multiply lengths.
        Processor::count(width * height)?;
        Processor::count((width + 1).saturating_mul(QRLocatorKernels::MOST_SHARES))?;
        let tile = width.max(height).div_ceil(QRLocator::TILES).max(8);
        let tiles = [width.div_ceil(tile), height.div_ceil(tile)];
        let ranges = processor.buffer(tiles[0] * tiles[1])?;
        let kernel = QRLocatorKernels::tile_ranges(
            luma.buffer()?,
            Processor::count(width)?,
            Processor::count(height)?,
            Processor::count(tile)?,
            Processor::count((tile / 24).max(1))?,
            &ranges,
        );
        let size = [Processor::count(tiles[0])?, Processor::count(tiles[1])?];
        processor.run(kernel, size)?;
        let band = (QRLocatorKernels::BAND / width).clamp(1, height);
        Ok(QRSearch {
            tile,
            ranges,
            least: QRLocator::MIN_MODULE,
            step: None,
            band,
            dark: processor.buffer(band * QRLocatorKernels::line_length(width))?,
            starts: processor.buffer(band * QRLocatorKernels::line_length(width))?,
            found: processor.buffer(band * QRLocatorKernels::line_room(width) * 6)?,
            counts: processor.buffer(band)?,
        })
    }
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

    /// The same location in an image of which this one is the part that begins at (`x`, `y`).
    pub fn moved(&self, x: f64, y: f64) -> QRLocation {
        QRLocation { transform: self.transform.moved(x, y), ..*self }
    }

    /// The same location in an image that is this many times as large.
    pub fn scaled(&self, factor: f64) -> QRLocation {
        QRLocation { transform: self.transform.scaled(factor), ..*self }
    }

    /// Whether this is the other location seen in a mirror: the same place
    /// with rows and columns exchanged.
    pub fn mirrors(&self, other: &QRLocation) -> bool {
        self.size == other.size && self.transform == other.transform.transposed()
    }

    /// Whether reading at either location gives about the same colors.
    pub fn is_near(&self, other: &QRLocation) -> bool {
        self.is_within(other, Self::SAME)
    }

    /// Whether all corners of the other one are within so many modules of those of this one.
    pub fn is_within(&self, other: &QRLocation, modules: f64) -> bool {
        let (Some(a), Some(b)) = (self.corners(), other.corners()) else {
            return false;
        };
        let distance = |(x0, y0): Point, (x1, y1): Point| (x1 - x0).hypot(y1 - y0);
        let module = distance(a[0], a[1]).min(distance(a[0], a[2])) / self.size as f64;
        self.size == other.size && self.inverted == other.inverted && a.into_iter().zip(b).all(|(a, b)| distance(a, b) < modules * module)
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
    /// The same finder pattern in an image that is this many times as large.
    fn scaled(&self, factor: f64) -> QRFinder {
        QRFinder { x: self.x * factor, y: self.y * factor, module: self.module * factor, hits: self.hits }
    }

    fn distance(&self, other: &QRFinder) -> f64 {
        (other.x - self.x).hypot(other.y - self.y)
    }

    /// Whether the other is at about the same place, so that both are the same finder pattern.
    fn is_near(&self, other: &QRFinder) -> bool {
        (self.x - other.x).abs().max((self.y - other.y).abs()) < 2.0 * self.module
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
        (size <= QRLocator::MAX_ESTIMATE).then_some(QRPair { a, b, modules, module, size })
    }

    /// Both finder patterns with the sides that their modules have if they
    /// are side by side, and then if they are on the diagonal.
    fn axes(&self) -> [(QRFinder, Point, Point); 4] {
        let distance = self.a.distance(&self.b);
        let unit = ((self.b.x - self.a.x) / distance, (self.b.y - self.a.y) / distance);
        let scale = Self::DIAGONAL;
        let turned = ((unit.0 - unit.1) * scale, (unit.0 + unit.1) * scale);
        let sides = |finder: QRFinder, module: f64, (x, y): Point, scale: f64| {
            let (x, y) = (x * module * scale, y * module * scale);
            (finder, (x, y), (-y, x))
        };
        let [first, second] = self.modules;
        [sides(self.a, first, unit, 1.0), sides(self.b, second, unit, 1.0), sides(self.a, first, turned, scale), sides(self.b, second, turned, scale)]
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
    /// Whether finder patterns were only searched for in some rows.
    left_out: bool,
    /// The candidates that were found in these. Symbols of them alone are not looked for again.
    tried: Vec<QRFinder>,
}

/// A step on the way through the possible places of QR codes.
enum QRStep {
    /// Symbols with three finder patterns, by the threshold and whether dark modules are lighter.
    Whole(f64, bool),
    /// Symbols of the steps before of which one finder pattern is covered.
    Covered,
    /// As the first one, for finder patterns in rows that were left out there.
    Others(usize),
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
    /// Keep some candidates in reserve. As symbols are read, their finders
    /// drop out and the next threshold can consider the smaller ones.
    pub const MAX_FINDERS: usize = Self::GROUP * Self::THRESHOLDS.len();
    const GROUP: usize = 36;
    const MAX_FAILED_WARPS: usize = 6;
    /// Places within a module of each other show the same symbol. If it could not be read in so many
    /// of them, it is damaged.
    const MAX_RETRIES: usize = 8;
    /// So many triples in a row that have a place for a symbol, but show none, tell that the image has no more.
    const MAX_FAILED_TRIPLES: usize = 256;
    /// The most modules that are taken apart ([`QRPatch`]) in all places, each of which takes many
    /// times as long as one that is only looked at.
    pub const MAX_PATCHED_MODULES: usize = 1 << 18;
    /// The most modules that are looked at in all places where symbols may be. Images with
    /// many symbols need less than a tenth of it, those made to be slow would take more (.docs/design.md).
    pub const MAX_TRIED_MODULES: usize = 1 << 21;
    pub const MAX_TRIPLES: usize = 36;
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
    pub fn new(raster: &Raster, inverted: bool, threshold: f64) -> Result<QRLocator, Error> {
        Self::from_luma(Arc::new(raster.to_luma()?), inverted, threshold)
    }

    /// The same as [`Self::new`], for several locators that share an image.
    pub fn from_luma(luma: Arc<Luma>, inverted: bool, threshold: f64) -> Result<QRLocator, Error> {
        let search = QRSearch::new(Processor::shared()?, &luma)?;
        Self::with_search(luma, inverted, threshold, &search)
    }

    fn with_search(luma: Arc<Luma>, inverted: bool, threshold: f64, search: &QRSearch) -> Result<QRLocator, Error> {
        let threshold = if threshold > 0.0 && threshold < 1.0 { threshold } else { Self::THRESHOLDS[0] };
        let columns = luma.width().div_ceil(search.tile);
        let mut locator = QRLocator {
            inverted,
            tile: search.tile,
            columns,
            limits: Self::tile_limits(search, columns, inverted, threshold)?,
            finders: Vec::new(),
            left_out: false,
            tried: Vec::new(),
            luma,
        };
        locator.search(search)?;
        Ok(locator)
    }

    /// The same with the finder patterns in every row. Only symbols with one
    /// that was not found before are looked for.
    fn with_every_row(mut self, search: &QRSearch) -> Result<QRLocator, Error> {
        let found = Self::merge(&self.scan(search, 1, false)?);
        self.left_out = false;
        self.tried = std::mem::replace(&mut self.finders, Self::likeliest(found));
        self.tried.truncate(Self::GROUP);
        Ok(self)
    }

    /// Whether a finder pattern was not found before.
    fn is_new(&self, finder: &QRFinder) -> bool {
        !self.tried.iter().any(|old| old.is_near(finder))
    }

    /// Yields the possible places of QR codes, the likelier ones first.
    ///
    /// Symbols with three finder patterns come first, then those of which
    /// one is covered. In a large image, all of this is done once more with the
    /// rows that were left out. A place that is about the same as an earlier one
    /// is left out. An error, which only a failure of the device can be, is the last.
    pub fn locate(raster: &Raster) -> Result<impl Iterator<Item = Result<QRLocation, Error>> + use<>, Error> {
        let mut known: Vec<QRLocation> = Vec::new();
        let places = Self::passes(raster)?.flat_map(|pass| -> Box<dyn Iterator<Item = Result<QRLocation, Error>>> {
            match pass {
                Ok((locator, true)) => Box::new(locator.into_partial_locations()),
                Ok((locator, false)) => Box::new(locator.into_locations()),
                Err(e) => Box::new(std::iter::once(Err(e))),
            }
        });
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

    /// Each threshold and polarity, first with all three finders, then with two.
    fn passes(raster: &Raster) -> Result<impl Iterator<Item = Result<(Self, bool), Error>> + use<>, Error> {
        let luma = Arc::new(raster.to_luma()?);
        let search = QRSearch::new(Processor::shared()?, &luma)?;
        let luma_side = luma.width().min(luma.height());
        let kinds = Self::THRESHOLDS.into_iter().flat_map(|threshold| [(threshold, false), (threshold, true)]);
        let steps = kinds
            .map(|(threshold, inverted)| QRStep::Whole(threshold, inverted))
            .chain([QRStep::Covered])
            .chain((0..2 * Self::THRESHOLDS.len()).map(QRStep::Others))
            .chain([QRStep::Covered])
            // An image with less than one pixel per module shows none.
            .filter(move |_| luma_side as f64 >= Self::MIN_MODULE * QRCode::MIN_SIZE as f64);
        // Those with which covered symbols are still to be looked for, and those that left out rows.
        let mut locators: Vec<QRLocator> = Vec::new();
        let mut hasty: Vec<QRLocator> = Vec::new();

        let places = steps.flat_map(move |step| -> Box<dyn Iterator<Item = Result<(Self, bool), Error>>> {
            let locator = match step {
                QRStep::Whole(threshold, inverted) => Self::with_search(luma.clone(), inverted, threshold, &search),
                QRStep::Covered => {
                    let locators = std::mem::take(&mut locators);
                    return Box::new(locators.into_iter().map(|locator| Ok((locator, true))));
                }
                QRStep::Others(number) => match hasty.get(number) {
                    Some(locator) => locator.clone().with_every_row(&search),
                    None => return Box::new(std::iter::empty()),
                },
            };
            let locator = match locator {
                Ok(locator) => locator,
                Err(e) => return Box::new(std::iter::once(Err(e))),
            };
            if locator.finders.len() >= 2 {
                locators.push(locator.clone());
            }
            if locator.left_out {
                hasty.push(locator.clone());
            }
            Box::new(std::iter::once(Ok((locator, false))))
        });
        Ok(places)
    }

    /// Reads the symbols in an image, or one of them unless `all` are asked for: first in its pixels
    /// as they are, and then, for what was not found or could not be read there, in `views` of it.
    ///
    /// `decode` reads a symbol from the colors of its modules, and `restore` one whose modules
    /// have to be taken apart first.
    pub(crate) fn read_symbols<T>(
        raster: &Raster,
        all: bool,
        views: &[QRView],
        decode: impl Fn(&Grid<RGB>, QRLocation) -> Result<T, Error>,
        restore: impl Fn(&QRPatch, QRLocation) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        let mut occupied = Vec::new();
        let (mut readings, problem) = Self::read_pixels(raster, all, &mut occupied, decode)?;
        if all || readings.is_empty() {
            readings.extend(Self::read_views(raster, all, views, &mut occupied, restore)?);
        }
        if readings.is_empty() && !all { Err(problem) } else { Ok(readings) }
    }

    /// Reads symbols in the pixels as they are. If there is none, the error tells why.
    ///
    /// Stop trying alternate thresholds, mirror images and covered corners
    /// for finders that already yielded a symbol, which are added to `occupied`. Equal data elsewhere count.
    fn read_pixels<T>(
        raster: &Raster,
        all: bool,
        occupied: &mut Vec<QRFinder>,
        decode: impl Fn(&Grid<RGB>, QRLocation) -> Result<T, Error>,
    ) -> Result<(Vec<T>, Error), Error> {
        let mut readings = Vec::new();
        let mut known: Vec<QRLocation> = Vec::new();
        let mut problem = Error::NotFound;
        let mut failed_warps = 0;
        let mut tried = 0;
        'passes: for pass in Self::passes(raster)? {
            let (mut locator, partial) = pass?;
            locator.finders.retain(|f| !occupied.iter().any(|old| old.is_near(f)));
            if locator.finders.len() < if partial { 2 } else { 3 } {
                continue;
            }
            let triples = if partial { locator.partial_triples()? } else { locator.triples() };
            let locator = Arc::new(locator);
            for triple in triples {
                if triple.iter().any(|f| occupied.iter().any(|old| old.is_near(f))) {
                    continue;
                }
                let mut try_colors = |colors: &Grid<RGB>, location| match decode(colors, location) {
                    Ok(reading) => Ok(Some(reading)),
                    Err(e) if e.is_of_device() => Err(e),
                    Err(e) => {
                        problem = e;
                        Ok(None)
                    }
                };
                let mut result = None;
                let options = if partial { locator.uncover(triple)? } else { vec![triple] };
                'attempts: for choice in options {
                    let mut last: Option<(QRLocation, Grid<RGB>)> = None;
                    for location in locator.clone().fit_both(choice) {
                        let location = location?;
                        if known.iter().any(|other| location.is_near(other)) {
                            continue;
                        }
                        known.push(location);
                        tried += location.size * location.size;
                        if tried > Self::MAX_TRIED_MODULES {
                            break 'passes;
                        }
                        let colors = match last.take() {
                            Some((other, colors)) if location.mirrors(&other) => Self::transpose(&colors),
                            _ => match Self::sample(raster, &location) {
                                Ok(colors) => colors,
                                Err(e) if e.is_of_device() => return Err(e),
                                Err(_) => continue,
                            },
                        };
                        result = try_colors(&colors, location)?;
                        if result.is_some() {
                            break 'attempts;
                        }
                        last = Some((location, colors));
                    }
                }
                if result.is_none() && !partial && failed_warps < Self::MAX_FAILED_WARPS {
                    match locator.bent(raster, triple) {
                        Ok(Some((location, colors))) => {
                            result = try_colors(&colors, location)?;
                            if result.is_none() {
                                let mirror = QRLocation { transform: location.transform.transposed(), ..location };
                                result = try_colors(&Self::transpose(&colors), mirror)?;
                            }
                            failed_warps += usize::from(result.is_none());
                        }
                        Err(e) if e.is_of_device() => return Err(e),
                        _ => {}
                    }
                }
                if let Some(reading) = result {
                    readings.push(reading);
                    if !all {
                        return Ok((readings, problem));
                    }
                    occupied.extend(triple);
                }
            }
        }
        Ok((readings, problem))
    }

    /// Reads symbols that are seen in these views of the image. Their colors are taken from the
    /// image itself. Finder patterns in `occupied` belong to symbols that were read, and those of
    /// the symbols that are read here are added.
    fn read_views<T>(
        raster: &Raster,
        all: bool,
        views: &[QRView],
        occupied: &mut Vec<QRFinder>,
        restore: impl Fn(&QRPatch, QRLocation) -> Result<T, Error>,
    ) -> Result<Vec<T>, Error> {
        let mut readings = Vec::new();
        if views.is_empty() {
            return Ok(readings);
        }
        let mut looks = QRViews::new(raster.to_luma()?);
        let mut known: Vec<QRLocation> = Vec::new();
        let mut patched = 0;
        let mut failures = 0;
        for &view in views {
            let Some(luma) = looks.look(view)? else {
                continue;
            };
            let luma = Arc::new(luma);
            let search = QRSearch { least: view.least_module(), step: Some(view.step()), ..QRSearch::new(Processor::shared()?, &luma)? };
            let scale = view.scale();
            for (threshold, inverted) in QRView::THRESHOLDS {
                let mut locator = Self::with_search(luma.clone(), inverted, threshold, &search)?;
                locator.finders.retain(|finder| !occupied.iter().any(|old| old.is_near(&finder.scaled(scale))));
                let triples = locator.triples();
                let locator = Arc::new(locator);
                for triple in triples {
                    let finders = triple.map(|finder| finder.scaled(scale));
                    if finders.iter().any(|finder| occupied.iter().any(|old| old.is_near(finder))) {
                        continue;
                    }
                    if failures == Self::MAX_FAILED_TRIPLES {
                        return Ok(readings);
                    }
                    let mut last: Option<(QRLocation, QRPatch)> = None;
                    let before = patched;
                    for location in locator.clone().fit_both(triple) {
                        let location = location?.scaled(scale);
                        let retries = known.iter().filter(|other| location.is_within(other, 1.0)).count();
                        if retries >= Self::MAX_RETRIES || known.iter().any(|other| location.is_near(other)) {
                            continue;
                        }
                        known.push(location);
                        patched += location.size * location.size;
                        if patched > Self::MAX_PATCHED_MODULES {
                            return Ok(readings);
                        }
                        let patch = match last.take() {
                            Some((other, patch)) if location.mirrors(&other) => Ok(patch.transposed()),
                            _ => QRPatch::new(raster, &location),
                        };
                        match patch.and_then(|patch| restore(&patch, location).inspect_err(|_| last = Some((location, patch)))) {
                            Ok(reading) => {
                                readings.push(reading);
                                if !all {
                                    return Ok(readings);
                                }
                                occupied.extend(finders);
                                // What was read does not count.
                                (failures, patched) = (0, before);
                                break;
                            }
                            Err(e) if e.is_of_device() => return Err(e),
                            Err(_) => {}
                        }
                    }
                    failures += usize::from(patched > before);
                }
            }
        }
        Ok(readings)
    }

    fn transpose(colors: &Grid<RGB>) -> Grid<RGB> {
        Grid::from_fn(colors.size(), |row, column| colors[(column, row)])
    }

    /// A crease can move whole rows off the timing pattern of any single
    /// projective map. Require three convincing finders and a fourth anchor
    /// before tracing local module boundaries.
    fn bent(&self, raster: &Raster, [corner, a, b]: [QRFinder; 3]) -> Result<Option<(QRLocation, Grid<RGB>)>, Error> {
        let turn = (a.x - corner.x) * (b.y - corner.y) - (a.y - corner.y) * (b.x - corner.x);
        let (right, bottom) = if turn > 0.0 { (a, b) } else { (b, a) };
        let Some((version, _, _)) = self.dimensions(&corner, &right, &bottom) else {
            return Ok(None);
        };
        let Ok(size) = QRCode::size_of(version as usize) else {
            return Ok(None);
        };
        let length = (size - 7) as f64;
        let step = |f: QRFinder| ((f.x - corner.x) / length, (f.y - corner.y) / length);
        let (u, v) = (step(right), step(bottom));
        let origin = (corner.x - 3.5 * (u.0 + v.0), corner.y - 3.5 * (u.1 + v.1));
        let affine = Homography::from_axes(origin, u, v);
        let far = size as f64 - 3.5;
        let centers = [(3.5, 3.5), (far, 3.5), (3.5, far)];
        let (points, expected) = Self::squares(&Self::FINDER);
        let scores = self.agreeing(&[affine], &centers, &points, &expected, 0)?;
        if scores.iter().flatten().sum::<usize>() < 3 * 68 {
            return Ok(None);
        }
        let align = far - 3.0;
        let expected = (align, align);
        let alignment = if version > 1 {
            let pattern = QRPattern { rings: &Self::ALIGNMENT, least: 23, expected, reach: (size / 8).clamp(4, 10) as i32 };
            let Some(found) = self.pattern(&affine, &pattern)? else {
                return Ok(None);
            };
            found
        } else {
            if self.timing_score(size, &affine)? < 0.7 {
                return Ok(None);
            }
            affine.apply(align, align)?
        };
        let warp = Warp::new(size, affine, alignment)?;
        let side = size as f64;
        let corners = [(0.0, 0.0), (side, 0.0), (0.0, side), (side, side)];
        let mut target = corners;
        for p in &mut target {
            *p = warp.project(p.0, p.1)?;
        }
        let transform = Homography::from_points(&corners, &target)?;
        let location = QRLocation { size, transform, inverted: self.inverted };
        Ok(Some((location, warp.sample(raster, &self.luma, self.inverted)?)))
    }

    /// On a projected line the derivative varies as the inverse square of
    /// the denominator. Its geometric mean at the ends is the secant slope.
    fn dimensions(&self, corner: &QRFinder, right: &QRFinder, bottom: &QRFinder) -> Option<(i32, f64, f64)> {
        let side = |other: &QRFinder| {
            let near = self.span(corner, other);
            let far = self.span(other, corner);
            (corner.distance(other) / (near * far).sqrt(), (near / far).sqrt())
        };
        let (width, u) = side(right);
        let (height, v) = side(bottom);
        let estimate = (width + height) / 2.0;
        if estimate + 7.0 > Self::MAX_ESTIMATE || (width - height).abs() > 0.25 * estimate {
            return None;
        }
        Some((((estimate - 10.0) / 4.0 + 0.5).floor() as i32, u, v))
    }

    /// Use the change in scale between finders to predict the fourth corner.
    fn perspective(&self, corner: QRFinder, right: QRFinder, bottom: QRFinder) -> Result<Vec<QRLocation>, Error> {
        let mut places = Vec::new();
        if [corner, right, bottom].iter().any(|f| f.hits == 0) {
            return Ok(places);
        }
        let Some((nearest, u, v)) = self.dimensions(&corner, &right, &bottom) else {
            return Ok(places);
        };
        // Keep the denominator positive even at the outer corners.
        if u + v < 1.3 {
            return Ok(places);
        }
        for version in [nearest, nearest - 1, nearest + 1] {
            let Ok(size) = QRCode::size_of(version as usize) else {
                continue;
            };
            let far = size as f64 - 3.5;
            let mut source = [(3.5, 3.5), (far, 3.5), (3.5, far), (far, far)];
            let mut target = [(corner.x, corner.y), (right.x, right.y), (bottom.x, bottom.y), (0.0, 0.0)];
            let project = |target: &mut [Point; 4]| {
                let (x, y) = target[0];
                target[3] =
                    (x + (u * (target[1].0 - x) + v * (target[2].0 - x)) / (u + v - 1.0), y + (u * (target[1].1 - y) + v * (target[2].1 - y)) / (u + v - 1.0));
                Homography::from_points(&source, target)
            };
            let initial = project(&mut target)?;
            // The midpoint of a projected finder is biased towards the camera.
            // Recenter it in module coordinates.
            for (&point, place) in source[..3].iter().zip(&mut target) {
                let x = point.0 + self.offset(&initial, point, (1.0, 0.0), 3.0)?;
                let y = point.1 + self.offset(&initial, point, (0.0, 1.0), 3.0)?;
                *place = initial.apply(x, y)?;
            }
            let mut transform = project(&mut target)?;
            let (points, expected) = Self::squares(&Self::FINDER);
            let matches = self.agreeing(&[transform], &source[..3], &points, &expected, 0)?;
            if matches.iter().flatten().sum::<usize>() < 3 * Self::FINDER_MATCHES || self.timing_score(size, &transform)? < 0.63 {
                continue;
            }
            if version > 1 {
                let expected = (size as f64 - 6.5, size as f64 - 6.5);
                let pattern = QRPattern { rings: &Self::ALIGNMENT, least: Self::ALIGNMENT_MATCHES, expected, reach: (size / 12).max(3) as i32 };
                if let Some(found) = self.pattern(&transform, &pattern)? {
                    source[3] = expected;
                    target[3] = found;
                    transform = Homography::from_points(&source, &target)?;
                }
            } else {
                transform = self.settle(&source, &target, size)?;
            }
            if self.timing_score(size, &transform)? >= 0.7 {
                places.push(QRLocation { size, transform, inverted: self.inverted });
            }
        }
        Ok(places)
    }

    /// For each tile, the luma from which (inverted) or up to which a pixel is dark.
    fn tile_limits(search: &QRSearch, columns: usize, inverted: bool, threshold: f64) -> Result<Mirrored<i32>, Error> {
        let processor = Processor::shared()?;
        // By the difference between the brightest and the darkest pixel, so that every
        // device rounds alike.
        let ways: Vec<i32> = (0..256).map(|difference| (f64::from(difference) * threshold).ceil() as i32).collect();
        let tiles = search.ranges.len();
        let limits = processor.buffer(tiles)?;
        let kernel = QRLocatorKernels::tile_limits(&search.ranges, &processor.upload(&ways)?, Self::MIN_CONTRAST as u32, u32::from(inverted), &limits);
        let size = [Processor::count(columns)?, Processor::count(tiles / columns)?];
        processor.run(kernel, size)?;
        Mirrored::from_buffer(limits)
    }

    /// The luma from which (inverted) or up to which a pixel is dark.
    fn limit_at(&self, x: usize, y: usize) -> i32 {
        self.limits[y / self.tile * self.columns + x / self.tile]
    }

    fn is_dark<T: PartialOrd>(&self, value: T, limit: T) -> bool {
        if self.inverted { value >= limit } else { value <= limit }
    }

    /// Whether a point is dark, by the brightness between the pixels around
    /// it. Outside the image nothing is.
    fn dark_at(&self, (x, y): Point) -> bool {
        let inside = x >= 0.0 && y >= 0.0 && x < self.luma.width() as f64 && y < self.luma.height() as f64;
        inside && {
            let limit = self.limit_at(x as usize, y as usize);
            self.is_dark(self.luma.at(x, y), f64::from(limit))
        }
    }

    // Finder patterns

    /// The finder pattern candidates, those crossed most often first.
    pub fn finders(&self) -> &[QRFinder] {
        &self.finders
    }

    fn search(&mut self, search: &QRSearch) -> Result<(), Error> {
        let step = search.step.unwrap_or((self.luma.height() / Self::SCAN_LINES).max(1));
        let mut crossed = self.scan(search, step, false)?;
        let mut found = Self::merge(&crossed);
        // A step that was asked for stays.
        self.left_out = step > 1 && search.step.is_none();
        if found.len() < 3 && self.left_out {
            crossed.extend(self.scan(search, step, true)?);
            // Stable: those of a row stay in their order.
            crossed.sort_by_key(|&(row, _)| row);
            found = Self::merge(&crossed);
            self.left_out = false;
        }
        self.finders = Self::likeliest(found);
        Ok(())
    }

    /// The candidates crossed most often, these first.
    fn likeliest(mut found: Vec<QRFinder>) -> Vec<QRFinder> {
        found.sort_by_key(|finder| std::cmp::Reverse(finder.hits));
        found.truncate(Self::MAX_FINDERS);
        found
    }

    /// What looks like a finder pattern along rows `step` pixels apart, or
    /// those between them, and along the column and the row through its
    /// center. They are in the order of the rows, which come with them.
    fn scan(&self, search: &QRSearch, step: usize, others: bool) -> Result<Vec<(usize, QRFinder)>, Error> {
        let processor = Processor::shared()?;
        let width = self.luma.width();
        let room = QRLocatorKernels::line_room(width) * 6;
        let mut finders = Vec::new();
        let mut counts = vec![0; search.band];
        let mut found = Vec::new();
        for lines in QRLines::of(self.luma.height(), step, others, search.band) {
            let kernel = QRLocatorKernels::crossings(
                self.luma.buffer()?,
                self.limits.buffer()?,
                Processor::count(width)?,
                Processor::count(self.tile)?,
                self.inverted,
                Processor::count(lines.step)?,
                u32::from(lines.others),
                Processor::count(lines.first)?,
                (search.least * 7.0) as u32 - 1,
                &search.dark,
                &search.starts,
                &search.found,
                &search.counts,
            );
            processor.run(kernel, Processor::count(lines.count)?)?;
            let counts = &mut counts[..lines.count];
            search.counts.slice(..lines.count).read_into(counts)?;
            for (line, &count) in counts.iter().enumerate().filter(|(_, count)| **count > 0) {
                let length = count as usize * 6;
                // More than there is room for can only come from a device that is broken.
                if length > room {
                    return Err(Error::Device);
                }
                found.resize(length, 0);
                search.found.slice(line * room..line * room + length).read_into(&mut found)?;
                let row = lines.row_of(line);
                let edges = found.as_chunks::<6>().0;
                finders.extend(edges.iter().filter_map(|edges| Some((row, self.finder(row, edges.map(|edge| edge as usize))?))));
            }
        }
        Ok(finders)
    }

    /// The finder pattern in five runs of a row that begin and end before
    /// these pixels, if the edges between them and those along the column
    /// and the row through its center have the proportions of one.
    fn finder(&self, y: usize, starts: [usize; 6]) -> Option<QRFinder> {
        let row = self.luma.row(y);
        let limits = &self.limits[y / self.tile * self.columns..][..self.columns];
        // All are often in the same tile, and a division takes as long as the rest.
        let (mut first, mut limit) = (0, limits[0]);
        // Between the centers of two pixels, or where the row begins or ends.
        let edges = starts.map(|x| {
            if x == 0 || x >= row.len() {
                return x as f64;
            }
            if x - first >= self.tile {
                let column = x / self.tile;
                (first, limit) = (column * self.tile, limits[column]);
            }
            x as f64 - 0.5 + Self::crossing(limit, row[x - 1], row[x])
        });
        Self::module_of(edges)?;
        let [first, _, c, d, _, last] = edges;
        let (x, longest) = (((c + d) / 2.0) as usize, last - first);
        let (down, height) = self.cross(x, y, true, longest)?;
        let (across, width) = self.cross(x, down.floor() as usize, false, longest)?;
        Some(QRFinder { x: across, y: down, module: (width + height) / 2.0, hits: 1 })
    }

    /// The module size if the five runs between these edges have the
    /// proportions 1:1:3:1:1 of a finder pattern.
    fn module_of([a, b, c, d, e, f]: [f64; 6]) -> Option<f64> {
        let runs = [b - a, c - b, d - c, e - d, f - e];
        let module = runs.iter().sum::<f64>() / 7.0;
        let slack = module * QRLocatorKernels::SLACK;
        let fits = [0, 1, 3, 4].into_iter().all(|i| (runs[i] - module).abs() < slack) && (runs[2] - module * 3.0).abs() < slack * 2.0;
        (fits && module >= Self::MIN_MODULE).then_some(module)
    }

    /// Where the brightness passes `limit` between the centers of two
    /// neighboring pixels with these values, as a share of the way.
    fn crossing(limit: i32, before: u8, after: u8) -> f64 {
        if before == after {
            return 0.5;
        }
        let (before, after) = (i32::from(before), i32::from(after));
        (f64::from(limit - before) / f64::from(after - before)).clamp(0.0, 1.0)
    }

    /// The center and the module size of a finder pattern on the horizontal
    /// or vertical line through a pixel, measured along that line.
    fn cross(&self, x: usize, y: usize, vertical: bool, longest: f64) -> Option<(f64, f64)> {
        let (width, height) = (self.luma.width(), self.luma.height());
        if x >= width || y >= height {
            return None;
        }
        // The value of a pixel of the line, and the limit there; `None` outside the image.
        let (start, size) = if vertical { (y, height) } else { (x, width) };
        let look = |at: Option<usize>| {
            let at = at.filter(|&at| at < size)?;
            let (x, y) = if vertical { (x, at) } else { (at, y) };
            Some((self.luma.data()[y * width + x], self.limit_at(x, y)))
        };
        let dark = |at| look(at).is_some_and(|(value, limit)| self.is_dark(i32::from(value), limit));
        if !dark(Some(start)) {
            return None;
        }
        let mut edges = [0.0; 6];
        for (side, sign) in [-1, 1].into_iter().enumerate() {
            let place = |distance: isize| start.checked_add_signed(sign * distance);
            let mut distance = 1;
            for (edge, state) in [true, false, true].into_iter().enumerate() {
                while dark(place(distance)) == state {
                    distance += 1;
                    if distance as f64 > longest {
                        return None;
                    }
                }
                let way = match (look(place(distance)), look(place(distance - 1))) {
                    (Some((after, limit)), Some((before, _))) => Self::crossing(limit, before, after),
                    // The image ends half a pixel from the center of the last one.
                    _ => 0.5,
                };
                let (sign, at) = (sign as f64, start as f64 + (sign * distance) as f64);
                // The sides are measured away from the middle, and the edges are in order.
                let number = if side == 0 { 2 - edge } else { 3 + edge };
                edges[number] = at + 0.5 - sign * (1.0 - way);
                distance += 1;
            }
        }
        let module = Self::module_of(edges)?;
        Some(((edges[0] + edges[5]) / 2.0, module))
    }

    /// The candidates that these are, crossed at least [`Self::MIN_HITS`] times.
    fn merge(crossed: &[(usize, QRFinder)]) -> Vec<QRFinder> {
        let mut found: Vec<QRFinder> = Vec::new();
        // The indexes of the candidates that reach into each cell of the image, so that
        // only those nearby are compared.
        let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        let cell = |value: f64| (value.floor() as i64).div_euclid(Self::CELL);
        for (_, new) in crossed {
            let near = cells.get(&(cell(new.x), cell(new.y)));
            let same = near.into_iter().flatten().copied().find(|&i| found[i].is_near(new));
            let Some(same) = same else {
                let reach = 2.0 * new.module;
                for column in cell(new.x - reach)..=cell(new.x + reach) {
                    for row in cell(new.y - reach)..=cell(new.y + reach) {
                        cells.entry((column, row)).or_default().push(found.len());
                    }
                }
                found.push(*new);
                continue;
            };
            let old = &mut found[same];
            let hits = f64::from(old.hits);
            let total = hits + 1.0;
            old.x = (old.x * hits + new.x) / total;
            old.y = (old.y * hits + new.y) / total;
            old.module = (old.module * hits + new.module) / total;
            old.hits += 1;
        }
        found.retain(|finder| finder.hits >= Self::MIN_HITS);
        found
    }

    // Symbols

    /// Yields the possible places of QR codes of this polarity with three
    /// finder patterns, the likelier ones first.
    pub fn into_locations(self) -> impl Iterator<Item = Result<QRLocation, Error>> {
        let triples = self.triples();
        let locator = Arc::new(self);
        triples.into_iter().flat_map(move |triple| locator.clone().fit_both(triple))
    }

    fn triples(&self) -> Vec<[QRFinder; 3]> {
        let finders = &self.finders[..self.finders.len().min(Self::GROUP)];
        let new: Vec<bool> = finders.iter().map(|f| self.is_new(f)).collect();
        let mut triples = Vec::new();
        for (i, &corner) in finders.iter().enumerate() {
            for (j, &a) in finders.iter().enumerate() {
                for (k, &b) in finders.iter().enumerate().skip(j + 1) {
                    if i == j || i == k || ![i, j, k].into_iter().any(|i| new[i]) {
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
        triples.into_iter().map(|(_, triple)| triple).collect()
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
        let locator = Arc::new(self);
        let places = triples.into_iter().flat_map(move |triple| {
            // Only searched for once it is needed, as that takes far longer than the rest.
            let (fits, problem) = match locator.uncover(triple) {
                Ok(triples) => (triples, None),
                Err(e) => (Vec::new(), Some(Err(e))),
            };
            let locator = locator.clone();
            fits.into_iter().flat_map(move |triple| locator.clone().fit_both(triple)).chain(problem)
        });
        places.chain(problem)
    }

    /// The likeliest triples that two of the finder patterns can belong to.
    fn partial_triples(&self) -> Result<Vec<[QRFinder; 3]>, Error> {
        let mut pairs = Vec::new();
        let mut axes = Vec::new();
        for (i, a) in self.finders.iter().take(Self::GROUP).enumerate() {
            for b in &self.finders[..i] {
                if !self.is_new(a) && !self.is_new(b) {
                    continue;
                }
                if let Some(pair) = QRPair::new(self, *a, *b) {
                    axes.extend(pair.axes());
                    pairs.push(pair);
                }
            }
        }
        let scores = self.resemblances(&axes)?;
        let mut triples: Vec<(usize, [QRFinder; 3])> =
            pairs.iter().zip(scores.chunks(4)).flat_map(|(pair, scores)| self.complete(pair, scores[0] + scores[1], scores[2] + scores[3])).collect();
        // Stable: of equal scores, the finder patterns crossed more often come first.
        triples.sort_by_key(|&(score, _)| std::cmp::Reverse(score));
        triples.truncate(Self::MAX_PAIRS);
        Ok(triples.into_iter().map(|(_, triple)| triple).collect())
    }

    /// The symbols with these finder patterns: the corner, and the other two
    /// in any order. They are followed by the same ones moved to where they fit best.
    fn fit_both(self: Arc<Self>, [corner, a, b]: [QRFinder; 3]) -> impl Iterator<Item = Result<QRLocation, Error>> {
        let turn = (a.x - corner.x) * (b.y - corner.y) - (a.y - corner.y) * (b.x - corner.x);
        let (right, bottom) = if turn > 0.0 { (a, b) } else { (b, a) };
        let projection = self.clone();
        let perspective = std::iter::once_with(move || match projection.perspective(corner, right, bottom) {
            Ok(places) => places.into_iter().map(Ok).collect::<Vec<_>>(),
            Err(e) if e.is_of_device() => vec![Err(e)],
            Err(_) => Vec::new(),
        })
        .flatten();
        let mut fits = self.clone().fit(corner, right, bottom).chain(perspective);
        let mut found = VecDeque::new();
        // Only moved if the places as they are cannot be read.
        let places = std::iter::from_fn(move || match fits.next() {
            Some(Ok(location)) => {
                found.push_back(location);
                Some(Ok(location))
            }
            Some(Err(e)) => {
                found.clear();
                Some(Err(e))
            }
            None => found.pop_front().map(|location| self.refine(&location)),
        });
        // The patterns are the same in a mirrored symbol, whose rows are the columns seen.
        let places = places.flat_map(|location| {
            let mirrored = location.map(|location| QRLocation { transform: location.transform.transposed(), ..location });
            // An error is not needed twice.
            [Some(location), mirrored.ok().map(Ok)]
        });
        places.flatten()
    }

    /// The triples (the corner first) that two finder patterns can belong
    /// to, with the number of modules of the two that are as they should be.
    /// The third one is where it should be, whether it is seen there or not.
    ///
    /// `beside` and `across` are these numbers if the two are side by side,
    /// and if they are on the diagonal.
    fn complete(&self, pair: &QRPair, beside: usize, across: usize) -> Vec<(usize, [QRFinder; 3])> {
        let QRPair { ref a, ref b, module, size, .. } = *pair;
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let mut out = Vec::new();
        // Side by side: the third one is beside either of them.
        if beside >= 2 * Self::FINDER_MATCHES {
            for sign in [1.0, -1.0] {
                let (x, y) = (-dy * sign, dx * sign);
                let side = QRFinder { x: a.x + x, y: a.y + y, module, hits: 0 };
                if self.alternates(a, b, &side, size) {
                    for (corner, other) in [(a, b), (b, a)] {
                        let third = QRFinder { x: corner.x + x, y: corner.y + y, ..side };
                        out.push((beside, [*corner, *other, third]));
                    }
                }
            }
        }
        // On the diagonal: the third one is the corner between them.
        if across >= 2 * Self::FINDER_MATCHES {
            for sign in [1.0, -1.0] {
                let corner = QRFinder { x: (a.x + b.x - dy * sign) / 2.0, y: (a.y + b.y + dx * sign) / 2.0, module: module * QRPair::DIAGONAL, hits: 0 };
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
        let (x, y) = ((neighbor.x - finder.x) * scale, (neighbor.y - finder.y) * scale);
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
        let maps: Vec<Homography> = finders.iter().map(|(finder, right, down)| Homography::from_axes((finder.x, finder.y), *right, *down)).collect();
        let (places, expected) = Self::squares(&Self::FINDER);
        let centers = vec![(0.0, 0.0); maps.len()];
        let matches = self.agreeing(&maps, &centers, &places, &expected, 0)?;
        Ok(matches.into_iter().map(|matches| matches.unwrap_or(0)).collect())
    }

    /// How far three finders are from a right-angled corner; `None` if too far.
    fn triple_score(corner: &QRFinder, a: &QRFinder, b: &QRFinder) -> Option<f64> {
        let (ax, ay) = (a.x - corner.x, a.y - corner.y);
        let (bx, by) = (b.x - corner.x, b.y - corner.y);
        let lengths = (ax.hypot(ay), bx.hypot(by));
        let least = corner.module.min(a.module).min(b.module);
        let most = corner.module.max(a.module).max(b.module);
        // 14 modules at least, which look like 9.9 at 45 degrees.
        if lengths.0.min(lengths.1) < 9.0 * least || most > 4.5 * least {
            return None;
        }
        let cosine = (ax * bx + ay * by).abs() / (lengths.0 * lengths.1);
        let ratio = lengths.0.max(lengths.1) / lengths.0.min(lengths.1);
        if cosine > 0.8 || ratio > 3.5 {
            return None;
        }
        // Nearby finders are more likely to belong together on a sheet of codes.
        Some(cosine + (ratio - 1.0) + (most / least - 1.0) + (lengths.0 + lengths.1) / (160.0 * least))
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
                while distance < 8.0 * finder.module && self.dark_at((finder.x + sign * distance * ux, finder.y + sign * distance * uy)) == state {
                    distance += 0.25;
                }
            }
            total += distance;
        }
        let module = total / 7.0;
        if module > 0.5 * finder.module && module < 2.0 * finder.module { module } else { finder.module }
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
    fn genuine(&self, corner: &QRFinder, right: &QRFinder, bottom: &QRFinder) -> Result<bool, Error> {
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
        let sides = [(corner, across, down), (right, far, down * far / across), (bottom, across * low / down, low)];
        let seen: Vec<(QRFinder, Point, Point)> = sides
            .into_iter()
            .filter(|(finder, _, _)| finder.hits > 0)
            .map(|(finder, x, y)| (*finder, side(corner, right, x), side(corner, bottom, y)))
            .collect();
        let matches: usize = self.resemblances(&seen)?.into_iter().sum();
        Ok(matches >= seen.len() * Self::FINDER_MATCHES)
    }

    /// The symbols with these finder patterns, by how well their timing patterns match.
    fn fit(self: Arc<Self>, corner: QRFinder, right: QRFinder, bottom: QRFinder) -> impl Iterator<Item = Result<QRLocation, Error>> {
        let (sizes, problem) = match self.sizes(&corner, &right, &bottom) {
            Ok(sizes) => (sizes, None),
            Err(e) => (Vec::new(), Some(Err(e))),
        };
        let mut sizes = sizes.into_iter();
        let mut fits = Vec::new();
        let mut sorted = None;
        // One without a mistake comes first, whatever the others are, so these are only
        // looked at if it cannot be read: the search for the fourth corner takes long.
        let places = std::iter::from_fn(move || {
            for size in sizes.by_ref() {
                match self.fit_of(size, &corner, &right, &bottom) {
                    Ok(Some((1.0, location))) => return Some(Ok(location)),
                    Ok(fit) => fits.extend(fit),
                    Err(e) => {
                        sizes = Vec::new().into_iter();
                        fits.clear();
                        return Some(Err(e));
                    }
                }
            }
            let sorted = sorted.get_or_insert_with(|| {
                let mut fits = std::mem::take(&mut fits);
                // Stable: of equal scores, the size nearest the estimate comes first.
                fits.sort_by(|a, b| b.0.total_cmp(&a.0));
                fits.into_iter()
            });
            sorted.next().map(|(_, location)| Ok(location))
        });
        places.chain(problem)
    }

    /// The sizes in modules that a symbol with these finder patterns can
    /// have, the likeliest first; none if they do not belong to one.
    fn sizes(&self, corner: &QRFinder, right: &QRFinder, bottom: &QRFinder) -> Result<Vec<usize>, Error> {
        let mut estimate = 0.0;
        for other in [right, bottom] {
            let module = (self.span(corner, other) + self.span(other, corner)) / 2.0;
            estimate += corner.distance(other) / module / 2.0;
        }
        // Checked before the fourth corner is searched for, which takes far longer.
        if estimate + 7.0 > Self::MAX_ESTIMATE
            || !(self.alternates(corner, right, bottom, estimate + 7.0) && self.alternates(corner, bottom, right, estimate + 7.0))
            || !self.genuine(corner, right, bottom)?
        {
            return Ok(Vec::new());
        }
        let nearest = ((estimate + 7.0 - 17.0) / 4.0 + 0.5).floor() as i64;
        // The error of the estimate grows with the size.
        let offsets: &[i64] = if nearest >= 10 { &[0, -1, 1, -2, 2] } else { &[0, -1, 1] };
        let versions = offsets.iter().filter_map(|offset| usize::try_from(nearest + offset).ok());
        Ok(versions.filter_map(|version| QRCode::size_of(version).ok()).collect())
    }

    /// The symbol of this size with these finder patterns, and how well its
    /// timing patterns match, from 0 to 1; `None` if they do not.
    fn fit_of(&self, size: usize, corner: &QRFinder, right: &QRFinder, bottom: &QRFinder) -> Result<Option<(f64, QRLocation)>, Error> {
        let transform = match self.transform(size, corner, right, bottom) {
            Ok(transform) => transform,
            Err(e) if e.is_of_device() => return Err(e),
            Err(_) => return Ok(None),
        };
        let score = self.timing_score(size, &transform)?;
        let location = QRLocation { size, transform, inverted: self.inverted };
        Ok((score >= 0.7).then_some((score, location)))
    }

    /// The map from modules to pixels, using the alignment pattern in the
    /// fourth corner if there is one.
    fn transform(&self, size: usize, corner: &QRFinder, right: &QRFinder, bottom: &QRFinder) -> Result<Homography, Error> {
        let far = size as f64 - 3.5;
        let mut source = [(3.5, 3.5), (far, 3.5), (3.5, far), (far, far)];
        let mut target = [(corner.x, corner.y), (right.x, right.y), (bottom.x, bottom.y), (right.x + bottom.x - corner.x, right.y + bottom.y - corner.y)];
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
        let around = (-radius..=radius).flat_map(|row| (-radius..=radius).map(move |column| (row, column)));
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
        let (places, expected) = Self::squares(pattern.rings);
        let maps = std::slice::from_ref(transform);
        let mut found = None;
        let mut enough = pattern.least;
        // Half module steps, the nearest first, so that of the places that match equally
        // well the nearest counts. It mostly is where it should be, so rings of places are
        // compared one after another, each twice as wide as the one before.
        let most = 2 * pattern.reach;
        let mut inner = -1;
        let mut outer = 4;
        while inner < 2 * most * most && enough <= places.len() {
            let steps = -most.min(outer)..=most.min(outer);
            let ring = inner + 1..=outer * outer;
            let mut offsets: Vec<(i32, i32)> =
                steps.clone().flat_map(|i| steps.clone().map(move |j| (i, j))).filter(|(i, j)| ring.contains(&(i * i + j * j))).collect();
            offsets.sort_by_key(|(i, j)| i * i + j * j);
            let centers: Vec<Point> =
                offsets.into_iter().map(|(i, j)| (pattern.expected.0 + f64::from(j) / 2.0, pattern.expected.1 + f64::from(i) / 2.0)).collect();
            let matches = self.agreeing(maps, &centers, &places, &expected, enough)?;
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
            (inner, outer) = (outer * outer, outer * 2);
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
    fn agreeing(&self, maps: &[Homography], centers: &[Point], places: &[Point], expected: &[bool], least: usize) -> Result<Vec<Option<usize>>, Error> {
        if centers.is_empty() || places.is_empty() {
            return Ok(vec![Some(0); centers.len()]);
        }
        let processor = Processor::shared()?;
        let out = processor.buffer(centers.len())?;
        let expected: Vec<u8> = expected.iter().map(|&dark| u8::from(dark)).collect();
        let expected = processor.upload(&expected)?;
        let least = Processor::count(least)?;
        let kernel = in_reals!(processor, self.agreeing_kernel(processor, maps, centers, places, &expected, least, &out))?;
        processor.run(kernel, Processor::count(centers.len())?)?;
        Ok(Self::finite(out.read()?))
    }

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

    fn upload_maps<T: Float>(processor: &Processor, maps: &[Homography]) -> Result<Buffer<T>, Error> {
        processor.upload_reals(maps.iter().flat_map(|map| map.matrix))
    }

    fn upload_points<T: Float>(processor: &Processor, points: &[Point]) -> Result<Buffer<T>, Error> {
        processor.upload_reals(points.iter().flat_map(|&(x, y)| [x, y]))
    }

    /// What kernels counted, with `None` where a place was at infinity.
    fn finite(counts: Vec<u32>) -> Vec<Option<usize>> {
        let counts = counts.into_iter();
        counts.map(|count| (count != QRLocatorKernels::INFINITE).then_some(count as usize)).collect()
    }

    /// Whether each place is dark through a map, which is `None` at infinity.
    fn darks<T: Float>(&self, processor: &Processor, map: &Homography, places: &[Point]) -> Result<Vec<Option<bool>>, Error> {
        let out = processor.buffer::<u8>(places.len())?;
        let kernel = QRLocatorKernels::darks::<T>(
            self.luma.buffer()?,
            self.limits.buffer()?,
            Processor::count(self.luma.width())?,
            Processor::count(self.luma.height())?,
            Processor::count(self.tile)?,
            u32::from(self.inverted),
            &Self::upload_maps(processor, std::slice::from_ref(map))?,
            &Self::upload_points(processor, places)?,
            &out,
        );
        processor.run(kernel, Processor::count(places.len())?)?;
        let darks = out.read()?.into_iter();
        Ok(darks.map(|dark| (dark < 2).then_some(dark == 1)).collect())
    }

    /// Through each map, the brightness of the modules with their signs, added
    /// up; `None` if one of them is at infinity.
    fn contrasts<T: Float>(&self, processor: &Processor, maps: &[Homography], modules: &[(Point, f64)]) -> Result<Vec<Option<f64>>, Error> {
        if maps.is_empty() || modules.is_empty() {
            return Ok(vec![Some(0.0); maps.len()]);
        }
        let out = processor.buffer::<T>(maps.len())?;
        let kernel = QRLocatorKernels::contrasts::<T>(
            self.luma.buffer()?,
            Processor::count(self.luma.width())?,
            Processor::count(self.luma.height())?,
            &Self::upload_maps(processor, maps)?,
            &processor.upload_reals(modules.iter().flat_map(|&((x, y), _)| [x, y]))?,
            &processor.upload_reals(modules.iter().map(|&(_, sign)| sign))?,
            &out,
        );
        processor.run(kernel, Processor::count(maps.len())?)?;
        let totals = Processor::read_reals(&out)?.into_iter();
        Ok(totals.map(|total| (!total.is_nan()).then_some(total)).collect())
    }

    /// `location` with the corners of the symbol moved to where the modules
    /// with known values differ the most in brightness.
    fn refine(&self, location: &QRLocation) -> Result<QRLocation, Error> {
        let QRLocation { size, transform, .. } = *location;
        let Ok(function) = QRCode::version_of(size).and_then(QRCode::function_modules) else {
            return Ok(*location);
        };
        let sign = |dark: bool| if dark == self.inverted { 1.0 } else { -1.0 };
        let known = function.cells().iter().enumerate();
        let mut modules: Vec<(Point, f64)> = known
            .filter_map(|(i, &value)| {
                let (row, column) = (i / size, i % size);
                Some(((column as f64 + 0.5, row as f64 + 0.5), sign(value?)))
            })
            .collect();
        // The nearest modules of the quiet zone are light. Without them, the
        // corners would be drawn towards the middle.
        for i in 0..size {
            let along = i as f64 + 0.5;
            for beside in [-0.5, size as f64 + 0.5] {
                modules.push(((along, beside), sign(false)));
                modules.push(((beside, along), sign(false)));
            }
        }
        let places: Vec<Point> = modules.iter().map(|&(place, _)| place).collect();
        let processor = Processor::shared()?;
        // Only modules that are as they should be count; the others may be covered.
        let seen = |map: &Homography| -> Result<Vec<(Point, f64)>, Error> {
            let darks = in_reals!(processor, self.darks(processor, map, &places))?;
            let modules = modules.iter().zip(darks);
            Ok(modules.filter(|((_, sign), dark)| *dark == Some((*sign > 0.0) == self.inverted)).map(|(module, _)| *module).collect())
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
        // How the fourth corner follows each of the others without a change of perspective.
        let moves: Vec<(usize, f64, Point)> = [(0, -1.0), (1, 1.0), (2, 1.0), (3, 0.0)]
            .into_iter()
            .flat_map(|(corner, follows)| [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)].map(|direction| (corner, follows, direction)))
            .collect();
        let mut best = transform;
        let mut step = (target[1].0 - target[0].0).hypot(target[1].1 - target[0].1) / far / 2.0;
        for _ in 0..Self::REFINE_ROUNDS {
            let modules = seen(&best)?;
            let maps = std::slice::from_ref(&best);
            let most = in_reals!(processor, self.contrasts(processor, maps, &modules))?;
            let Some(mut most) = most[0] else {
                return Ok(*location);
            };
            // Each move starts from the best place so far. Mostly none is better, so all that
            // are left are tried at once, and those after a better one again from there.
            let mut left = &moves[..];
            while !left.is_empty() {
                let tried: Vec<_> = left
                    .iter()
                    .enumerate()
                    .filter_map(|(number, &(corner, follows, (dx, dy)))| {
                        let mut moved = target;
                        moved[corner].0 += dx * step;
                        moved[corner].1 += dy * step;
                        moved[3].0 += dx * step * follows;
                        moved[3].1 += dy * step * follows;
                        let map = Homography::from_points(&source, &moved).ok()?;
                        Some((number, map, moved))
                    })
                    .collect();
                let maps: Vec<Homography> = tried.iter().map(|&(_, map, _)| map).collect();
                let values = in_reals!(processor, self.contrasts(processor, &maps, &modules))?;
                let better = tried.into_iter().zip(values).find_map(|(tried, value)| Some((tried, value.filter(|&v| v > most)?)));
                let Some(((number, map, moved), value)) = better else {
                    break;
                };
                (best, most, target) = (map, value, moved);
                left = &left[number + 1..];
            }
            step *= 0.7;
        }
        Ok(QRLocation { transform: best, ..*location })
    }

    /// How far the middle of the dark square at (x, y) is along (dx, dy), in
    /// modules; 0 if what is there is not about `width` modules wide.
    fn offset(&self, transform: &Homography, (x, y): Point, (dx, dy): Point, width: f64) -> Result<f64, Error> {
        let mut ends = [0.0; 2];
        for (end, sign) in ends.iter_mut().zip([1.0, -1.0]) {
            while *end < width / 2.0 + 1.0 && self.dark_at(transform.apply(x + sign * *end * dx, y + sign * *end * dy)?) {
                *end += 0.0625;
            }
        }
        let seen = ends[0] + ends[1];
        Ok(if (width - 0.5..=width + 0.75).contains(&seen) { (ends[0] - ends[1]) / 2.0 } else { 0.0 })
    }

    /// The map that takes `source` to `target`, with the last target moved to
    /// where the modules of the fourth quarter are most uniform.
    fn settle(&self, source: &[Point; 4], target: &[Point; 4], size: usize) -> Result<Homography, Error> {
        let module = (target[1].0 - target[0].0).hypot(target[1].1 - target[0].1) / (size - 7) as f64;
        let mut best = Homography::from_points(source, target)?;
        let score = self.uniformities(std::slice::from_ref(&best), size, 0)?[0];
        let mut score = score.ok_or(Error::Infinity)?;
        let mut target = *target;
        let mut step = module / 2.0;
        for reach in [(size / 5).clamp(4, 8) as i32, 1, 1, 1] {
            let center = target[3];
            let mut candidates = Vec::new();
            for i in -reach..=reach {
                for j in -reach..=reach {
                    let corner = (center.0 + f64::from(j) * step, center.1 + f64::from(i) * step);
                    let moved = [target[0], target[1], target[2], corner];
                    if let Ok(map) = Homography::from_points(source, &moved) {
                        candidates.push((i.abs().max(j.abs()), corner, map));
                    }
                }
            }
            // The best place is mostly near the middle. The better the best one so far, the
            // sooner it is known of the others that they are worse.
            let mut most: Option<(usize, usize)> = None;
            for rings in [0..=1, 2..=3, 4..=reach] {
                let numbers: Vec<usize> = (0..candidates.len()).filter(|&number| rings.contains(&candidates[number].0)).collect();
                let maps: Vec<Homography> = numbers.iter().map(|&n| candidates[n].2).collect();
                let least = most.map_or(score + 1, |(value, _)| value);
                let values = self.uniformities(&maps, size, least)?;
                for (number, value) in numbers.into_iter().zip(values) {
                    // Of equal ones, the first counts.
                    let is_better = |value: usize| match most {
                        Some((best, of)) => value > best || (value == best && number < of),
                        None => value > score,
                    };
                    if let Some(value) = value.filter(|&value| is_better(value)) {
                        most = Some((value, number));
                    }
                }
            }
            if let Some((value, number)) = most {
                (score, target[3], best) = (value, candidates[number].1, candidates[number].2);
            }
            step /= 2.0;
        }
        Ok(best)
    }

    /// Through each map, how many points of the modules in the fourth quarter
    /// are as dark as the center of their module; `None` if one is at infinity.
    ///
    /// Numbers below `least` are not exact.
    fn uniformities(&self, maps: &[Homography], size: usize, least: usize) -> Result<Vec<Option<usize>>, Error> {
        if maps.is_empty() {
            return Ok(Vec::new());
        }
        let processor = Processor::shared()?;
        let out = processor.buffer(maps.len())?;
        let least = Processor::count(least)?;
        let kernel = in_reals!(processor, self.uniformity_kernel(processor, maps, size, least, &out))?;
        processor.run(kernel, Processor::count(maps.len())?)?;
        Ok(Self::finite(out.read()?))
    }

    fn uniformity_kernel<T: Float>(&self, processor: &Processor, maps: &[Homography], size: usize, least: u32, out: &Buffer<u32>) -> Result<Invocation, Error> {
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
            least,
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
        QRCode::version_of(location.size)?;
        let processor = Processor::shared()?;
        if Self::side(location)? < Self::MIXED_SIDE {
            return in_reals!(processor, Self::separate(processor, raster, location));
        }
        in_reals!(processor, Self::means(processor, raster, location))
    }

    /// The mean color of nine points of each module.
    fn means<T: Float>(processor: &Processor, raster: &Raster, location: &QRLocation) -> Result<Grid<RGB>, Error> {
        let places = [0.3, 0.5, 0.7];
        let points = places.map(|y| places.map(|x| (x, y)));
        let points = points.as_flattened();
        let (size, map) = (location.size, &location.transform);
        let pixels = Self::pixels::<T>(processor, raster, map, size, 0, points, true)?;
        if pixels.contains(&QRLocatorKernels::OUTSIDE) {
            return Err(Error::Infinity);
        }
        Ok(Grid::from_fn(size, |row, column| {
            let first = (row * size + column) * points.len();
            let mut total = [0; 3];
            let mut last = (QRLocatorKernels::OUTSIDE, [0; 3]);
            for &pixel in &pixels[first..first + points.len()] {
                // Points close to each other are often in the same pixel.
                if pixel != last.0 {
                    last = (pixel, Self::pixel(raster, pixel));
                }
                for (sum, value) in total.iter_mut().zip(last.1) {
                    *sum += u32::from(value);
                }
            }
            // The mean of nine values up to 255.
            total.map(|sum| ((sum + 4) / 9) as u8)
        }))
    }

    /// The number of the pixel under each of `points` of each module, for
    /// `across` modules on each side that begin `margin` before the symbol.
    fn pixels<T: Float>(
        processor: &Processor,
        raster: &Raster,
        map: &Homography,
        across: usize,
        margin: u32,
        points: &[Point],
        clamped: bool,
    ) -> Result<Vec<u32>, Error> {
        // The kernel counts pixels with 32 bits.
        Processor::count(raster.width() * raster.height())?;
        let count = across * across * points.len();
        let out = processor.buffer::<u32>(count)?;
        let kernel = QRLocatorKernels::pixels::<T>(
            clamped,
            Processor::count(raster.width())?,
            Processor::count(raster.height())?,
            &Self::upload_maps(processor, std::slice::from_ref(map))?,
            Processor::count(across)?,
            margin,
            &Self::upload_points(processor, points)?,
            &out,
        );
        processor.run(kernel, Processor::count(count)?)?;
        Ok(out.read()?)
    }

    /// The color of a pixel by its number.
    fn pixel(raster: &Raster, number: u32) -> RGB {
        let number = number as usize;
        raster.pixel(number % raster.width(), number / raster.width())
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
    fn separate<T: Float>(processor: &Processor, raster: &Raster, location: &QRLocation) -> Result<Grid<RGB>, Error> {
        const SIDE: usize = QRLocator::MIXED_POINTS;
        const POINTS: usize = SIDE * SIDE;
        let place = |i: usize| (i as f64 + 0.5) / SIDE as f64;
        let points: [Point; POINTS] = std::array::from_fn(|i| (place(i % SIDE), place(i / SIDE)));
        // One module more on each side, as the pixels at the border show both.
        let across = location.size + 2;
        let modules = across * across;
        let map = &location.transform;
        let mut under = Self::pixels::<T>(processor, raster, map, across, 1, &points, false)?;

        // The points by pixel, those of each pixel in their order.
        let places = (0..).zip(&under);
        let mut points: Vec<(u32, u32)> = places.filter(|(_, pixel)| **pixel != QRLocatorKernels::OUTSIDE).map(|(place, &pixel)| (pixel, place)).collect();
        points.sort_unstable();
        if points.is_empty() {
            return Ok(Grid::new(location.size, [0; 3]));
        }
        // The pixels that are met get numbers; `over` has the modules of the points in each.
        let mut seen: Vec<u8> = Vec::new();
        let mut starts: Vec<u32> = Vec::new();
        let mut over: Vec<u32> = Vec::with_capacity(points.len());
        for points in points.chunk_by(|a, b| a.0 == b.0) {
            let number = Processor::count(starts.len())?;
            seen.extend(Self::pixel(raster, points[0].0));
            starts.push(Processor::count(over.len())?);
            for &(_, place) in points {
                over.push(place / POINTS as u32);
                under[place as usize] = number;
            }
        }
        let count = Processor::count(starts.len())?;
        starts.push(Processor::count(over.len())?);

        let colors = processor.upload_reals::<T>(vec![0.0; modules * 3])?;
        // What the pixels show beyond the colors found so far.
        let rest = processor.upload_reals::<T>(seen.iter().copied().map(f64::from))?;
        let (under, seen) = (processor.upload(&under)?, processor.upload(&seen)?);
        let over = processor.upload(&over)?;
        let starts = processor.upload(&starts)?;
        for _ in 0..Self::MIXED_ROUNDS {
            processor.run(QRLocatorKernels::spread(&rest, &under, POINTS as u32, &colors), [3, Processor::count(modules)?])?;
            processor.run(QRLocatorKernels::remain(&seen, &colors, &over, &starts, &rest), [3, count])?;
        }
        let colors = Processor::read_reals(&colors)?;
        Ok(Grid::from_fn(location.size, |row, column| {
            let at = ((row + 1) * across + column + 1) * 3;
            // The values are kept between 0 and 255.
            [0, 1, 2].map(|channel| (colors[at + channel] + 0.5).floor() as u8)
        }))
    }
}
