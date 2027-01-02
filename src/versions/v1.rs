use std::fmt::Write;

use mibri::Buffer;
use mibri::kernel::Int3;

use crate::error::Error;
use crate::helpers::{Grid, Light, LinearRGB, Processor, QRCode, QRErrorCorrection, QRLocation, QRLocator, QRPatch, QRSegment, QRView, RGB, Raster};
use crate::kernels::RCQR1Kernels;
use crate::versions::{RCQRBase, RCQRReading};

/// A color in units of 1/8.
pub type Scaled = [i32; 3];

const LAYERS: usize = 3;
/// The number of sets of layers.
const SETS: usize = 1 << LAYERS;
/// Composites are exact in eighths, as three layers halve a color three times.
const SCALE: i32 = 8;

/// The colors of a symbol: the front (dark modules of the QR code), the
/// background, and the three layers from the bottom up (red, green, blue).
///
/// A layer is given by the color it is painted with at half opacity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RCQR1Palette {
    front: RGB,
    background: RGB,
    layers: [RGB; LAYERS],
}

impl RCQR1Palette {
    pub const DARK: RCQR1Palette = RCQR1Palette { front: [255, 255, 255], background: [24, 24, 24], layers: [[210, 51, 55], [75, 143, 92], [76, 113, 174]] };
    pub const LIGHT: RCQR1Palette =
        RCQR1Palette { front: [24, 24, 24], background: [255, 255, 255], layers: [[255, 106, 103], [130, 216, 149], [128, 177, 255]] };
    pub const VIVID: RCQR1Palette =
        RCQR1Palette { front: [255, 255, 255], background: [24, 24, 24], layers: [[255, 79, 84], [114, 212, 138], [114, 167, 255]] };
    /// The contrast ratio up to which ordinary readers can be expected to
    /// work (spec/v1.md section 4).
    pub const MAX_RATIO: f64 = 1.0 / 3.0;
    /// The contrast ratio that no composite may exceed (spec/v1.md section 4).
    pub const RATIO_LIMIT: f64 = 2.0 / 3.0;
    /// The least distance between two colors of a symbol (spec/v1.md section 4).
    pub const MIN_DISTANCE: i32 = 12;

    /// Fails if the colors cannot be told apart.
    pub fn new(front: RGB, background: RGB, layers: [RGB; LAYERS]) -> Result<RCQR1Palette, Error> {
        let palette = RCQR1Palette { front, background, layers };
        // NaN and infinity, from a front as bright as the background, fail too.
        let ordered = palette.ratios()[1..].iter().all(|&ratio| ratio > 0.0 && ratio <= Self::RATIO_LIMIT);
        let mut colors = palette.composites().to_vec();
        colors.push(front.map(|value| i32::from(value) * SCALE));
        let least = i64::from(Self::MIN_DISTANCE * SCALE).pow(2);
        let distinct = colors.iter().enumerate().all(|(i, &a)| colors[..i].iter().all(|&b| RCQR1References::distance(a, b) >= least));
        if !ordered || !distinct {
            return Err(Error::Palette);
        }
        Ok(palette)
    }

    pub fn front(&self) -> RGB {
        self.front
    }

    pub fn background(&self) -> RGB {
        self.background
    }

    pub fn layers(&self) -> [RGB; LAYERS] {
        self.layers
    }

    /// The composite of every set of layers on the background, by bit set
    /// (1 red, 2 green, 4 blue).
    pub fn composites(&self) -> [Scaled; SETS] {
        std::array::from_fn(|set| {
            let mut color = self.background.map(|value| i32::from(value) * SCALE);
            for (i, layer) in self.layers.iter().enumerate() {
                if set >> i & 1 == 1 {
                    for (c, &v) in color.iter_mut().zip(layer) {
                        *c = (*c + i32::from(v) * SCALE) / 2;
                    }
                }
            }
            color
        })
    }

    /// Every composite rounded to 8 bits, by bit set.
    pub fn colors(&self) -> [RGB; SETS] {
        // A composite is at most 255 * SCALE.
        self.composites().map(|color| color.map(|value| ((value + SCALE / 2) / SCALE) as u8))
    }

    /// For each composite, how far its luma is on the way from the background to the front.
    pub fn ratios(&self) -> [f64; SETS] {
        let luma = |c: Scaled| 299 * c[0] + 587 * c[1] + 114 * c[2];
        let background = luma(self.background.map(i32::from)) * SCALE;
        let span = luma(self.front.map(i32::from)) * SCALE - background;
        self.composites().map(|color| f64::from(luma(color) - background) / f64::from(span))
    }

    /// Whether the contrast suffices for ordinary QR code readers (spec/v1.md section 4).
    pub fn compatible(&self) -> bool {
        self.ratios().iter().all(|&ratio| ratio <= Self::MAX_RATIO)
    }
}

impl Default for RCQR1Palette {
    fn default() -> RCQR1Palette {
        RCQR1Palette::DARK
    }
}

/// How to make a symbol. The default is the palette [`RCQR1Palette::DARK`],
/// error correction level M, the smallest version and the best mask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RCQR1Options {
    pub palette: RCQR1Palette,
    pub error_correction: QRErrorCorrection,
    /// The QR code version, 1 to 40.
    pub version: Option<usize>,
    /// The QR code mask, 0 to 7.
    pub mask: Option<u8>,
}

impl Default for RCQR1Options {
    fn default() -> RCQR1Options {
        RCQR1Options { palette: RCQR1Palette::DARK, error_correction: QRErrorCorrection::M, version: None, mask: None }
    }
}

/// The colors a reader expects, measured in the symbol itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RCQR1References {
    /// The composites by bit set, then the front, in units of 1/8.
    colors: [Scaled; SETS + 1],
    /// The squared distance at which a color counts as entirely different:
    /// at least that between the two closest references (see [`Self::with_noise`]).
    limit: i64,
}

impl RCQR1References {
    /// Two references closer than this (in 8-bit units) cannot be told apart.
    pub const MIN_DISTANCE: i32 = 6;
    /// The noise is the squared distance that this share (in percent) of the
    /// modules keeps to its nearest reference; the limit is at least
    /// [`Self::NOISE_FACTOR`] times that.
    pub const NOISE_PERCENTILE: usize = 50;
    pub const NOISE_FACTOR: i64 = 16;

    /// The references that follow from the front, the background and the
    /// three colors of a single layer on the background (spec/v1.md section 5).
    pub fn from_primaries(front: RGB, background: RGB, primaries: [RGB; LAYERS]) -> RCQR1References {
        let mut colors = [front.map(|value| i32::from(value) * SCALE); SETS + 1];
        for (set, color) in colors.iter_mut().take(SETS).enumerate() {
            *color = background.map(|value| i32::from(value) * SCALE);
            for (i, primary) in primaries.iter().enumerate() {
                if set >> i & 1 == 1 {
                    for ((c, &p), &b) in color.iter_mut().zip(primary).zip(&background) {
                        // Half opacity: c' = (c + layer) / 2, where layer = 2 * primary - background.
                        // The differences from the background are multiples of 8, 4 and 2: exact.
                        *c = i32::from(p) * SCALE + (*c - i32::from(b) * SCALE) / 2;
                    }
                }
            }
        }
        let mut limit = i64::MAX;
        for (i, &a) in colors.iter().enumerate() {
            for &b in &colors[..i] {
                limit = limit.min(Self::distance(a, b));
            }
        }
        RCQR1References { colors, limit }
    }

    /// The squared distance of two colors.
    pub fn distance(a: Scaled, b: Scaled) -> i64 {
        (0..3).map(|i| i64::from(a[i] - b[i]).pow(2)).sum()
    }

    pub fn front(&self) -> Scaled {
        self.colors[SETS]
    }

    /// The composite of every set of layers, by bit set.
    pub fn composites(&self) -> &[Scaled] {
        &self.colors[..SETS]
    }

    pub fn limit(&self) -> i64 {
        self.limit
    }

    /// Whether the references are far enough apart to be told apart.
    pub fn distinct(&self) -> bool {
        self.limit >= i64::from(Self::MIN_DISTANCE * SCALE).pow(2)
    }

    /// The same references with a limit that suits the noise in `colors`.
    ///
    /// In a noisy image the front is still easy to tell from the rest while
    /// the layers are not. A higher limit lets the clear differences outweigh
    /// the faint ones; without noise, every module counts the same.
    pub fn with_noise(mut self, colors: &Grid<RGB>) -> Result<RCQR1References, Error> {
        let processor = Processor::shared()?;
        let out = processor.buffer::<i32>(colors.cells().len())?;
        let kernel = RCQR1Kernels::noise(&processor.upload(colors.cells().as_flattened())?, &RCQR1::upload(processor, &self.colors)?, &out);
        processor.run(kernel, Processor::count(colors.cells().len())?)?;
        let mut distances = out.read()?;
        let place = distances.len() * Self::NOISE_PERCENTILE / 100;
        if place < distances.len() {
            let (_, &mut noise, _) = distances.select_nth_unstable(place);
            self.limit = self.limit.max(Self::NOISE_FACTOR * i64::from(noise));
        }
        Ok(self)
    }
}

/// The colors of a symbol in an image in which noise and blur hide them, in proportion to light,
/// and in which directions how much noise there is.
#[derive(Clone, Debug)]
struct RCQR1Shades {
    /// The composites by bit set, then the front.
    colors: [LinearRGB; SETS + 1],
    /// Takes differences of colors to those with the same noise in each direction.
    whitening: [LinearRGB; 3],
}

impl RCQR1Shades {
    /// The unit of [`Self::whitened`], of which the noise has so many.
    const UNIT: f64 = 256.0;
    /// The largest number there. The squares of differences still fit.
    const MOST: f64 = 8191.0;
    /// The squared distance, in units of the noise, at which a color counts as entirely different.
    const LIMIT: f64 = 25.0;
    /// The least noise, so that none at all is no exception.
    const LEAST_NOISE: f64 = 1e-5;
    /// Modules with the same color from which on that color is measured.
    const MIN_MODULES: f64 = 8.0;
    /// Farther from its color than this, in any channel, a module is damaged.
    const DAMAGED: f64 = 1.0;

    fn new(references: &RCQR1References) -> RCQR1Shades {
        let light = |value: i32| Light::of_srgb(f64::from(value) / f64::from(SCALE)) / QRPatch::BRIGHT;
        RCQR1Shades { colors: references.colors.map(|color| color.map(light)), whitening: [[0.0; 3]; 3] }
    }

    /// Measures both in the colors of the modules, by which color each of them most likely has, and how certain that is.
    fn measure(&mut self, colors: &Grid<LinearRGB>, looks: &[(usize, f64)]) {
        let mut sums = [[0.0; 4]; SETS + 1];
        for (color, &(look, certainty)) in colors.cells().iter().zip(looks) {
            for (sum, value) in sums[look].iter_mut().zip(color.iter().chain([&1.0])) {
                *sum += certainty * value;
            }
        }
        for (color, [red, green, blue, count]) in self.colors.iter_mut().zip(sums) {
            if count > Self::MIN_MODULES {
                *color = [red / count, green / count, blue / count];
            }
        }
        let mut noise = [[0.0; 3]; 3];
        let mut total = 0.0;
        for (color, &(look, certainty)) in colors.cells().iter().zip(looks) {
            let difference: LinearRGB = std::array::from_fn(|i| color[i] - self.colors[look][i]);
            if difference.iter().any(|value| value.abs() > Self::DAMAGED) {
                continue;
            }
            // Uncertain ones are those with much noise, so they count a little, too.
            let weight = certainty.max(0.05);
            for (row, a) in noise.iter_mut().zip(difference) {
                for (sum, b) in row.iter_mut().zip(difference) {
                    *sum += weight * a * b;
                }
            }
            total += weight;
        }
        for (i, row) in noise.iter_mut().enumerate() {
            row.iter_mut().for_each(|sum| *sum /= f64::max(total, 1.0));
            row[i] += Self::LEAST_NOISE;
        }
        // The inverse of the Cholesky factor of the noise.
        let mut factor = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..=i {
                let rest = noise[i][j] - (0..j).map(|k| factor[i][k] * factor[j][k]).sum::<f64>();
                factor[i][j] = if i == j { rest.max(Self::LEAST_NOISE * 1e-3).sqrt() } else { rest / factor[j][j] };
            }
        }
        for column in 0..3 {
            for i in 0..3 {
                let unit = if i == column { 1.0 } else { 0.0 };
                let rest: f64 = unit - (0..i).map(|k| factor[i][k] * self.whitening[k][column]).sum::<f64>();
                self.whitening[i][column] = rest / factor[i][i];
            }
        }
    }

    /// A color in units in which the noise is the same in each direction.
    fn whitened(&self, color: LinearRGB) -> Scaled {
        self.whitening.map(|row| {
            let value: f64 = row.iter().zip(color).map(|(a, b)| a * b).sum();
            (value * Self::UNIT + 0.5).floor().clamp(-Self::MOST, Self::MOST) as i32
        })
    }
}

/// A symbol that has been read.
#[derive(Clone, Debug)]
pub struct RCQR1Reading {
    code: QRCode,
    references: Option<RCQR1References>,
    restored: usize,
    location: Option<QRLocation>,
}

impl RCQR1Reading {
    /// The center and vertical extent used to group readings into rows.
    fn position(&self) -> (f64, f64, f64) {
        let corners = self.location.and_then(|l| l.corners()).unwrap_or_default();
        let (x, y) = corners.iter().fold((0.0, 0.0), |(x, y), (a, b)| (x + a, y + b));
        let top = corners.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let bottom = corners.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        (x / 4.0, y / 4.0, bottom - top)
    }

    /// The QR code in the symbol, with its errors corrected.
    pub fn code(&self) -> &QRCode {
        &self.code
    }

    /// The colors measured in the symbol, if its layers were read.
    pub fn references(&self) -> Option<&RCQR1References> {
        self.references.as_ref()
    }

    /// Whether the colored layers were read; `false` for an ordinary QR code.
    pub fn layered(&self) -> bool {
        self.references.is_some()
    }

    /// The number of modules whose own color said something else than the
    /// corrected symbol has there.
    pub fn restored(&self) -> usize {
        self.restored
    }

    /// Where the symbol is in the image; `None` if it was read from the
    /// colors of its modules.
    pub fn location(&self) -> Option<&QRLocation> {
        self.location.as_ref()
    }

    /// The text in the symbol.
    pub fn text(&self) -> Result<String, Error> {
        self.code.text()
    }
}

impl RCQRReading for RCQR1Reading {
    fn code(&self) -> &QRCode {
        RCQR1Reading::code(self)
    }

    fn layered(&self) -> bool {
        RCQR1Reading::layered(self)
    }

    fn location(&self) -> Option<&QRLocation> {
        RCQR1Reading::location(self)
    }

    fn text(&self) -> Result<String, Error> {
        RCQR1Reading::text(self)
    }

    fn moved(self, x: f64, y: f64) -> RCQR1Reading {
        RCQR1Reading { location: self.location.map(|location| location.moved(x, y)), ..self }
    }
}

/// An RCQR as defined by spec/v1.md: a QR code in front of three
/// half-transparent layers, each showing the same code flipped.
///
/// The layers are flipped left to right (red), turned by 180 degrees (green)
/// and flipped top to bottom (blue).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct RCQR1 {
    code: QRCode,
    palette: RCQR1Palette,
}

impl RCQR1 {
    pub const VERSION: u32 = 1;
    /// The least number of dark and of light calibration modules (spec/v1.md section 3).
    pub const MIN_CALIBRATION: usize = 4;
    pub const DEFAULT_QUIET_ZONE: usize = 4;
    pub const DEFAULT_MODULE_SIZE: usize = 8;

    /// Fails if the symbol does not show the colors of its layers.
    pub fn new(code: QRCode, palette: RCQR1Palette) -> Result<RCQR1, Error> {
        if !Self::calibratable(code.modules()) {
            return Err(Error::Calibration);
        }
        Ok(RCQR1 { code, palette })
    }

    pub fn from_text(text: &str) -> Result<RCQR1, Error> {
        Self::from_text_with(text, &RCQR1Options::default())
    }

    pub fn from_text_with(text: &str, options: &RCQR1Options) -> Result<RCQR1, Error> {
        Self::from_segments(&QRSegment::for_text(text), options)
    }

    pub fn from_bytes(data: &[u8], options: &RCQR1Options) -> Result<RCQR1, Error> {
        Self::from_segments(&[QRSegment::byte(data)], options)
    }

    /// The symbol for `segments`, in the smallest QR code version and with
    /// the best mask, among those that show the layer colors.
    pub fn from_segments(segments: &[QRSegment], options: &RCQR1Options) -> Result<RCQR1, Error> {
        QRCode::candidates(segments, options.error_correction, options.version, options.mask)?
            .find_map(|code| match code {
                Ok(code) => Self::new(code, options.palette).ok().map(Ok),
                Err(e) => Some(Err(e)),
            })
            .unwrap_or(Err(Error::Calibration))
    }

    // Structure

    /// The modules that the red, green and blue layers show behind `(row, column)`.
    pub fn partners(size: usize, row: usize, column: usize) -> [(usize, usize); LAYERS] {
        let (up, left) = (size - 1 - row, size - 1 - column);
        [(row, left), (up, left), (up, column)]
    }

    /// The light modules of the top left finder pattern and its separator.
    ///
    /// There, and at the same places of the other two finder patterns counted
    /// from their corners, only one layer can be visible.
    pub fn calibration_modules() -> impl Iterator<Item = (usize, usize)> {
        (0..8usize)
            .flat_map(|row| (0..8usize).map(move |column| (row, column)))
            .filter(|(row, column)| matches!(row.abs_diff(3).max(column.abs_diff(3)), 2 | 4))
    }

    /// Whether enough modules behind the finder patterns are dark, and enough
    /// light, to measure the colors.
    ///
    /// # Panics
    ///
    /// If the grid is smaller than a finder pattern with its separator.
    pub fn calibratable(modules: &Grid<bool>) -> bool {
        let last = modules.size() - 1;
        let dark = Self::calibration_modules().filter(|(row, column)| modules[(last - row, last - column)]).count();
        let light = Self::calibration_modules().count() - dark;
        dark >= Self::MIN_CALIBRATION && light >= Self::MIN_CALIBRATION
    }

    pub fn code(&self) -> &QRCode {
        &self.code
    }

    pub fn palette(&self) -> &RCQR1Palette {
        &self.palette
    }

    pub fn size(&self) -> usize {
        self.code.size()
    }

    /// The bit set of the layers visible at a module (1 red, 2 green, 4
    /// blue); `None` for the front.
    pub fn layers(&self, row: usize, column: usize) -> Option<usize> {
        let modules = self.code.modules();
        if modules[(row, column)] {
            return None;
        }
        Some(Self::partners(self.size(), row, column).into_iter().enumerate().map(|(i, partner)| usize::from(modules[partner]) << i).sum())
    }

    /// The color of each module.
    pub fn colors(&self) -> Result<Grid<RGB>, Error> {
        let size = self.size();
        let modules = self.code.modules().cells();
        let modules: Vec<u8> = modules.iter().map(|&dark| u8::from(dark)).collect();
        let mut table = self.palette.colors().as_flattened().to_vec();
        table.extend(self.palette.front);
        let processor = Processor::shared()?;
        let out = processor.buffer::<u8>(size * size * 3)?;
        let side = Processor::count(size)?;
        let kernel = RCQR1Kernels::colors(&processor.upload(&modules)?, side, &processor.upload(&table)?, &out);
        processor.run(kernel, [side, side])?;
        let colors = out.read()?;
        Ok(Grid::from_fn(size, |row, column| {
            let at = (row * size + column) * 3;
            [colors[at], colors[at + 1], colors[at + 2]]
        }))
    }

    // Drawing

    /// The symbol as an SVG image in which one unit is one module.
    pub fn to_svg(&self, quiet_zone: usize) -> String {
        let size = self.size();
        let modules = self.code.modules();
        let side = quiet_zone.saturating_mul(2).saturating_add(size);
        // "-0" for no quiet zone would be valid, but not tidy.
        let start = if quiet_zone > 0 { format!("-{quiet_zone}") } else { "0".to_owned() };
        let mut out = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{start} {start} {side} {side}\" shape-rendering=\"crispEdges\">\n\
             <rect x=\"{start}\" y=\"{start}\" width=\"{side}\" height=\"{side}\" fill=\"{}\"/>\n",
            Self::hex(self.palette.background)
        );
        for (i, &color) in self.palette.layers.iter().enumerate() {
            let grid = Grid::from_fn(size, |row, column| modules[Self::partners(size, row, column)[i]]);
            // Writing to a String cannot fail.
            let _ = writeln!(out, "<path fill=\"{}\" fill-opacity=\"0.5\" d=\"{}\"/>", Self::hex(color), Self::path(&grid));
        }
        let _ = writeln!(out, "<path fill=\"{}\" d=\"{}\"/>\n</svg>", Self::hex(self.palette.front), Self::path(modules));
        out
    }

    fn hex([r, g, b]: RGB) -> String {
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    /// SVG path data that covers the `true` cells of `grid`, one outline per
    /// group of cells that share edges and one per hole in a group. Holes that
    /// touch at a corner count as one.
    ///
    /// Outlines keep the cells on their right, so holes run the other way
    /// around and stay empty under either fill rule.
    fn path(grid: &Grid<bool>) -> String {
        let size = grid.size() as isize;
        let filled = |x: isize, y: isize| (0..size).contains(&x) && (0..size).contains(&y) && grid[(y as usize, x as usize)];
        let mut out = String::new();
        let mut traced = Grid::new(grid.size(), false);
        for top in 0..size {
            for left in 0..size {
                // Every outline has an upper edge, and the first one found starts at a corner.
                if !filled(left, top) || filled(left, top - 1) || traced[(top as usize, left as usize)] {
                    continue;
                }
                // Writing to a String cannot fail.
                let _ = write!(out, "M{left} {top}");
                let (mut x, mut y, mut dx, mut dy, mut length) = (left, top, 1, 0, 0);
                loop {
                    if dx == 1 {
                        traced[(y as usize, x as usize)] = true;
                    }
                    (x, y, length) = (x + dx, y + dy, length + 1);
                    let turn = if !filled(x + (dx - dy - 1) / 2, y + (dx + dy - 1) / 2) {
                        (-dy, dx)
                    } else if filled(x + (dx + dy - 1) / 2, y + (dy - dx - 1) / 2) {
                        (dy, -dx)
                    } else {
                        continue;
                    };
                    if (x, y, turn) == (left, top, (1, 0)) {
                        break;
                    }
                    let command = if dx == 0 { 'v' } else { 'h' };
                    let _ = write!(out, "{command}{}", length * (dx + dy));
                    ((dx, dy), length) = (turn, 0);
                }
                out.push('z');
            }
        }
        out
    }

    /// The symbol as an image with `module_size` pixels per module.
    pub fn to_raster(&self, module_size: usize, quiet_zone: usize) -> Result<Raster<'static>, Error> {
        let margin = quiet_zone.checked_mul(module_size);
        Raster::from_grid(&self.colors()?, module_size, margin.ok_or(Error::ImageTooLarge)?, self.palette.background)
    }

    // Reading

    /// Reads the symbol in an image; also reads an ordinary QR code.
    ///
    /// If the image holds several, one of them is read.
    pub fn read(raster: &Raster) -> Result<RCQR1Reading, Error> {
        Self::read_in(raster, &QRView::ALL)
    }

    /// The same as [`Self::read`], but if the symbol cannot be read in the pixels as they are, it
    /// is only looked for in these views. Fewer of them take less time.
    pub fn read_in(raster: &Raster, views: &[QRView]) -> Result<RCQR1Reading, Error> {
        QRLocator::read_symbols(raster, false, views, Self::read_at, Self::restore_at)?.pop().ok_or(Error::NotFound)
    }

    /// Reads distinct symbols in the image, including copies with the same data.
    /// An image without a readable symbol gives an empty vector.
    pub fn read_all(raster: &Raster) -> Result<Vec<RCQR1Reading>, Error> {
        Self::read_all_in(raster, &QRView::ALL)
    }

    /// The same as [`Self::read_all`], but symbols that cannot be read in the pixels as they are
    /// are only looked for in these views. Fewer of them take less time.
    pub fn read_all_in(raster: &Raster, views: &[QRView]) -> Result<Vec<RCQR1Reading>, Error> {
        let mut readings = QRLocator::read_symbols(raster, true, views, Self::read_at, Self::restore_at)?;
        // Small differences in the estimated centers should not reorder a row.
        readings.sort_by(|a, b| a.position().1.total_cmp(&b.position().1));
        let mut rest = readings.as_mut_slice();
        while let Some(first) = rest.first() {
            let (_, y, height) = first.position();
            let count = rest.partition_point(|reading| reading.position().1 <= y + height / 3.0);
            let (row, tail) = rest.split_at_mut(count.max(1));
            row.sort_by(|a, b| a.position().0.total_cmp(&b.position().0));
            rest = tail;
        }
        Ok(readings)
    }

    fn read_at(colors: &Grid<RGB>, location: QRLocation) -> Result<RCQR1Reading, Error> {
        Ok(RCQR1Reading { location: Some(location), ..Self::read_colors(colors)? })
    }

    fn restore_at(patch: &QRPatch, location: QRLocation) -> Result<RCQR1Reading, Error> {
        Ok(RCQR1Reading { location: Some(location), ..Self::read_patch(patch)? })
    }

    /// Reads a symbol whose modules have to be taken apart.
    ///
    /// What was learned from the modules that are known suffices for most. If the symbol shows
    /// layers, the colors that they should have are known for all modules as soon as most of
    /// their values are, and they are learned from again.
    pub fn read_patch(patch: &QRPatch) -> Result<RCQR1Reading, Error> {
        let colors = patch.colors();
        let function = QRCode::function_modules(QRCode::version_of(colors.size())?)?;
        let (front, light) = Self::contrast(&colors, &function);
        let own = Grid::from_fn(colors.size(), |row, column| Self::like_front(colors[(row, column)], front, light));
        let references = Self::calibrate(&colors, front, light);
        let mut decided = None;
        if let Some(references) = &references {
            let (modules, confidence) = Self::reconcile(&colors, &references.clone().with_noise(&colors)?, &function, &own)?;
            if let Some(reading) = Self::decoded(&modules, &confidence, &own, Some(references))? {
                return Ok(reading);
            }
            decided = Some((references, modules, confidence));
        }
        if let Some(reading) = Self::decoded(&own, &Self::certainty(&colors, front, light), &own, None)? {
            return Ok(reading);
        }
        let Some((references, modules, confidence)) = decided else {
            return Err(Error::Uncorrectable);
        };
        let size = colors.size();
        let mut shades = RCQR1Shades::new(references);
        let looks = Self::looks(&modules, &confidence);
        let known = Grid::from_fn(size, |row, column| {
            let (look, certainty) = looks[row * size + column];
            (shades.colors[look], certainty)
        });
        let seen = patch.colors_like(&known)?;
        shades.measure(&seen, &looks);
        let whitened: Vec<Scaled> = seen.cells().iter().map(|&color| shades.whitened(color)).collect();
        let limit = (RCQR1Shades::LIMIT * RCQR1Shades::UNIT * RCQR1Shades::UNIT) as i32;
        let (modules, confidence) = Self::decide(&whitened, &shades.colors.map(|color| shades.whitened(color)), limit, &function, &own)?;
        Self::decoded(&modules, &confidence, &own, Some(references))?.ok_or(Error::Uncorrectable)
    }

    /// The symbol with these modules; `None` if it cannot be corrected.
    fn decoded(modules: &Grid<bool>, confidence: &Grid<u8>, own: &Grid<bool>, references: Option<&RCQR1References>) -> Result<Option<RCQR1Reading>, Error> {
        match QRCode::decode_with_confidence(modules, confidence) {
            Ok(code) => Ok(Some(RCQR1Reading { restored: Self::differences(own, code.modules()), code, references: references.cloned(), location: None })),
            Err(e) if e.is_of_device() => Err(e),
            Err(_) => Ok(None),
        }
    }

    /// Which of the references each module has if these are the values of all, and how certain that is, from 0 to 1.
    fn looks(modules: &Grid<bool>, confidence: &Grid<u8>) -> Vec<(usize, f64)> {
        let size = modules.size();
        let look = |place: (usize, usize)| {
            if modules[place] {
                return (SETS, confidence[place]);
            }
            let partners = Self::partners(size, place.0, place.1);
            let set = partners.iter().enumerate().map(|(layer, &partner)| usize::from(modules[partner]) << layer).sum();
            (set, partners.iter().fold(confidence[place], |least, &partner| least.min(confidence[partner])))
        };
        (0..size * size)
            .map(|i| {
                let (look, certainty) = look((i / size, i % size));
                (look, f64::from(certainty) / f64::from(QRCode::MAX_CONFIDENCE))
            })
            .collect()
    }

    /// How certain the value of each module is by its own color: not at all in the middle between
    /// the front and the usual light module, and entirely where it is like one of them.
    fn certainty(colors: &Grid<RGB>, front: RGB, light: RGB) -> Grid<u8> {
        let (front, light) = (i32::from(Raster::luma(front)), i32::from(Raster::luma(light)));
        let most = (front - light).abs().max(1);
        let limit = i32::from(QRCode::MAX_CONFIDENCE);
        Grid::from_fn(colors.size(), |row, column| {
            let beyond = (2 * i32::from(Raster::luma(colors[(row, column)])) - front - light).abs();
            (beyond * limit / most).min(limit) as u8
        })
    }

    /// The usual colors of dark and of light modules, by those whose value is known.
    fn contrast(colors: &Grid<RGB>, function: &Grid<Option<bool>>) -> (RGB, RGB) {
        let of = |value: bool| -> Vec<RGB> {
            function.cells().iter().zip(colors.cells()).filter(|(known, _)| **known == Some(value)).map(|(_, &color)| color).collect()
        };
        (Self::median(&of(true)), Self::median(&of(false)))
    }

    /// Reads a symbol from the color of each module, without the quiet zone.
    ///
    /// If the layers cannot be used, the symbol is read as an ordinary QR
    /// code from its front alone.
    pub fn read_colors(colors: &Grid<RGB>) -> Result<RCQR1Reading, Error> {
        let function = QRCode::function_modules(QRCode::version_of(colors.size())?)?;
        let (front, light) = Self::contrast(colors, &function);
        let own = Grid::from_fn(colors.size(), |row, column| Self::like_front(colors[(row, column)], front, light));
        if let Some(references) = Self::calibrate(colors, front, light) {
            let noisy = references.clone().with_noise(colors)?;
            let (modules, confidence) = Self::reconcile(colors, &noisy, &function, &own)?;
            if let Some(reading) = Self::decoded(&modules, &confidence, &own, Some(&references))? {
                return Ok(reading);
            }
        }
        let code = QRCode::decode(&own)?;
        Ok(RCQR1Reading { restored: Self::differences(&own, code.modules()), code, references: None, location: None })
    }

    /// The median of each channel; black for no colors.
    fn median(colors: &[RGB]) -> RGB {
        std::array::from_fn(|channel| {
            let mut values: Vec<u8> = colors.iter().map(|color| color[channel]).collect();
            values.sort_unstable();
            values.get(values.len() / 2).copied().unwrap_or(0)
        })
    }

    fn differences(a: &Grid<bool>, b: &Grid<bool>) -> usize {
        a.cells().iter().zip(b.cells()).filter(|(x, y)| x != y).count()
    }

    /// Whether a color is nearer to the front than to the usual light module, by luma.
    fn like_front(color: RGB, front: RGB, light: RGB) -> bool {
        let luma = Raster::luma(color);
        luma.abs_diff(Raster::luma(front)) < luma.abs_diff(Raster::luma(light))
    }

    fn color_distance(a: RGB, b: RGB) -> i64 {
        RCQR1References::distance(a.map(i32::from), b.map(i32::from))
    }

    /// Measures the background and the color of each layer (spec/v1.md
    /// section 5); `None` if the symbol shows no layers there.
    fn calibrate(colors: &Grid<RGB>, front: RGB, light: RGB) -> Option<RCQR1References> {
        let last = colors.size() - 1;
        let dark = Raster::luma(front);
        let bright = Raster::luma(light);
        let corner = |place: fn(usize, usize, usize) -> (usize, usize)| -> Vec<RGB> {
            Self::calibration_modules()
                .map(|(row, column)| colors[place(last, row, column)])
                // A module that looks like the front is damaged. A layer keeps a third
                // of the way from the front (spec/v1.md section 4), so half of that is left for noise.
                .filter(|&color| {
                    let way = u32::from(Raster::luma(color).abs_diff(dark));
                    way * 6 > u32::from(dark.abs_diff(bright))
                })
                .collect()
        };
        // The corners in the order of the layers they show: red, green, blue.
        let corners =
            [corner(|last, row, column| (last - row, column)), corner(|_, row, column| (row, column)), corner(|last, row, column| (row, last - column))];
        if corners.iter().any(|c| c.len() < 2 * Self::MIN_CALIBRATION) {
            return None;
        }
        // The first guesses skip a few modules, which may be damaged: the
        // background is farthest from the front, a layer farthest from the background.
        let mut shown: Vec<RGB> = corners.iter().flatten().copied().collect();
        shown.sort_by_key(|&color| std::cmp::Reverse(Raster::luma(color).abs_diff(dark)));
        let mut background = shown[Self::MIN_CALIBRATION + 1];
        let mut primaries = [0, 1, 2].map(|i: usize| {
            let mut corner = corners[i].clone();
            corner.sort_by_key(|&color| std::cmp::Reverse(Self::color_distance(color, background)));
            corner[Self::MIN_CALIBRATION / 2]
        });
        for _ in 0..4 {
            let mut plain = Vec::new();
            let mut tinted: [Vec<RGB>; LAYERS] = Default::default();
            for ((corner, primary), group) in corners.iter().zip(&primaries).zip(&mut tinted) {
                for &color in corner {
                    if Self::color_distance(color, *primary) < Self::color_distance(color, background) {
                        group.push(color);
                    } else {
                        plain.push(color);
                    }
                }
            }
            if plain.is_empty() || tinted.iter().any(Vec::is_empty) {
                return None;
            }
            background = Self::median(&plain);
            primaries = tinted.map(|group| Self::median(&group));
        }
        let references = RCQR1References::from_primaries(front, background, primaries);
        references.distinct().then_some(references)
    }

    /// Colors on the device.
    fn upload(processor: &Processor, colors: &[Scaled]) -> Result<Buffer<Int3>, Error> {
        processor.upload(&colors.iter().map(|&[red, green, blue]| Int3::new(red, green, blue)).collect::<Vec<Int3>>())
    }

    /// The most likely value of every module and how certain it is.
    ///
    /// A module and its partners show each other's values, so they are
    /// decided together: every combination of values predicts a color for
    /// each of them, and the combination nearest to the colors seen wins
    /// (spec/v1.md section 6). `own` gives the modules that stay undecided.
    ///
    /// # Panics
    ///
    /// If the grids differ in size.
    pub fn reconcile(
        colors: &Grid<RGB>,
        references: &RCQR1References,
        function: &Grid<Option<bool>>,
        own: &Grid<bool>,
    ) -> Result<(Grid<bool>, Grid<u8>), Error> {
        assert!(function.size() == colors.size() && own.size() == colors.size());
        // Squared distances of colors in eighths, and the limits that follow from
        // them, are below 2^28; four of them still fit.
        let limit = i32::try_from(references.limit).unwrap_or(1 << 28).min(1 << 28);
        let scaled: Vec<Scaled> = colors.cells().iter().map(|color| color.map(|value| i32::from(value) * SCALE)).collect();
        Self::decide(&scaled, &references.colors, limit, function, own)
    }

    /// [`Self::reconcile`] for colors in any unit, in whose square `limit` is: at most 2^28.
    fn decide(
        colors: &[Scaled],
        references: &[Scaled; SETS + 1],
        limit: i32,
        function: &Grid<Option<bool>>,
        own: &Grid<bool>,
    ) -> Result<(Grid<bool>, Grid<u8>), Error> {
        let size = function.size();
        let known: Vec<u8> = function.cells().iter().map(|known| known.map_or(RCQR1Kernels::UNDECIDED, u8::from)).collect();
        let processor = Processor::shared()?;
        let values = processor.buffer::<u8>(size * size)?;
        let confidence = processor.buffer::<u8>(size * size)?;
        let kernel = RCQR1Kernels::reconcile(
            &Self::upload(processor, colors)?,
            &Self::upload(processor, references)?,
            limit,
            &processor.upload(&known)?,
            Processor::count(size)?,
            &values,
            &confidence,
        );
        processor.run(kernel, [Processor::count(size.div_ceil(2))?; 2])?;
        let (values, confidence) = (values.read()?, confidence.read()?);
        let modules = Grid::from_fn(size, |row, column| match values[row * size + column] {
            RCQR1Kernels::UNDECIDED => own[(row, column)],
            value => value == 1,
        });
        let confidence = Grid::from_fn(size, |row, column| confidence[row * size + column]);
        Ok((modules, confidence))
    }
}

impl RCQRBase for RCQR1 {
    const VERSION: u32 = RCQR1::VERSION;
    type Reading = RCQR1Reading;

    fn from_text(text: &str) -> Result<RCQR1, Error> {
        RCQR1::from_text(text)
    }

    fn read(raster: &Raster) -> Result<RCQR1Reading, Error> {
        RCQR1::read(raster)
    }

    fn read_all(raster: &Raster) -> Result<Vec<RCQR1Reading>, Error> {
        RCQR1::read_all(raster)
    }

    fn read_in(raster: &Raster, views: &[QRView]) -> Result<RCQR1Reading, Error> {
        RCQR1::read_in(raster, views)
    }

    fn read_all_in(raster: &Raster, views: &[QRView]) -> Result<Vec<RCQR1Reading>, Error> {
        RCQR1::read_all_in(raster, views)
    }

    fn read_colors(colors: &Grid<RGB>) -> Result<RCQR1Reading, Error> {
        RCQR1::read_colors(colors)
    }

    fn code(&self) -> &QRCode {
        RCQR1::code(self)
    }

    fn colors(&self) -> Result<Grid<RGB>, Error> {
        RCQR1::colors(self)
    }

    fn to_svg(&self) -> String {
        RCQR1::to_svg(self, RCQR1::DEFAULT_QUIET_ZONE)
    }

    fn to_raster(&self) -> Result<Raster<'static>, Error> {
        RCQR1::to_raster(self, RCQR1::DEFAULT_MODULE_SIZE, RCQR1::DEFAULT_QUIET_ZONE)
    }
}
