//! Local sampling for codes on a bent surface.

use crate::error::Error;
use crate::helpers::{Grid, Homography, Luma, Point, RGB, Raster};

/// A bilinear map through the finder and alignment patterns, with
/// corrections for the edges seen in overlapping strips of the image.
pub(super) struct Warp {
    size: usize,
    affine: Homography,
    dx: f64,
    dy: f64,
}

impl Warp {
    pub(super) fn new(size: usize, affine: Homography, alignment: Point) -> Result<Self, Error> {
        let align = size as f64 - 6.5;
        let (x, y) = affine.apply(align, align)?;
        let area = (align - 3.5).powi(2);
        Ok(Self {
            size,
            affine,
            dx: (alignment.0 - x) / area,
            dy: (alignment.1 - y) / area,
        })
    }

    pub(super) fn project(&self, x: f64, y: f64) -> Result<Point, Error> {
        let (u, v) = self.affine.apply(x, y)?;
        let weight = (x - 3.5) * (y - 3.5);
        Ok((u + self.dx * weight, v + self.dy * weight))
    }

    /// The best path of module boundaries along a strip. Positions are
    /// offsets in eighths of a module. A step may change by up to 3 eighths.
    fn trace(
        &self,
        luma: &Luma,
        inverted: bool,
        vertical: bool,
        mid: usize,
        prior: Option<&[i32]>,
    ) -> Result<Vec<i32>, Error> {
        let start = mid.saturating_sub(2);
        let mut profiles = Vec::new();
        for row in start..(mid + 3).min(self.size) {
            let y = row as f64 + 0.5;
            let mut profile = Vec::with_capacity(self.size * 8 + 33);
            for i in 0..=self.size * 8 + 32 {
                let x = i as f64 / 8.0 - 2.0;
                let (u, v) = if vertical {
                    self.project(y, x)?
                } else {
                    self.project(x, y)?
                };
                profile.push(luma.at(u, v));
            }
            profiles.push(profile);
        }
        let mut scores = [f64::NEG_INFINITY; 25];
        scores[12] = 0.0;
        let mut steps = Vec::with_capacity(self.size + 1);
        for n in 0..=self.size {
            // Near a known pattern, its position is a stronger constraint.
            let align = self.size as f64 - 6.5;
            let anchor = (n < 8 && (mid <= 7 || mid >= self.size - 8))
                || (mid <= 7 && n > self.size - 8)
                || (self.size > 21
                    && (n as f64 - align).abs().max((mid as f64 - align).abs()) <= 2.5);
            let mut best = [f64::NEG_INFINITY; 25];
            let mut previous = [0; 25];
            for k in 0usize..25 {
                let i = 4 + n * 8 + k;
                let mut edge = profiles
                    .iter()
                    .map(|p| (p[i + 2] - p[i - 2]).abs().min(120.0))
                    .sum::<f64>()
                    / profiles.len() as f64;
                // The timing pattern tells which way the brightness changes.
                if mid == 6 && (8..=self.size - 8).contains(&n) {
                    let p = &profiles[6 - start];
                    let change = (p[i - 3] - p[i + 3])
                        * if n.is_multiple_of(2) != inverted {
                            1.0
                        } else {
                            -1.0
                        };
                    edge += 0.3 * change.clamp(-120.0, 120.0);
                }
                let offset = k as i32 - 12;
                edge -= if anchor { 2.0 } else { 0.035 } * f64::from(offset.pow(2));
                if let Some(prior) = prior {
                    edge -= 0.6 * f64::from((offset - prior[n]).pow(2));
                }
                // Prefer even spacing, but allow a crease to compress a row.
                for (j, prior_score) in scores
                    .iter()
                    .enumerate()
                    .take(k + 4)
                    .skip(k.saturating_sub(3))
                {
                    let score = prior_score - 4.0 * (k.abs_diff(j) as f64).powi(2);
                    if score >= best[k] {
                        best[k] = score;
                        previous[k] = j;
                    }
                }
                best[k] += edge;
            }
            steps.push(previous);
            scores = best;
        }
        let mut k = (1..25).fold(0, |best, i| if scores[i] > scores[best] { i } else { best });
        let mut path = vec![0; steps.len()];
        for (value, previous) in path.iter_mut().zip(steps).rev() {
            *value = k as i32 - 12;
            k = previous[k];
        }
        Ok(path)
    }

    fn offsets(&self, luma: &Luma, inverted: bool, vertical: bool) -> Result<Vec<Vec<f64>>, Error> {
        // Start on the timing pattern. Each strip guides its neighbors.
        let mut paths = vec![self.trace(luma, inverted, vertical, 6, None)?];
        for mid in (10..self.size).step_by(4) {
            paths.push(self.trace(
                luma,
                inverted,
                vertical,
                mid,
                paths.last().map(Vec::as_slice),
            )?);
        }
        paths.insert(0, self.trace(luma, inverted, vertical, 2, Some(&paths[0]))?);
        Ok(paths
            .iter()
            .map(|path| {
                path.windows(2)
                    .map(|w| f64::from(w[0] + w[1]) / 16.0)
                    .collect()
            })
            .collect())
    }

    fn offset(offsets: &[Vec<f64>], x: usize, y: usize) -> f64 {
        let strip = (y.saturating_sub(2) as f64 / 4.0).min((offsets.len() - 1) as f64);
        let a = offsets[strip.floor() as usize][x];
        let b = offsets[strip.ceil() as usize][x];
        a + (b - a) * strip.fract()
    }

    pub(super) fn sample(
        &self,
        raster: &Raster,
        luma: &Luma,
        inverted: bool,
    ) -> Result<Grid<RGB>, Error> {
        let across = self.offsets(luma, inverted, false)?;
        let down = self.offsets(luma, inverted, true)?;
        let mut colors = Grid::new(self.size, [0; 3]);
        for y in 0..self.size {
            for x in 0..self.size {
                let (u, v) = self.project(
                    x as f64 + 0.5 + Self::offset(&across, x, y),
                    y as f64 + 0.5 + Self::offset(&down, y, x),
                )?;
                colors[(y, x)] = raster.pixel(
                    (u as usize).min(raster.width() - 1),
                    (v as usize).min(raster.height() - 1),
                );
            }
        }
        Ok(colors)
    }
}
