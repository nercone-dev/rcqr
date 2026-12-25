use crate::error::Error;

/// Reed-Solomon codes over GF(256), correcting errors and erasures.
///
/// The field is defined by its primitive polynomial, in which 2 must be a
/// generator. The roots of a code with k check symbols are 2^first_root,
/// ..., 2^(first_root + k - 1). Symbols are given with the highest power
/// first, so the check symbols are at the end.
#[derive(Clone, Debug)]
pub struct ReedSolomon {
    exp: [u8; Self::ORDER],
    log: [u8; 256],
    first_root: usize,
}

impl ReedSolomon {
    pub const ORDER: usize = 255;

    /// # Panics
    ///
    /// Unless `polynomial` is primitive and of degree 8. In a constant, such
    /// as [`crate::helpers::QRCode::REED_SOLOMON`], the check runs at
    /// compile time.
    pub const fn new(polynomial: u16, first_root: usize) -> ReedSolomon {
        let mut exp = [0u8; Self::ORDER];
        let mut log = [0u8; 256];
        let mut value: u16 = 1;
        let mut i = 0;
        while i < Self::ORDER {
            assert!(value > 0 && value < 256 && (i == 0 || value != 1));
            exp[i] = value as u8;
            log[value as usize] = i as u8;
            value <<= 1;
            if value & 0x100 != 0 {
                value ^= polynomial;
            }
            i += 1;
        }
        assert!(value == 1);
        ReedSolomon {
            exp,
            log,
            first_root,
        }
    }

    pub fn multiply(&self, a: u8, b: u8) -> u8 {
        if a == 0 || b == 0 {
            return 0;
        }
        self.power(usize::from(self.log[usize::from(a)]) + usize::from(self.log[usize::from(b)]))
    }

    /// # Panics
    ///
    /// If `b` is 0.
    pub fn divide(&self, a: u8, b: u8) -> u8 {
        assert!(b != 0, "division by zero in GF(256)");
        if a == 0 {
            return 0;
        }
        self.power(
            usize::from(self.log[usize::from(a)]) + Self::ORDER
                - usize::from(self.log[usize::from(b)]),
        )
    }

    /// 2 to the power of `exponent`.
    pub fn power(&self, exponent: usize) -> u8 {
        self.exp[exponent % Self::ORDER]
    }

    /// The value at `x` of a polynomial given with the highest power first.
    pub fn evaluate<'a>(&self, polynomial: impl IntoIterator<Item = &'a u8>, x: u8) -> u8 {
        polynomial
            .into_iter()
            .fold(0, |value, &c| self.multiply(value, x) ^ c)
    }

    pub fn product(&self, a: &[u8], b: &[u8]) -> Vec<u8> {
        let mut out = vec![0; (a.len() + b.len()).saturating_sub(1)];
        for (i, &x) in a.iter().enumerate() {
            for (j, &y) in b.iter().enumerate() {
                out[i + j] ^= self.multiply(x, y);
            }
        }
        out
    }

    /// The generator polynomial for `checks` check symbols, highest power first.
    pub fn generator(&self, checks: usize) -> Vec<u8> {
        (0..checks).fold(vec![1], |out, i| {
            self.product(&out, &[1, self.power(self.first_root + i)])
        })
    }

    /// The check symbols for `data`.
    pub fn encode(&self, data: &[u8], checks: usize) -> Result<Vec<u8>, Error> {
        if data
            .len()
            .checked_add(checks)
            .is_none_or(|n| n > Self::ORDER)
        {
            return Err(Error::BlockLength);
        }
        let mut remainder = vec![0; checks];
        if checks == 0 {
            return Ok(remainder);
        }
        let generator = self.generator(checks);
        for &symbol in data {
            let factor = symbol ^ remainder[0];
            remainder.rotate_left(1);
            remainder[checks - 1] = 0;
            for (r, &g) in remainder.iter_mut().zip(&generator[1..]) {
                *r ^= self.multiply(g, factor);
            }
        }
        Ok(remainder)
    }

    pub fn syndromes(&self, block: &[u8], checks: usize) -> Vec<u8> {
        (0..checks)
            .map(|i| self.evaluate(block, self.power(self.first_root + i)))
            .collect()
    }

    /// Corrects `block` in place; its last `checks` symbols are check symbols.
    ///
    /// `erasures` are the indexes of symbols known to be unreliable. Up to t
    /// errors at unknown places are corrected as long as
    /// `2 * t + erasures.len() <= checks - reserve`; the reserved check
    /// symbols only detect. Returns the indexes of the symbols that changed.
    /// If the block cannot be corrected, it is left as it was.
    pub fn decode(
        &self,
        block: &mut [u8],
        checks: usize,
        erasures: &[usize],
        reserve: usize,
    ) -> Result<Vec<usize>, Error> {
        let size = block.len();
        if checks > size || size > Self::ORDER {
            return Err(Error::BlockLength);
        }
        for (i, position) in erasures.iter().enumerate() {
            if *position >= size || erasures[..i].contains(position) {
                return Err(Error::ErasurePosition);
            }
        }
        let syndromes = self.syndromes(block, checks);
        if syndromes.iter().all(|&s| s == 0) {
            return Ok(Vec::new());
        }
        let budget = checks
            .checked_sub(reserve)
            .and_then(|n| n.checked_sub(erasures.len()))
            .ok_or(Error::TooManyErrors)?;

        // From here on, polynomials have the lowest power first.
        let locator = erasures.iter().fold(vec![1], |out, &i| {
            self.product(&out, &[1, self.power(size - 1 - i)])
        });
        let locator = self.berlekamp_massey(&syndromes, locator, erasures.len());
        let degree = locator.len() - 1;
        if degree < erasures.len() || 2 * (degree - erasures.len()) > budget {
            return Err(Error::TooManyErrors);
        }

        let mut evaluator = self.product(&syndromes, &locator);
        evaluator.truncate(checks);
        let derivative: Vec<u8> = locator[1..]
            .iter()
            .enumerate()
            .map(|(i, &c)| if i % 2 == 0 { c } else { 0 })
            .collect();
        let mut out = block.to_vec();
        let mut found = 0;
        for (i, symbol) in out.iter_mut().enumerate() {
            let position = size - 1 - i;
            // size <= ORDER, so position < ORDER.
            let inverse = self.power(Self::ORDER - position);
            if self.evaluate(locator.iter().rev(), inverse) != 0 {
                continue;
            }
            found += 1;
            let slope = self.evaluate(derivative.iter().rev(), inverse);
            if slope == 0 {
                return Err(Error::TooManyErrors);
            }
            let value = self.divide(self.evaluate(evaluator.iter().rev(), inverse), slope);
            // The factor is X^(1 - first_root), where X = 2^position.
            let shift = position + (Self::ORDER - position) * (self.first_root % Self::ORDER);
            *symbol ^= self.multiply(value, self.power(shift));
        }
        if found != degree || self.syndromes(&out, checks).iter().any(|&s| s != 0) {
            return Err(Error::TooManyErrors);
        }
        let changed = (0..size).filter(|&i| out[i] != block[i]).collect();
        block.copy_from_slice(&out);
        Ok(changed)
    }

    /// The shortest locator polynomial (lowest power first) that extends
    /// `locator`, the locator of `erasures` erasures, and generates `syndromes`.
    pub fn berlekamp_massey(&self, syndromes: &[u8], locator: Vec<u8>, erasures: usize) -> Vec<u8> {
        let mut previous = locator.clone();
        let mut current = locator;
        let mut length = erasures;
        for n in erasures..syndromes.len() {
            let discrepancy = current
                .iter()
                .take(n + 1)
                .enumerate()
                .fold(0, |sum, (i, &c)| sum ^ self.multiply(c, syndromes[n - i]));
            previous.insert(0, 0);
            if discrepancy == 0 {
                continue;
            }
            let mut updated = current.clone();
            updated.resize(current.len().max(previous.len()), 0);
            for (u, &p) in updated.iter_mut().zip(&previous) {
                *u ^= self.multiply(discrepancy, p);
            }
            if 2 * length <= n + erasures {
                length = n + 1 + erasures - length;
                previous = current
                    .iter()
                    .map(|&c| self.divide(c, discrepancy))
                    .collect();
            }
            current = updated;
        }
        while current.len() > 1 && current.last() == Some(&0) {
            current.pop();
        }
        current
    }
}
