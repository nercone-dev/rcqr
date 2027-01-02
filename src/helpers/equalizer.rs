/// A weighted sum of inputs that comes as near as possible to what is known for some cases.
///
/// Where several sources are mixed in each input, as in a blurred image, it takes them apart as
/// far as the noise in the inputs allows, whatever mixed them.
#[derive(Clone, Debug, PartialEq)]
pub struct Equalizer {
    weights: Vec<f64>,
}

impl Equalizer {
    pub fn new(weights: Vec<f64>) -> Equalizer {
        Equalizer { weights }
    }

    /// What each input counts.
    pub fn weights(&self) -> &[f64] {
        &self.weights
    }

    /// The sum for these inputs, of which there has to be one for each weight.
    pub fn apply(&self, inputs: &[f64]) -> f64 {
        self.weights.iter().zip(inputs).map(|(weight, input)| weight * input).sum()
    }
}

/// The cases from which an [`Equalizer`] is made, added up.
#[derive(Clone, Debug, PartialEq)]
pub struct EqualizerCases {
    inputs: usize,
    /// For each input, its products with all inputs and then with the result. Those with the
    /// inputs before it are left out, as they are there already.
    products: Vec<f64>,
}

impl EqualizerCases {
    /// No cases yet, of this many inputs each.
    pub fn new(inputs: usize) -> EqualizerCases {
        EqualizerCases { inputs, products: vec![0.0; inputs * (inputs + 1)] }
    }

    /// Adds a case in which these inputs should give this result, and which counts `weight` times.
    ///
    /// # Panics
    ///
    /// Unless there are as many inputs as [`Self::new`] was told.
    pub fn add(&mut self, inputs: &[f64], result: f64, weight: f64) {
        assert!(inputs.len() == self.inputs);
        for (number, row) in self.products.chunks_exact_mut(self.inputs + 1).enumerate() {
            let scale = inputs[number] * weight;
            for (sum, input) in row[number..].iter_mut().zip(&inputs[number..]) {
                *sum += scale * input;
            }
            row[self.inputs] += scale * result;
        }
    }

    /// The weights with the least squared error, where their own squares count as `ridge` such
    /// errors. A larger ridge keeps them small if there are few cases. `None` if the cases do
    /// not tell them, which a ridge above 0 excludes.
    pub fn solve(&self, ridge: f64) -> Option<Equalizer> {
        let (inputs, width) = (self.inputs, self.inputs + 1);
        let mut rows = self.products.clone();
        for i in 0..inputs {
            rows[i * width + i] += ridge;
        }
        // The matrix is symmetric and positive, so no rows have to change places, and what is
        // before the diagonal is known without it.
        for column in 0..inputs {
            let (above, below) = rows.split_at_mut((column + 1) * width);
            let pivot_row = &above[column * width..];
            let pivot = pivot_row[column];
            if pivot.is_nan() || pivot <= 1e-12 {
                return None;
            }
            for (i, row) in (column + 1..).zip(below.chunks_exact_mut(width)) {
                let factor = pivot_row[i] / pivot;
                for (value, pivot) in row[i..].iter_mut().zip(&pivot_row[i..]) {
                    *value -= factor * pivot;
                }
            }
        }
        let mut weights = vec![0.0; inputs];
        for i in (0..inputs).rev() {
            let row = &rows[i * width..(i + 1) * width];
            let known: f64 = row[i + 1..inputs].iter().zip(&weights[i + 1..]).map(|(value, weight)| value * weight).sum();
            weights[i] = (row[inputs] - known) / row[i];
        }
        Some(Equalizer { weights })
    }
}
