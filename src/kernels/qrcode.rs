use mibri::prelude::*;
use mibri::{Device, Result};

/// Kernels for the modules of QR codes.
pub struct QRCodeKernels;

impl QRCodeKernels {
    /// What [`Self::draw`] takes for a module whose value is known (this for
    /// a light one, one more for a dark one).
    pub const FIXED: u8 = 0;
    /// The same for one with a bit of data, before it is masked.
    pub const DATA: u8 = 2;
    /// The same for one with bit 0 of the format information; the other bits follow.
    pub const FORMAT: u8 = 4;

    /// Whether `mask` inverts the module.
    #[function]
    fn is_inverted(mask: u32, row: u32, column: u32) -> bool {
        let product = row * column;
        let value = match mask {
            0 => (row + column) % 2,
            1 => row % 2,
            2 => column % 3,
            3 => (row + column) % 3,
            4 => (row / 2 + column / 3) % 2,
            5 => product % 2 + product % 3,
            6 => (product % 2 + product % 3) % 2,
            _ => ((row + column) % 2 + product % 3) % 2,
        };
        value == 0
    }

    /// The modules of a symbol with each of the masks `first_mask` and
    /// following, one symbol after another. `formats` has the format information of each.
    #[kernel]
    pub fn draw(contents: &[u8], size: u32, first_mask: u32, formats: &[u32], out: &mut [u8]) {
        let id = Global::id();
        let module = id.y * size + id.x;
        let content = contents[module] as u32;
        let value = if content >= 4 {
            formats[id.z] >> (content - 4) & 1
        } else if content >= 2 {
            let inverted = QRCodeKernels::is_inverted(first_mask + id.z, id.y, id.x);
            (content & 1) ^ if inverted { 1 } else { 0 }
        } else {
            content
        };
        out[id.z * size * size + module] = value as u8;
    }

    /// The penalty for runs and for patterns like those of finder patterns
    /// in each row (`id.x < size`) and column (from there on) of each symbol.
    #[kernel]
    pub fn line_penalties(modules: &[u8], size: u32, out: &mut [u32]) {
        let id = Global::id();
        let first = id.y * size * size;
        let is_row = id.x < size;
        let start = first + if is_row { id.x * size } else { id.x - size };
        let step = if is_row { 1 } else { size };
        let mut score = 0u32;
        let mut last = 2u32;
        let mut run = 0u32;
        // The last 11 modules, of which those before the symbol are light.
        let mut seen = 0u32;
        for i in 0..size + 4 {
            // The light modules beside the pattern may lie in the quiet zone.
            let mut value = 0u32;
            if i < size {
                value = modules[start + i * step] as u32;
                if value == last {
                    run += 1;
                } else {
                    score += if run >= 5 { run - 2 } else { 0 };
                    run = 1;
                    last = value;
                }
            }
            seen = (seen << 1 | value) & 0x7FF;
            score += if i >= 6 && (seen == 0b10111010000 || seen == 0b00001011101) {
                40
            } else {
                0
            };
        }
        score += if run >= 5 { run - 2 } else { 0 };
        out[id.y * size * 2 + id.x] = score;
    }

    /// For each row of each symbol, the penalty for squares of 2 x 2 equal
    /// modules that end in it, and its number of dark modules.
    #[kernel]
    pub fn area_penalties(modules: &[u8], size: u32, out: &mut [UInt2]) {
        let id = Global::id();
        let start = (id.y * size + id.x) * size;
        let mut score = 0u32;
        let mut dark = 0u32;
        let mut left = 3u32;
        for i in 0..size {
            let value = modules[start + i] as u32;
            dark += value;
            // How many of the two in this column are dark; 1 also stands for none above.
            let pair = if id.x > 0 {
                value + modules[start + i - size] as u32
            } else {
                1
            };
            score += if pair != 1 && pair == left { 3 } else { 0 };
            left = if pair == 1 { 3 } else { pair };
        }
        out[id.y * size + id.x] = uint2(score, dark);
    }

    /// The codewords in the modules at `places`, eight for each, with the
    /// highest bit first, and the least confidence of the modules of each.
    #[kernel]
    pub fn codewords(
        modules: &[u8],
        confidence: &[u8],
        size: u32,
        mask: u32,
        places: &[u32],
        out: &mut [u8],
        certainty: &mut [u8],
    ) {
        let i = Global::id().x;
        let mut value = 0u32;
        let mut least = 255u32;
        for bit in 0..8 {
            let place = places[i * 8 + bit];
            let inverted = QRCodeKernels::is_inverted(mask, place / size, place % size);
            value = value << 1 | (modules[place] as u32 ^ if inverted { 1 } else { 0 });
            least = least.min(confidence[place] as u32);
        }
        out[i] = value as u8;
        certainty[i] = least as u8;
    }

    #[allow(dead_code)] // Only the build script calls it.
    pub fn rehearse(device: &Device) -> Result<()> {
        let (bytes, out) = (device.buffer::<u8>(1)?, device.buffer::<u8>(1)?);
        let certainty = device.buffer::<u8>(1)?;
        let (words, scores) = (device.buffer::<u32>(8)?, device.buffer::<u32>(2)?);
        let areas = device.buffer::<UInt2>(1)?;
        device.run(Self::draw(&bytes, 1, 0, &words, &out), [1, 1, 1])?;
        device.run(Self::line_penalties(&bytes, 1, &scores), [2, 1])?;
        device.run(Self::area_penalties(&bytes, 1, &areas), [1, 1])?;
        device.run(
            Self::codewords(&bytes, &bytes, 1, 0, &words, &out, &certainty),
            1,
        )?;
        Ok(())
    }
}
