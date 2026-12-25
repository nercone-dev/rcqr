use crate::error::Error;

/// A systematic binary cyclic code of short length: `data_bits` bits of data
/// followed by the remainder of their division by `generator`.
///
/// XORing `mask` into every codeword is part of the code, as QR Code does
/// with its format information. Decoding compares against every codeword, so
/// it is meant for codes with few data bits.
#[derive(Clone, Copy, Debug)]
pub struct BCH {
    generator: u32,
    data_bits: u32,
    mask: u32,
}

impl BCH {
    /// # Panics
    ///
    /// Unless there are 1 to 16 data bits and codewords fit in 32 bits.
    pub const fn new(generator: u32, data_bits: u32, mask: u32) -> BCH {
        assert!(generator > 0 && data_bits > 0 && data_bits <= 16);
        assert!(data_bits + generator.ilog2() <= 32);
        BCH {
            generator,
            data_bits,
            mask,
        }
    }

    pub const fn check_bits(&self) -> u32 {
        self.generator.ilog2()
    }

    /// The number of bits of a codeword.
    pub const fn bits(&self) -> u32 {
        self.data_bits + self.check_bits()
    }

    pub fn encode(&self, data: u32) -> Result<u32, Error> {
        if data >> self.data_bits != 0 {
            return Err(Error::BitWidth);
        }
        Ok(self.codeword(data))
    }

    fn codeword(&self, data: u32) -> u32 {
        let mut remainder = data << self.check_bits();
        for shift in (0..self.data_bits).rev() {
            if remainder >> (shift + self.check_bits()) & 1 == 1 {
                remainder ^= self.generator << shift;
            }
        }
        (data << self.check_bits() | remainder) ^ self.mask
    }

    /// Every codeword, in the order of its data.
    pub fn codewords(&self) -> impl Iterator<Item = u32> + '_ {
        (0..1 << self.data_bits).map(|data| self.codeword(data))
    }

    /// The smallest number of bits in which two codewords differ.
    pub fn distance(&self) -> u32 {
        self.codewords()
            .skip(1)
            .map(|word| (word ^ self.mask).count_ones())
            .min()
            .unwrap_or(0)
    }

    /// The data of a codeword received as one or more copies.
    ///
    /// Each copy is `(word, erased)`, where the set bits of `erased` mark the
    /// bits of `word` that were not received. Returns `None` unless
    /// `2 * errors + erasures`, over all copies, is below the distance of the
    /// repeated code, which makes the answer unique.
    pub fn decode(&self, copies: &[(u32, u32)]) -> Option<u32> {
        let erasures: u32 = copies.iter().map(|(_, erased)| erased.count_ones()).sum();
        let limit = self.distance() * copies.len() as u32;
        self.codewords().zip(0..).find_map(|(codeword, data)| {
            let errors: u32 = copies
                .iter()
                .map(|(word, erased)| ((word ^ codeword) & !erased).count_ones())
                .sum();
            (2 * errors + erasures < limit).then_some(data)
        })
    }
}
