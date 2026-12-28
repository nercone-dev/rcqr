use mibri::prelude::*;
use mibri::{Device, Result};

/// Kernels for Reed-Solomon codes over GF(256).
///
/// `exp` has the 255 powers of the generator, twice after another, and `log`
/// the exponents of the elements. Blocks lie one after another in `symbols`,
/// where block i has those from `starts[i]` up to `starts[i + 1]`.
pub struct ReedSolomonKernels;

impl ReedSolomonKernels {
    /// The number of nonzero elements of the field.
    pub const ORDER: u32 = 255;
    /// The room for polynomials with which kernels are compiled: enough for
    /// the check symbols of QR codes, and for any number of them.
    pub const ROOMS: [u32; 2] = [32, 256];

    #[function]
    fn multiply(exp: &[u8], log: &[u8], a: u32, b: u32) -> u32 {
        let power = exp[log[a] as u32 + log[b] as u32] as u32;
        if a == 0 || b == 0 { 0 } else { power }
    }

    /// `a / b` for a `b` that is not 0.
    #[function]
    fn divide(exp: &[u8], log: &[u8], a: u32, b: u32) -> u32 {
        let power = exp[log[a] as u32 + 255 - log[b] as u32] as u32;
        if a == 0 { 0 } else { power }
    }

    /// The check symbols of each block. `generator` is the generator
    /// polynomial with the highest power first, without its leading 1.
    #[kernel]
    pub fn encode(
        #[constant] room: u32,
        exp: &[u8],
        log: &[u8],
        generator: &[u8],
        symbols: &[u8],
        starts: &[u32],
        out: &mut [u8],
    ) {
        let block = Global::id().x;
        let checks = generator.len();
        // A ring that begins at `head`, so that nothing has to move.
        let mut rest = [0u32; room];
        let mut head = 0u32;
        for at in starts[block]..starts[block + 1] {
            let factor = symbols[at] as u32 ^ rest[head];
            rest[head] = 0;
            head += 1;
            if head == checks {
                head = 0;
            }
            for i in 0..checks {
                let place = if head + i >= checks {
                    head + i - checks
                } else {
                    head + i
                };
                rest[place] ^= ReedSolomonKernels::multiply(exp, log, generator[i] as u32, factor);
            }
        }
        for i in 0..checks {
            let place = if head + i >= checks {
                head + i - checks
            } else {
                head + i
            };
            out[block * checks + i] = rest[place] as u8;
        }
    }

    /// Corrects blocks whose last `checks` symbols are check symbols.
    ///
    /// Attempt i is for the block `blocks[i]`, and takes its symbols
    /// `erasures[erased[i]..erased[i + 1]]` for unreliable. It corrects
    /// errors as long as twice their number and the erasures are at most
    /// `limits[i]`. The corrected block goes to `out[i * width..]`, and
    /// `successes[i]` becomes 1, or 0 if it cannot be corrected.
    #[kernel]
    pub fn decode(
        #[constant] room: u32,
        exp: &[u8],
        log: &[u8],
        first_root: u32,
        checks: u32,
        width: u32,
        symbols: &[u8],
        starts: &[u32],
        blocks: &[u32],
        erasures: &[u32],
        erased: &[u32],
        limits: &[u32],
        out: &mut [u8],
        successes: &mut [u32],
    ) {
        let attempt = Global::id().x;
        let block = blocks[attempt];
        let start = starts[block];
        let size = starts[block + 1] - start;
        let goal = attempt * width;
        let first = erased[attempt];
        let count = erased[attempt + 1] - first;

        let mut syndromes = [0u32; room];
        let mut any = 0u32;
        for i in 0..checks {
            let root = exp[(first_root + i) % 255] as u32;
            let mut value = 0u32;
            for j in 0..size {
                value =
                    ReedSolomonKernels::multiply(exp, log, value, root) ^ symbols[start + j] as u32;
            }
            syndromes[i] = value;
            any |= value;
        }
        for i in 0..size {
            out[goal + i] = symbols[start + i];
        }
        if any == 0 {
            successes[attempt] = 1;
            return;
        }
        successes[attempt] = 0;
        if count > limits[attempt] {
            return;
        }

        // From here on, polynomials have the lowest power first. The locator
        // starts with the erasures, and the Berlekamp-Massey algorithm goes on from it.
        let mut current = [0u32; room];
        current[0] = 1;
        for e in 0..count {
            let root = exp[size - 1 - erasures[first + e]] as u32;
            for i in (0..e + 1).rev() {
                current[i + 1] ^= ReedSolomonKernels::multiply(exp, log, current[i], root);
            }
        }
        let mut previous = [0u32; room];
        for i in 0..count + 1 {
            previous[i] = current[i];
        }
        // `previous` stands for itself times x to the power of `shift`.
        let mut shift = 0u32;
        let mut length = count;
        for n in count..checks {
            let mut discrepancy = 0u32;
            for i in 0..n + 1 {
                discrepancy ^= ReedSolomonKernels::multiply(exp, log, current[i], syndromes[n - i]);
            }
            shift += 1;
            if discrepancy != 0 {
                let grows = 2 * length <= n + count;
                // From the top, as `previous` is replaced on the way.
                let from = shift;
                for i in (0..checks + 1).rev() {
                    let old = current[i];
                    let below = if i >= from { previous[i - from] } else { 0 };
                    current[i] = old ^ ReedSolomonKernels::multiply(exp, log, discrepancy, below);
                    if grows {
                        previous[i] = ReedSolomonKernels::divide(exp, log, old, discrepancy);
                    }
                }
                if grows {
                    length = n + 1 + count - length;
                    shift = 0;
                }
            }
        }
        let mut degree = 0u32;
        for i in 0..checks + 1 {
            if current[i] != 0 {
                degree = i;
            }
        }
        if degree < count || 2 * (degree - count) + count > limits[attempt] {
            return;
        }

        let mut evaluator = [0u32; room];
        for i in 0..checks {
            let mut sum = 0u32;
            for j in 0..i + 1 {
                sum ^= ReedSolomonKernels::multiply(exp, log, current[j], syndromes[i - j]);
            }
            evaluator[i] = sum;
        }
        let mut found = 0u32;
        for i in 0..size {
            let position = size - 1 - i;
            let inverse = exp[255 - position] as u32;
            let mut value = 0u32;
            let mut slope = 0u32;
            for j in (0..degree + 1).rev() {
                // The derivative keeps the odd powers, each lowered by one.
                slope = ReedSolomonKernels::multiply(exp, log, slope, inverse);
                if j % 2 == 1 {
                    slope ^= current[j];
                }
                value = ReedSolomonKernels::multiply(exp, log, value, inverse) ^ current[j];
            }
            if value == 0 {
                found += 1;
                // Of the power 0 on, `slope` was multiplied once more than the derivative.
                let slope = ReedSolomonKernels::divide(exp, log, slope, inverse);
                if slope == 0 {
                    return;
                }
                let mut error = 0u32;
                for j in (0..checks).rev() {
                    error = ReedSolomonKernels::multiply(exp, log, error, inverse) ^ evaluator[j];
                }
                let error = ReedSolomonKernels::divide(exp, log, error, slope);
                // The factor is X^(1 - first_root), where X = 2^position.
                let power = position + (255 - position) * (first_root % 255);
                let factor = exp[power % 255] as u32;
                let change = ReedSolomonKernels::multiply(exp, log, error, factor);
                out[goal + i] = (symbols[start + i] as u32 ^ change) as u8;
            }
        }
        if found != degree {
            return;
        }
        let mut wrong = 0u32;
        for i in 0..checks {
            let root = exp[(first_root + i) % 255] as u32;
            let mut value = 0u32;
            for j in 0..size {
                value = ReedSolomonKernels::multiply(exp, log, value, root) ^ out[goal + j] as u32;
            }
            wrong |= value;
        }
        if wrong == 0 {
            successes[attempt] = 1;
        }
    }

    #[allow(dead_code)] // Only the build script calls it.
    pub fn rehearse(device: &Device) -> Result<()> {
        let (bytes, out) = (device.buffer::<u8>(1)?, device.buffer::<u8>(1)?);
        let (words, successes) = (device.buffer::<u32>(2)?, device.buffer::<u32>(1)?);
        for room in Self::ROOMS {
            let encode = Self::encode(room, &bytes, &bytes, &bytes, &bytes, &words, &out);
            device.run(encode, 1)?;
            let decode = Self::decode(
                room, &bytes, &bytes, 0, 1, 1, &bytes, &words, &words, &words, &words, &words,
                &out, &successes,
            );
            device.run(decode, 1)?;
        }
        Ok(())
    }
}
