use mibri::Buffer;

use crate::error::Error;
use crate::helpers::Processor;
use crate::kernels::ReedSolomonKernels;

/// One try at correcting a block (see [`ReedSolomon::decode`]).
#[derive(Clone, Copy, Debug)]
pub struct RSAttempt<'a> {
    pub block: &'a [u8],
    pub erasures: &'a [usize],
    pub reserve: usize,
}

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
    /// The number of nonzero elements of the field.
    pub const ORDER: usize = ReedSolomonKernels::ORDER as usize;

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

    /// 2 to the power of `exponent`.
    pub fn power(&self, exponent: usize) -> u8 {
        self.exp[exponent % Self::ORDER]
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

    /// The room for the polynomials of a code, of those that kernels are compiled for.
    fn room(checks: usize) -> u32 {
        let fits = |room: &u32| checks < *room as usize;
        let [small, large] = ReedSolomonKernels::ROOMS;
        if fits(&small) { small } else { large }
    }

    /// The tables of the field on the device: the powers, twice after
    /// another so that sums of two exponents fit, and the exponents.
    fn tables(&self, processor: &Processor) -> Result<[Buffer<u8>; 2], Error> {
        Ok([
            processor.upload(&[self.exp, self.exp].concat())?,
            processor.upload(&self.log)?,
        ])
    }

    /// Blocks one after another, and where each begins, with the end of the last.
    fn join<'a>(blocks: impl IntoIterator<Item = &'a [u8]>) -> Result<(Vec<u8>, Vec<u32>), Error> {
        let mut symbols = Vec::new();
        let mut starts = vec![0];
        for block in blocks {
            symbols.extend_from_slice(block);
            starts.push(Processor::count(symbols.len())?);
        }
        // Memory of the device has at least one element.
        if symbols.is_empty() {
            symbols.push(0);
        }
        Ok((symbols, starts))
    }

    /// The check symbols for `data`.
    pub fn encode(&self, data: &[u8], checks: usize) -> Result<Vec<u8>, Error> {
        let mut blocks = self.encode_all(&[data], checks)?;
        Ok(blocks.pop().unwrap_or_default())
    }

    /// The check symbols for each block of data.
    pub fn encode_all(&self, blocks: &[&[u8]], checks: usize) -> Result<Vec<Vec<u8>>, Error> {
        let fits = |block: &&[u8]| {
            let size = block.len().checked_add(checks);
            size.is_some_and(|n| n <= Self::ORDER)
        };
        if !blocks.iter().all(fits) {
            return Err(Error::BlockLength);
        }
        if checks == 0 || blocks.is_empty() {
            return Ok(vec![Vec::new(); blocks.len()]);
        }
        let processor = Processor::shared()?;
        let [exp, log] = self.tables(processor)?;
        let (symbols, starts) = Self::join(blocks.iter().copied())?;
        let out = processor.buffer(blocks.len() * checks)?;
        let kernel = ReedSolomonKernels::encode(
            Self::room(checks),
            &exp,
            &log,
            &processor.upload(&self.generator(checks)[1..])?,
            &processor.upload(&symbols)?,
            &processor.upload(&starts)?,
            &out,
        );
        processor.run(kernel, Processor::count(blocks.len())?)?;
        Ok(out.read()?.chunks(checks).map(<[u8]>::to_vec).collect())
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
        let attempt = RSAttempt {
            block,
            erasures,
            reserve,
        };
        let corrected = self.decode_all(&[attempt], checks)?.pop().flatten();
        let corrected = corrected.ok_or(Error::TooManyErrors)?;
        let changed = (0..block.len())
            .filter(|&i| corrected[i] != block[i])
            .collect();
        block.copy_from_slice(&corrected);
        Ok(changed)
    }

    /// The corrected block of each attempt, as [`Self::decode`] does it, or
    /// `None` if it cannot be corrected that way.
    ///
    /// Attempts for the same block may share its memory, which makes them cheaper.
    pub fn decode_all(
        &self,
        attempts: &[RSAttempt],
        checks: usize,
    ) -> Result<Vec<Option<Vec<u8>>>, Error> {
        let mut blocks: Vec<&[u8]> = Vec::new();
        let mut numbers = Vec::with_capacity(attempts.len());
        let mut erasures = Vec::new();
        let mut erased = vec![0];
        let mut limits = Vec::with_capacity(attempts.len());
        for attempt in attempts {
            let size = attempt.block.len();
            if checks > size || size > Self::ORDER {
                return Err(Error::BlockLength);
            }
            for (i, position) in attempt.erasures.iter().enumerate() {
                if *position >= size || attempt.erasures[..i].contains(position) {
                    return Err(Error::ErasurePosition);
                }
                // The position is below 255.
                erasures.push(*position as u32);
            }
            erased.push(Processor::count(erasures.len())?);
            // Without check symbols to spare, only blocks that are right pass: a
            // locator without errors does not explain any.
            limits.push(checks.saturating_sub(attempt.reserve) as u32);
            let known = blocks
                .last()
                .is_some_and(|last| std::ptr::eq(*last, attempt.block));
            if !known {
                blocks.push(attempt.block);
            }
            numbers.push(Processor::count(blocks.len() - 1)?);
        }
        let Some(width) = blocks.iter().map(|block| block.len()).max() else {
            return Ok(Vec::new());
        };
        if checks == 0 {
            return Ok(attempts.iter().map(|a| Some(a.block.to_vec())).collect());
        }
        if erasures.is_empty() {
            erasures.push(0);
        }
        let processor = Processor::shared()?;
        let [exp, log] = self.tables(processor)?;
        let (symbols, starts) = Self::join(blocks)?;
        let out = processor.buffer(attempts.len() * width)?;
        let successes = processor.buffer(attempts.len())?;
        let kernel = ReedSolomonKernels::decode(
            Self::room(checks),
            &exp,
            &log,
            Processor::count(self.first_root % Self::ORDER)?,
            Processor::count(checks)?,
            Processor::count(width)?,
            &processor.upload(&symbols)?,
            &processor.upload(&starts)?,
            &processor.upload(&numbers)?,
            &processor.upload(&erasures)?,
            &processor.upload(&erased)?,
            &processor.upload(&limits)?,
            &out,
            &successes,
        );
        processor.run(kernel, Processor::count(attempts.len())?)?;
        let (out, successes) = (out.read()?, successes.read()?);
        let results = attempts.iter().zip(successes).zip(out.chunks(width));
        Ok(results
            .map(|((attempt, success), corrected)| {
                (success == 1).then(|| corrected[..attempt.block.len()].to_vec())
            })
            .collect())
    }
}
