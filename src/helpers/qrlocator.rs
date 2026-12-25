use std::collections::HashMap;

use crate::error::Error;
use crate::helpers::{Grid, Homography, Point, QRCode, RGB, Raster};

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

/// A finder pattern candidate.
#[derive(Clone, Copy, Debug)]
pub struct QRFinder {
    /// The center in pixels.
    pub x: f64,
    pub y: f64,
    /// The module size estimated there, in pixels.
    pub module: f64,
    /// The number of scan lines that crossed it.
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
/// light.
#[derive(Clone, Debug)]
pub struct QRLocator<'a> {
    raster: &'a Raster,
    inverted: bool,
    tile: usize,
    columns: usize,
    /// For each tile, the luma from which (inverted) or up to which a pixel is dark.
    limits: Vec<i32>,
}

impl<'a> QRLocator<'a> {
    /// Beyond the middle: composites of layers may reach it (spec/v1.md section 4).
    pub const THRESHOLDS: [f64; 3] = [0.6, 0.75, 0.45];
    pub const TILES: usize = 16;
    pub const MIN_CONTRAST: i32 = 24;
    /// A finder pattern is three modules high at its center, so a real one is crossed more than once.
    pub const MIN_HITS: u32 = 2;
    /// Side of the cells, in pixels, by which candidates are looked up.
    const CELL: i64 = 32;
    pub const MAX_FINDERS: usize = 12;
    pub const MAX_TRIPLES: usize = 10;
    pub const SCAN_LINES: usize = 400;

    /// Uses [`Self::THRESHOLDS`]' first value if `threshold` is not between 0 and 1.
    pub fn new(raster: &'a Raster, inverted: bool, threshold: f64) -> QRLocator<'a> {
        let threshold = if threshold > 0.0 && threshold < 1.0 {
            threshold
        } else {
            Self::THRESHOLDS[0]
        };
        let tile = raster
            .width()
            .max(raster.height())
            .div_ceil(Self::TILES)
            .max(8);
        QRLocator {
            raster,
            inverted,
            tile,
            columns: raster.width().div_ceil(tile),
            limits: Self::tile_limits(raster, inverted, threshold, tile),
        }
    }

    /// Yields the possible places of QR codes, the likelier ones first.
    pub fn locate(raster: &'a Raster) -> impl Iterator<Item = QRLocation> + 'a {
        Self::THRESHOLDS
            .into_iter()
            .flat_map(|threshold| [(threshold, false), (threshold, true)])
            .flat_map(move |(threshold, inverted)| {
                Self::new(raster, inverted, threshold).into_locations()
            })
    }

    fn tile_limits(raster: &Raster, inverted: bool, threshold: f64, tile: usize) -> Vec<i32> {
        let columns = raster.width().div_ceil(tile);
        let rows = raster.height().div_ceil(tile);
        let step = (tile / 24).max(1);
        let mut ranges = vec![(255, 0); rows * columns];
        for y in (0..raster.height()).step_by(step) {
            for x in (0..raster.width()).step_by(step) {
                let value = i32::from(Raster::luma(raster.pixel(x, y)));
                let (low, high) = &mut ranges[y / tile * columns + x / tile];
                *low = value.min(*low);
                *high = value.max(*high);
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

    /// Whether the pixel is dark; pixels outside the image are not.
    pub fn dark(&self, x: i64, y: i64) -> bool {
        let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) else {
            return false;
        };
        if x >= self.raster.width() || y >= self.raster.height() {
            return false;
        }
        let limit = self.limits[y / self.tile * self.columns + x / self.tile];
        let value = i32::from(Raster::luma(self.raster.pixel(x, y)));
        if self.inverted {
            value >= limit
        } else {
            value <= limit
        }
    }

    fn dark_at(&self, (x, y): Point) -> bool {
        self.dark(x.floor() as i64, y.floor() as i64)
    }

    // Finder patterns

    /// The module size if five runs have the proportions 1:1:3:1:1 of a finder pattern.
    pub fn module_of(runs: [usize; 5]) -> Option<f64> {
        let total: usize = runs.iter().sum();
        if total < 7 || runs.contains(&0) {
            return None;
        }
        let module = total as f64 / 7.0;
        let slack = module * 0.6;
        let fits = |i: usize, modules: f64| {
            (runs[i] as f64 - modules * module).abs() < slack * if i == 2 { 2.0 } else { 1.0 }
        };
        ([0, 1, 3, 4].into_iter().all(|i| fits(i, 1.0)) && fits(2, 3.0)).then_some(module)
    }

    /// The (center, module size) of a finder pattern on the horizontal or
    /// vertical line through (x, y), measured along that line.
    fn cross(&self, x: i64, y: i64, vertical: bool, longest: usize) -> Option<(f64, f64)> {
        let (dx, dy) = if vertical { (0, 1) } else { (1, 0) };
        if !self.dark(x, y) {
            return None;
        }
        let mut runs = [0, 0, 1, 0, 0];
        let mut ends = [0i64; 2];
        for (end, (sign, order)) in ends.iter_mut().zip([(-1, [2, 1, 0]), (1, [2, 3, 4])]) {
            let mut distance = 1;
            for (state, run) in order.into_iter().enumerate() {
                while runs[run] <= longest
                    && self.dark(x + sign * distance * dx, y + sign * distance * dy) == (state != 1)
                {
                    runs[run] += 1;
                    distance += 1;
                }
            }
            *end = distance;
        }
        let module = Self::module_of(runs)?;
        let start = (x * dx + y * dy) as f64;
        Some((start + (ends[1] - ends[0] + 1) as f64 / 2.0, module))
    }

    /// The finder pattern candidates, those crossed most often first.
    pub fn finders(&self) -> Vec<QRFinder> {
        let step = (self.raster.height() / Self::SCAN_LINES).max(1);
        let mut found = self.scan(step);
        if found.len() < 3 && step > 1 {
            found = self.scan(1);
        }
        found.sort_by_key(|finder| std::cmp::Reverse(finder.hits));
        found.truncate(Self::MAX_FINDERS);
        found
    }

    /// The candidates crossed by at least [`Self::MIN_HITS`] of the lines `step` pixels apart.
    fn scan(&self, step: usize) -> Vec<QRFinder> {
        let mut found: Vec<QRFinder> = Vec::new();
        let mut cells = HashMap::new();
        let width = self.raster.width();
        let mut starts = Vec::new();
        for y in (step / 2..self.raster.height()).step_by(step) {
            let y = y as i64;
            let first = self.dark(0, y);
            let mut last = first;
            starts.clear();
            starts.push(0);
            for x in 1..width {
                let dark = self.dark(x as i64, y);
                if dark != last {
                    starts.push(x);
                    last = dark;
                }
            }
            starts.push(width);
            for edges in starts.windows(6).skip(usize::from(!first)).step_by(2) {
                let runs = std::array::from_fn(|i| edges[i + 1] - edges[i]);
                if Self::module_of(runs).is_none() {
                    continue;
                }
                let x = ((edges[2] + edges[3]) / 2) as i64;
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

    /// Yields the possible places of QR codes of this polarity, the likelier ones first.
    pub fn into_locations(self) -> impl Iterator<Item = QRLocation> + 'a {
        let finders = self.finders();
        let mut triples = Vec::new();
        for (i, &corner) in finders.iter().enumerate() {
            for (j, &a) in finders.iter().enumerate() {
                for (k, &b) in finders.iter().enumerate().skip(j + 1) {
                    if i == j || i == k {
                        continue;
                    }
                    if let Some(score) = Self::triple_score(&corner, &a, &b) {
                        triples.push((score, corner, a, b));
                    }
                }
            }
        }
        triples.sort_by(|a, b| a.0.total_cmp(&b.0));
        triples.truncate(Self::MAX_TRIPLES);
        triples.into_iter().flat_map(move |(_, corner, a, b)| {
            let turn = (a.x - corner.x) * (b.y - corner.y) - (a.y - corner.y) * (b.x - corner.x);
            let (right, bottom) = if turn > 0.0 { (a, b) } else { (b, a) };
            // The second order reads a mirrored symbol.
            let mut out = self.fit(&corner, &right, &bottom);
            out.extend(self.fit(&corner, &bottom, &right));
            out
        })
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

    /// The symbols with these finder patterns, by how well their timing patterns match.
    fn fit(&self, corner: &QRFinder, right: &QRFinder, bottom: &QRFinder) -> Vec<QRLocation> {
        let mut estimate = 0.0;
        for other in [right, bottom] {
            let module = (self.span(corner, other) + self.span(other, corner)) / 2.0;
            estimate += corner.distance(other) / module / 2.0;
        }
        // Checked before the fourth corner is searched for, which takes far longer.
        if !(self.alternates(corner, right, bottom, estimate + 7.0)
            && self.alternates(corner, bottom, right, estimate + 7.0))
        {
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
            if let Some(place) = self.alignment(&affine, size)? {
                source[3] = (size as f64 - 6.5, size as f64 - 6.5);
                target[3] = place;
                return Homography::from_points(&source, &target);
            }
        }
        target[3] = affine.apply(far, far)?;
        self.settle(&source, &target, size)
    }

    /// The pixel at the center of the alignment pattern nearest the fourth corner.
    fn alignment(&self, transform: &Homography, size: usize) -> Result<Option<Point>, Error> {
        // Half module steps. Perspective moves the pattern in proportion to the size.
        let reach = 2 * (size / 5).max(4) as i32;
        let expected = size as f64 - 6.5;
        let mut best = 22;
        let mut places: Vec<Point> = Vec::new();
        for i in -reach..=reach {
            for j in -reach..=reach {
                let x = expected + f64::from(j) / 2.0;
                let y = expected + f64::from(i) / 2.0;
                let mut score = 0;
                for row in -2..=2i32 {
                    for column in -2..=2i32 {
                        let point = transform.apply(x + f64::from(column), y + f64::from(row))?;
                        let expected = row.abs().max(column.abs()) != 1;
                        score += i32::from(self.dark_at(point) == expected);
                    }
                    if score + (2 - row) * 5 < best {
                        break;
                    }
                }
                if score < best {
                    continue;
                }
                if score > best {
                    best = score;
                    places.clear();
                }
                places.push((x, y));
            }
        }
        // Of the places that match equally well, the nearest to the estimate.
        let distance = |p: &Point| (p.0 - expected).powi(2) + (p.1 - expected).powi(2);
        let Some((mut x, mut y)) = places
            .into_iter()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        else {
            return Ok(None);
        };
        for _ in 0..2 {
            x += self.offset(transform, (x, y), (1.0, 0.0))?;
            y += self.offset(transform, (x, y), (0.0, 1.0))?;
        }
        transform.apply(x, y).map(Some)
    }

    /// How far the middle of the dark module at (x, y) is along (dx, dy), in
    /// modules; 0 if what is there does not have the width of a module.
    fn offset(&self, transform: &Homography, (x, y): Point, (dx, dy): Point) -> Result<f64, Error> {
        let mut ends = [0.0; 2];
        for (end, sign) in ends.iter_mut().zip([1.0, -1.0]) {
            while *end < 1.5
                && self.dark_at(transform.apply(x + sign * *end * dx, y + sign * *end * dy)?)
            {
                *end += 0.0625;
            }
        }
        let width = ends[0] + ends[1];
        Ok(if (0.5..=1.75).contains(&width) {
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

    /// The color of each module: the mean of nine points around its center.
    pub fn sample(raster: &Raster, location: &QRLocation) -> Result<Grid<RGB>, Error> {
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
}
