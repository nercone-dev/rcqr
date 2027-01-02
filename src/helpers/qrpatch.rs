use crate::error::Error;
use crate::helpers::{Equalizer, EqualizerCases, Grid, Light, QRCode, QRLocation, RGB, Raster};

/// A color in proportion to light.
pub type LinearRGB = [f64; 3];

/// The part of an image in which a QR code is, with the means to take its modules apart.
///
/// Blur, shake and small pixels mix the light of neighboring modules. How they do that is
/// learned from the symbol itself: many of its modules are known, such as those of the finder
/// patterns, and an [`Equalizer`] is made that gives their values from the light in and around
/// each of them. Applied to the others, it gives theirs.
#[derive(Clone, Debug)]
pub struct QRPatch {
    size: usize,
    inverted: bool,
    /// The light at points half a module apart, from [`Self::MARGIN`] points before the symbol.
    samples: Grid<LinearRGB>,
    /// The brightness of each.
    light: Grid<f64>,
    /// For each module, and those around the symbol, the light of the darkest places nearby,
    /// and how much brighter the brightest ones are.
    levels: Grid<(f64, f64)>,
    equalizer: Equalizer,
}

impl QRPatch {
    /// How far from the center of a module light is taken into account, in half modules.
    const REACH: usize = 3;
    /// The points for a module, and a constant.
    const INPUTS: usize = (2 * Self::REACH + 1).pow(2) + 1;
    const MARGIN: usize = Self::REACH + 1;
    /// The color of a module has less detail than its brightness in most images: for it, the mean
    /// of nine points is taken, in the module and in those around it.
    const TINTS: usize = 9;
    /// The weight of the squares of the equalizer's weights.
    const RIDGE: f64 = 0.02;
    /// How often modules that were decided are taken as known to decide all of them again.
    const ROUNDS: usize = 3;
    /// More modules tell an equalizer nothing new, but take time.
    const MAX_CASES: usize = 1500;
    /// The share of the known modules that have to be right for a symbol to be there.
    pub const MIN_KNOWN: f64 = 0.85;
    /// Modules of fewer pixels are sampled on the smoothest curve through the pixels, which
    /// otherwise would blur them once more, and in some places more than in others.
    const SMALL_SIDE: f64 = 4.0;
    /// The pixels on each side that this curve depends on.
    const WINDOW: usize = 3;
    /// The most points, in each direction, whose mean is a sample.
    const MOST_POINTS: usize = 5;
    /// The modules from one place where the levels are measured to the next, and around it.
    const LEVEL_STEP: usize = 4;
    const LEVEL_REACH: usize = 9;
    /// The share of the light that the brightest places have in [`Self::colors`].
    pub const BRIGHT: f64 = 0.83;

    /// Fails if there is no QR code at this place.
    pub fn new(raster: &Raster, location: &QRLocation) -> Result<QRPatch, Error> {
        let size = location.size;
        let function = QRCode::function_modules(QRCode::version_of(size)?)?;
        let samples = Self::sampled(raster, location)?;
        let light = Grid::from_fn(samples.size(), |row, column| Self::brightness(samples[(row, column)]));
        let levels = Self::measured(&light, size);
        let equalizer = Equalizer::new(Vec::new());
        let mut patch = QRPatch { size, inverted: location.inverted, samples, light, levels, equalizer };
        patch.learn(&function)?;
        Ok(patch)
    }

    pub fn size(&self) -> usize {
        self.size
    }

    /// The patch of the same symbol seen in a mirror.
    pub fn transposed(&self) -> QRPatch {
        let side = 2 * Self::REACH + 1;
        let weights = self.equalizer.weights();
        let turned = (0..side * side).map(|i| weights[i % side * side + i / side]).chain([weights[side * side]]);
        QRPatch {
            samples: Grid::from_fn(self.samples.size(), |row, column| self.samples[(column, row)]),
            light: Grid::from_fn(self.light.size(), |row, column| self.light[(column, row)]),
            levels: Grid::from_fn(self.levels.size(), |row, column| self.levels[(column, row)]),
            equalizer: Equalizer::new(turned.collect()),
            ..*self
        }
    }

    /// The brightness of a color in proportion to light (Rec. 709).
    pub fn brightness([red, green, blue]: LinearRGB) -> f64 {
        0.2126 * red + 0.7152 * green + 0.0722 * blue
    }

    // Sampling

    /// The light at the points of the patch, each the mean of its surroundings.
    fn sampled(raster: &Raster, location: &QRLocation) -> Result<Grid<LinearRGB>, Error> {
        let light: [f64; 256] = std::array::from_fn(|value| Light::of_srgb(value as f64));
        let map = &location.transform;
        let middle = location.size as f64 / 2.0;
        let (center, beside) = (map.apply(middle, middle)?, map.apply(middle + 1.0, middle)?);
        let side = (beside.0 - center.0).hypot(beside.1 - center.1);
        // About one for each pixel.
        let points = ((side / 2.0 + 0.5) as usize).clamp(1, Self::MOST_POINTS);
        let across = 2 * location.size + 1 + 2 * Self::MARGIN;
        let mut cells = Vec::with_capacity(across * across);
        for place in 0..across * across {
            let mut total = [0.0; 3];
            for point in 0..points * points {
                let along = |sample: usize, point: usize| {
                    let inside = (point as f64 + 0.5) / points as f64 - 0.5;
                    (sample as f64 - Self::MARGIN as f64 + inside) / 2.0
                };
                let (x, y) = map.apply(along(place % across, point % points), along(place / across, point / points))?;
                let color = if side < Self::SMALL_SIDE { Self::smooth(raster, &light, x, y) } else { Self::straight(raster, &light, x, y) };
                for (sum, value) in total.iter_mut().zip(color) {
                    *sum += value;
                }
            }
            cells.push(total.map(|sum| sum / (points * points) as f64));
        }
        Ok(Grid::from_fn(across, |row, column| cells[row * across + column]))
    }

    /// The light between the centers of the four pixels around a place, in proportion to how near they are.
    fn straight(raster: &Raster, light: &[f64; 256], x: f64, y: f64) -> LinearRGB {
        let split = |value: f64, size: usize| {
            let value = (value - 0.5).clamp(0.0, (size - 1) as f64);
            let whole = value as usize;
            (whole, (whole + 1).min(size - 1), value - whole as f64)
        };
        let (left, right, dx) = split(x, raster.width());
        let (top, bottom, dy) = split(y, raster.height());
        let of = |x: usize, y: usize| raster.pixel(x, y).map(|value| light[usize::from(value)]);
        let (a, b, c, d) = (of(left, top), of(right, top), of(left, bottom), of(right, bottom));
        std::array::from_fn(|i| {
            let (above, below) = (a[i] + (b[i] - a[i]) * dx, c[i] + (d[i] - c[i]) * dx);
            above + (below - above) * dy
        })
    }

    /// The light at a place on the smoothest curve through the pixels around it (Lanczos).
    fn smooth(raster: &Raster, light: &[f64; 256], x: f64, y: f64) -> LinearRGB {
        const WIDTH: usize = 2 * QRPatch::WINDOW;
        let split = |value: f64, size: usize| -> [(usize, f64); WIDTH] {
            let value = (value - 0.5).clamp(-1.0, size as f64);
            let first = value.floor() - (Self::WINDOW - 1) as f64;
            let pixels: [(usize, f64); WIDTH] = std::array::from_fn(|i| {
                let pixel = first + i as f64;
                (pixel.clamp(0.0, (size - 1) as f64) as usize, Self::lanczos(value - pixel))
            });
            let total: f64 = pixels.iter().map(|(_, weight)| weight).sum();
            pixels.map(|(pixel, weight)| (pixel, weight / total))
        };
        let (columns, rows) = (split(x, raster.width()), split(y, raster.height()));
        let mut out = [0.0; 3];
        for (row, down) in rows {
            let mut line = [0.0; 3];
            for (column, across) in columns {
                for (sum, value) in line.iter_mut().zip(raster.pixel(column, row)) {
                    *sum += light[usize::from(value)] * across;
                }
            }
            for (sum, value) in out.iter_mut().zip(line) {
                *sum += value * down;
            }
        }
        out
    }

    fn lanczos(distance: f64) -> f64 {
        let window = Self::WINDOW as f64;
        if distance.abs() < 1e-9 {
            return 1.0;
        }
        if distance.abs() >= window {
            return 0.0;
        }
        let angle = std::f64::consts::PI * distance;
        window * angle.sin() * (angle / window).sin() / (angle * angle)
    }

    /// The levels of each module, and of those around the symbol. They are measured at some places,
    /// and interpolated in between.
    fn measured(light: &Grid<f64>, size: usize) -> Grid<(f64, f64)> {
        let places = size.div_ceil(Self::LEVEL_STEP) + 1;
        let measured = Grid::from_fn(places, |row, column| {
            let range = |place: usize| {
                let middle = place * Self::LEVEL_STEP * 2 + Self::MARGIN;
                // Every other point tells as much as all of them.
                (middle.saturating_sub(Self::LEVEL_REACH)..(middle + Self::LEVEL_REACH + 1).min(light.size())).step_by(2)
            };
            let mut near: Vec<f64> = range(row).flat_map(|row| range(column).map(move |column| light[(row, column)])).collect();
            near.sort_unstable_by(f64::total_cmp);
            // Single places may be damaged, or brighter by noise.
            let few = near.len() / 12;
            // The smoothest curve through pixels can go below 0 beside an edge.
            (near[few].max(0.0), near[near.len() - 1 - few].max(0.0))
        });
        let split = |module: usize| {
            let place = ((module as f64 - 0.5) / Self::LEVEL_STEP as f64).clamp(0.0, (places - 1) as f64);
            let whole = (place as usize).min(places - 2);
            (whole, place - whole as f64)
        };
        Grid::from_fn(size + 2, |row, column| {
            let ((top, dy), (left, dx)) = (split(row), split(column));
            let between = |of: fn((f64, f64)) -> f64| {
                let at = |row: usize, column: usize| of(measured[(row, column)]);
                let above = at(top, left) + (at(top, left + 1) - at(top, left)) * dx;
                let below = at(top + 1, left) + (at(top + 1, left + 1) - at(top + 1, left)) * dx;
                above + (below - above) * dy
            };
            let (low, high) = (between(|level| level.0), between(|level| level.1));
            (low, (high - low).max(1e-6))
        })
    }

    // Learning

    /// The point at the center of a module of [`Self::levels`].
    fn center(module: usize) -> usize {
        2 * module + Self::MARGIN - 1
    }

    /// The light around a module of [`Self::levels`], where 0 is as dark as the darkest places
    /// nearby and 1 as bright as the brightest ones, and then a 1.
    fn inputs(&self, row: usize, column: usize, out: &mut [f64]) {
        let (low, range) = self.levels[(row, column)];
        let side = 2 * Self::REACH + 1;
        let (top, left) = (Self::center(row) - Self::REACH, Self::center(column) - Self::REACH);
        for (number, line) in out.chunks_mut(side).take(side).enumerate() {
            for (input, light) in line.iter_mut().zip(&self.light.row(top + number)[left..]) {
                *input = (light - low) / range;
            }
        }
        out[side * side] = 1.0;
    }

    /// Makes the equalizer from the known modules, and then from all that it decides.
    fn learn(&mut self, function: &Grid<Option<bool>>) -> Result<(), Error> {
        let total = self.size + 2;
        let bright = |dark: bool| f64::from(u8::from(dark == self.inverted));
        // Around the symbol is the quiet zone.
        let known: Vec<Option<f64>> = (0..total * total)
            .map(|i| match (i / total, i % total) {
                (row, column) if row == 0 || column == 0 || row > self.size || column > self.size => Some(bright(false)),
                (row, column) => function[(row - 1, column - 1)].map(bright),
            })
            .collect();
        let (certain, open): (Vec<usize>, Vec<usize>) = (0..known.len()).partition(|&i| known[i].is_some());
        let some = |of: &[usize]| -> Vec<usize> { of.iter().copied().step_by(of.len().div_ceil(Self::MAX_CASES).max(1)).collect() };
        let (certain, open) = (some(&certain), some(&open));
        let mut inputs = [0.0; Self::INPUTS];
        let mut base = EqualizerCases::new(Self::INPUTS);
        for &i in &certain {
            self.inputs(i / total, i % total, &mut inputs);
            base.add(&inputs, known[i].unwrap_or(0.0), 1.0);
        }
        self.equalizer = Self::solved(&base)?;
        let right = certain.iter().filter(|&&i| {
            self.inputs(i / total, i % total, &mut inputs);
            Some(self.equalizer.apply(&inputs) > 0.5) == known[i].map(|value| value > 0.5)
        });
        if (right.count() as f64) < Self::MIN_KNOWN * certain.len() as f64 {
            return Err(Error::NotFound);
        }
        for _ in 1..Self::ROUNDS {
            let mut cases = base.clone();
            for &i in &open {
                self.inputs(i / total, i % total, &mut inputs);
                let value = self.equalizer.apply(&inputs);
                let certainty = ((value - 0.5).abs() * 2.0).min(1.0);
                cases.add(&inputs, if value > 0.5 { 1.0 } else { 0.0 }, certainty * certainty);
            }
            self.equalizer = Self::solved(&cases)?;
        }
        Ok(())
    }

    fn solved(cases: &EqualizerCases) -> Result<Equalizer, Error> {
        cases.solve(Self::RIDGE).ok_or(Error::NotFound)
    }

    // Colors

    /// The color of each module as it would look in even light without blur: the brightest places
    /// around it have [`Self::BRIGHT`] of the light.
    pub fn colors(&self) -> Grid<RGB> {
        let side = 2 * Self::REACH + 1;
        let (weights, constant) = self.equalizer.weights().split_at(side * side);
        let sum: f64 = weights.iter().sum();
        Grid::from_fn(self.size, |row, column| {
            let (row, column) = (row + 1, column + 1);
            let (low, range) = self.levels[(row, column)];
            let (top, left) = (Self::center(row) - Self::REACH, Self::center(column) - Self::REACH);
            let mut total = [0.0; 3];
            for (number, weights) in weights.chunks(side).enumerate() {
                for (weight, sample) in weights.iter().zip(&self.samples.row(top + number)[left..]) {
                    for (sum, value) in total.iter_mut().zip(sample) {
                        *sum += weight * value;
                    }
                }
            }
            // As in `inputs`, but the other way around for the result.
            total.map(|total| {
                let light = low + (total - low * sum) + range * constant[0];
                (Light::to_srgb(light / (low + range) * Self::BRIGHT) + 0.5) as u8
            })
        })
    }

    /// The color of each module such that those of `known` modules come as near as possible to what
    /// is given for them. That has a weight for each, 0 if nothing is known.
    ///
    /// Each channel is learned by itself, from the light and from the colors around a module.
    pub fn colors_like(&self, known: &Grid<(LinearRGB, f64)>) -> Result<Grid<LinearRGB>, Error> {
        let inputs = Self::INPUTS + Self::TINTS;
        let size = self.size;
        // For each point, the sum of the colors beyond the brightness of the nine points around it.
        let across = self.samples.size();
        let tint = Grid::from_fn(across, |row, column| {
            if row < 1 || column < 1 || row + 1 >= across || column + 1 >= across {
                return [0.0; 3];
            }
            let mut total = [0.0; 3];
            for (y, x) in (0..9).map(|i| (row + i / 3 - 1, column + i % 3 - 1)) {
                let light = self.light[(y, x)];
                for (sum, value) in total.iter_mut().zip(self.samples[(y, x)]) {
                    *sum += value - light;
                }
            }
            total
        });
        let fill = |place: usize, channel: usize, out: &mut [f64]| {
            let (row, column) = (place / size + 1, place % size + 1);
            let (_, range) = self.levels[(row, column)];
            for (i, input) in out.iter_mut().enumerate() {
                let point = (Self::center(row) + i / 3 * 2 - 2, Self::center(column) + i % 3 * 2 - 2);
                *input = tint[point][channel] / 9.0 / range;
            }
        };
        let cases: Vec<usize> = (0..size * size).filter(|i| known.cells()[*i].1 > 0.0).collect();
        let step = cases.len().div_ceil(Self::MAX_CASES).max(1);
        let mut values = vec![0.0; inputs];
        let mut out = vec![[0.0; 3]; size * size];
        for channel in 0..3 {
            let mut sums = EqualizerCases::new(inputs);
            for &place in cases.iter().step_by(step) {
                let (color, weight) = known.cells()[place];
                self.inputs(place / size + 1, place % size + 1, &mut values[..Self::INPUTS]);
                fill(place, channel, &mut values[Self::INPUTS..]);
                sums.add(&values, color[channel], weight);
            }
            let equalizer = Self::solved(&sums)?;
            for (place, color) in out.iter_mut().enumerate() {
                self.inputs(place / size + 1, place % size + 1, &mut values[..Self::INPUTS]);
                fill(place, channel, &mut values[Self::INPUTS..]);
                color[channel] = equalizer.apply(&values);
            }
        }
        Ok(Grid::from_fn(size, |row, column| out[row * size + column]))
    }
}
