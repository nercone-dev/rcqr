use mibri::kernel::UInt2;
use mibri::prelude::*;
use mibri::{Device, Result};

/// Kernels for images in which numbers are in proportion to light.
///
/// They compute with whole numbers alone, so that every device gives the same results. An
/// invocation does a line of the result, if nothing else is said.
pub struct LightKernels;

impl LightKernels {
    /// The pixels on each side of a tile, for which [`Self::even`] knows the range.
    pub const TILE: u32 = 16;
    /// The fraction bits of the factors of [`Self::even`].
    pub const FRACTION: u32 = 12;
    /// How much of the differences between an image, the same softened, and softened again
    /// [`Self::sharpen`] adds: first the finest details, then those twice as large.
    const DETAILS: [i32; 2] = [4, 12];
    /// What the four pixels around a place a quarter of the way from the second to the third
    /// count there, in 128ths, if a smooth curve goes through all of them (Catmull-Rom).
    const CURVE: [i32; 4] = [-9, 111, 29, -3];

    /// For each pixel, the number in `table` for its brightness.
    #[kernel]
    pub fn look_up(luma: &[u8], table: &[u16], out: &mut [u16]) {
        let i = Grid::id().x;
        out[i] = table[luma[i] as u32];
    }

    /// The mean of each two by two pixels. An odd row or column at the end is left out.
    #[kernel]
    pub fn halve(light: &[u16], width: u32, out: &mut [u16]) {
        let y = Grid::id().x;
        let half = width / 2;
        let (above, below) = (y * 2 * width, (y * 2 + 1) * width);
        for x in 0..half {
            let left = light[above + x * 2] as u32 + light[below + x * 2] as u32;
            let right = light[above + x * 2 + 1] as u32 + light[below + x * 2 + 1] as u32;
            out[y * half + x] = ((left + right + 2) / 4) as u16;
        }
    }

    /// The mean of each pixel and those around it, which count half as much beside it and a
    /// quarter diagonally. Outside the image, its border goes on.
    #[kernel]
    pub fn soften(light: &[u16], width: u32, height: u32, out: &mut [u16]) {
        let y = Grid::id().x;
        let (here, last) = (y * width, width - 1);
        let (above, below) = ((y.max(1) - 1) * width, (y + 1).min(height - 1) * width);
        let column = |x: Expr<u32>| light[above + x] as u32 + light[here + x] as u32 * 2 + light[below + x] as u32;
        for x in 1..last.max(1) {
            out[here + x] = ((column(x - 1) + column(x) * 2 + column(x + 1) + 8) / 16) as u16;
        }
        #[unroll]
        for end in 0..2u32 {
            let x = last * end;
            out[here + x] = ((column(x.max(1) - 1) + column(x) * 2 + column((x + 1).min(last)) + 8) / 16) as u16;
        }
    }

    /// Each pixel with the details that it lost when it was softened once and twice, several
    /// times over. An invocation does one pixel.
    #[kernel]
    pub fn sharpen(light: &[u16], soft: &[u16], softer: &[u16], out: &mut [u16]) {
        let i = Grid::id().x;
        let (a, b, c) = (light[i] as i32, soft[i] as i32, softer[i] as i32);
        let [fine, coarse] = LightKernels::DETAILS;
        out[i] = (b + (a - b) * fine + (b - c) * coarse).clamp(0, 65535) as u16;
    }

    /// The least and the largest number in each tile. An invocation does one tile.
    #[kernel]
    pub fn ranges(light: &[u16], width: u32, height: u32, out: &mut [UInt2]) {
        let id = Grid::id();
        let tile = LightKernels::TILE;
        let (left, top) = (id.x * tile, id.y * tile);
        let (right, bottom) = ((left + tile).min(width), (top + tile).min(height));
        let mut low = 65535u32;
        let mut high = 0u32;
        for y in top..bottom {
            for x in left..right {
                let value = light[y * width + x] as u32;
                low = low.min(value);
                high = high.max(value);
            }
        }
        out[id.y * Grid::size().x + id.x] = Vector2::of(low, high);
    }

    /// The pixels as brightness of 0 to 255: what is above the number of its place in `low`,
    /// times that in `factors`. Both have a number for the center of each tile, and in between
    /// they are interpolated.
    #[kernel]
    pub fn even(light: &[u16], low: &[u32], factors: &[u32], width: u32, height: u32, out: &mut [u8]) {
        let y = Grid::id().x;
        let tile = LightKernels::TILE;
        let whole = tile * 2;
        let (columns, rows) = ((width + tile - 1) / tile, (height + tile - 1) / tile);
        // In half pixels from the center of the first tile.
        let down = (y * 2 + 1).max(tile) - tile;
        let (above, way) = (down / whole, down % whole);
        let below = (above + 1).min(rows - 1);
        let (above, below) = (above * columns, below * columns);
        let between = |a: Expr<u32>, b: Expr<u32>, way: Expr<u32>| (a * (whole - way) + b * way) / whole;
        for part in 0..columns + 1 {
            // From the center of the tile before to that of this one.
            let (first, second) = (part.max(1) - 1, part.min(columns - 1));
            let (low_a, low_b) = (between(low[above + first], low[below + first], way), between(low[above + second], low[below + second], way));
            let (factor_a, factor_b) =
                (between(factors[above + first], factors[below + first], way), between(factors[above + second], factors[below + second], way));
            let from = (part * tile).max(tile / 2) - tile / 2;
            for x in from..(part * tile + tile / 2).min(width) {
                let way = x * 2 + 1 + tile - part * whole;
                let (least, factor) = (between(low_a, low_b, way), between(factor_a, factor_b, way));
                let above = (light[y * width + x] as u32).max(least) - least;
                out[y * width + x] = (above * factor >> LightKernels::FRACTION).min(255) as u8;
            }
        }
    }

    /// The brightness a quarter of a pixel before and after the center of each pixel of a row,
    /// on a smooth curve through the pixels around it.
    #[kernel]
    pub fn double_across(luma: &[u8], width: u32, out: &mut [u8]) {
        let y = Grid::id().x;
        let (from, last) = (y * width, width - 1);
        let [a, b, c, d] = LightKernels::CURVE;
        let at = |x: Expr<u32>| luma[from + x] as i32;
        let both = |p: Expr<i32>, q: Expr<i32>, r: Expr<i32>, s: Expr<i32>, t: Expr<i32>| {
            ((p * d + q * c + r * b + s * a + 64).max(0) / 128, (q * a + r * b + s * c + t * d + 64).max(0) / 128)
        };
        for x in 2..last.max(3) - 1 {
            let (before, after) = both(at(x - 2), at(x - 1), at(x), at(x + 1), at(x + 2));
            out[(from + x) * 2] = before.min(255) as u8;
            out[(from + x) * 2 + 1] = after.min(255) as u8;
        }
        #[unroll]
        for end in 0..4u32 {
            // The first two and the last two.
            let x = if end < 2 { Expr::new(end) } else { last.max(3 - end) - (3 - end) }.min(last);
            let (before, after) = both(at(x.max(2) - 2), at(x.max(1) - 1), at(x), at((x + 1).min(last)), at((x + 2).min(last)));
            out[(from + x) * 2] = before.min(255) as u8;
            out[(from + x) * 2 + 1] = after.min(255) as u8;
        }
    }

    /// The same for columns, of which each line of the result is a part.
    #[kernel]
    pub fn double_down(luma: &[u8], width: u32, height: u32, out: &mut [u8]) {
        let y = Grid::id().x;
        let (row, last) = (y / 2, height - 1);
        let [a, b, c, d] = LightKernels::CURVE;
        // The center of a line is a quarter of a pixel before that of its row, or after it: the
        // same curve, seen from the other side.
        let after = y % 2 == 1;
        let far = if after { row.max(1) - 1 } else { (row + 1).min(last) } * width;
        let near = if after { (row + 1).min(last) } else { row.max(1) - 1 } * width;
        let farther = if after { (row + 2).min(last) } else { row.max(2) - 2 } * width;
        for x in 0..width {
            let sum = luma[far + x] as i32 * a + luma[row * width + x] as i32 * b + luma[near + x] as i32 * c + luma[farther + x] as i32 * d;
            out[y * width + x] = ((sum + 64).max(0) / 128).min(255) as u8;
        }
    }

    #[allow(dead_code)] // Only the build script calls it.
    pub fn rehearse(device: &Device) -> Result<()> {
        let (bytes, more) = (device.buffer::<u8>(4)?, device.buffer::<u8>(4)?);
        let (light, out) = (device.buffer::<u16>(256)?, device.buffer::<u16>(4)?);
        let (ranges, numbers) = (device.buffer::<UInt2>(1)?, device.buffer::<u32>(1)?);
        device.run(Self::look_up(&bytes, &light, &out), 1)?;
        device.run(Self::halve(&light, 2, &out), 1)?;
        device.run(Self::soften(&light, 1, 1, &out), 1)?;
        device.run(Self::sharpen(&light, &light, &light, &out), 1)?;
        device.run(Self::ranges(&light, 1, 1, &ranges), [1, 1])?;
        device.run(Self::even(&light, &numbers, &numbers, 1, 1, &bytes), 1)?;
        device.run(Self::double_across(&bytes, 1, &more), 1)?;
        device.run(Self::double_down(&bytes, 1, 1, &more), 2)?;
        Ok(())
    }
}
