use crate::error::Error;

pub type Point = (f64, f64);

/// A projective map of the plane, held as a 3x3 matrix in row order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Homography {
    pub matrix: [f64; 9],
}

impl Homography {
    /// The map that takes four source points to four target points.
    ///
    /// Fails if three of the points of either side are on a line.
    pub fn from_points(source: &[Point; 4], target: &[Point; 4]) -> Result<Homography, Error> {
        let mut rows = [[0.0; 9]; 8];
        for (i, (&(x, y), &(u, v))) in source.iter().zip(target).enumerate() {
            rows[i * 2] = [x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u];
            rows[i * 2 + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v];
        }
        // Gauss-Jordan elimination; the last column holds the constants.
        for column in 0..8 {
            let mut pivot = column;
            for row in column + 1..8 {
                if rows[row][column].abs() > rows[pivot][column].abs() {
                    pivot = row;
                }
            }
            if rows[pivot][column].is_nan() || rows[pivot][column].abs() < 1e-9 {
                return Err(Error::Homography);
            }
            rows.swap(column, pivot);
            let pivot_row = rows[column];
            for (i, row) in rows.iter_mut().enumerate() {
                if i != column {
                    let factor = row[column] / pivot_row[column];
                    for (value, p) in row.iter_mut().zip(&pivot_row).skip(column) {
                        *value -= factor * p;
                    }
                }
            }
        }
        let mut matrix = [1.0; 9];
        for i in 0..8 {
            matrix[i] = rows[i][8] / rows[i][i];
        }
        Ok(Homography { matrix })
    }

    /// The map that takes (0, 0) to `origin`, and steps of 1 in x and y to
    /// these steps from there.
    pub fn from_axes(origin: Point, right: Point, down: Point) -> Homography {
        Homography { matrix: [right.0, down.0, origin.0, right.1, down.1, origin.1, 0.0, 0.0, 1.0] }
    }

    /// The map that takes (y, x) to where this one takes (x, y).
    pub fn transposed(&self) -> Homography {
        let [a, b, c, d, e, f, g, h, i] = self.matrix;
        Homography { matrix: [b, a, c, e, d, f, h, g, i] }
    }

    /// The map that takes each point this far from where this one takes it.
    pub fn moved(&self, x: f64, y: f64) -> Homography {
        let [a, b, c, d, e, f, g, h, i] = self.matrix;
        Homography { matrix: [a + x * g, b + x * h, c + x * i, d + y * g, e + y * h, f + y * i, g, h, i] }
    }

    /// The map that takes each point this many times as far from the origin as this one.
    pub fn scaled(&self, factor: f64) -> Homography {
        let [a, b, c, d, e, f, g, h, i] = self.matrix;
        Homography { matrix: [a * factor, b * factor, c * factor, d * factor, e * factor, f * factor, g, h, i] }
    }

    /// Maps a point; fails for one that maps to infinity.
    pub fn apply(&self, x: f64, y: f64) -> Result<Point, Error> {
        let m = &self.matrix;
        let w = m[6] * x + m[7] * y + m[8];
        if w.is_nan() || w.abs() < 1e-12 {
            return Err(Error::Infinity);
        }
        Ok(((m[0] * x + m[1] * y + m[2]) / w, (m[3] * x + m[4] * y + m[5]) / w))
    }
}
