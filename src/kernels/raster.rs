use mibri::prelude::*;
use mibri::{Device, Result};

/// Kernels for images of 8-bit samples.
pub struct RasterKernels;

impl RasterKernels {
    /// The pixels that an invocation of [`Self::luma`] takes.
    pub const RUN: u32 = 4096;

    /// Rec. 601 luma of each RGB pixel, [`Self::RUN`] of them at once.
    #[kernel(workgroup = 1)]
    pub fn luma(pixels: &[u8], out: &mut [u8]) {
        let first = Global::id().x * RasterKernels::RUN;
        let end = (first + RasterKernels::RUN)
            .min(out.len())
            .min(pixels.len() / 3);
        // SAFETY: `end` is at most the number of pixels in either buffer.
        unsafe {
            Language::unchecked(|| {
                for i in first..end {
                    let red = pixels[i * 3] as u32;
                    let green = pixels[i * 3 + 1] as u32;
                    let blue = pixels[i * 3 + 2] as u32;
                    // The weights add up to 1000, so the result is at most 255.
                    out[i] = ((299 * red + 587 * green + 114 * blue + 500) / 1000) as u8;
                }
            });
        }
    }

    /// The RGB pixels of an image whose rows are `stride` bytes apart.
    ///
    /// `order` has the places of red, green and blue in a pixel of `samples`
    /// bytes. If `blended`, the last of them is the opacity over white.
    #[kernel]
    pub fn convert(
        source: &[u8],
        stride: u32,
        samples: u32,
        order: UInt3,
        #[constant] blended: bool,
        out: &mut [u8],
    ) {
        let id = Global::id();
        let from = id.y * stride + id.x * samples;
        let to = (id.y * Global::size().x + id.x) * 3;
        let mut red = source[from + order.x] as u32;
        let mut green = source[from + order.y] as u32;
        let mut blue = source[from + order.z] as u32;
        if blended {
            let alpha = source[from + samples - 1] as u32;
            let white = 255 * (255 - alpha) + 127;
            red = (red * alpha + white) / 255;
            green = (green * alpha + white) / 255;
            blue = (blue * alpha + white) / 255;
        }
        out[to] = red as u8;
        out[to + 1] = green as u8;
        out[to + 2] = blue as u8;
    }

    /// An image of `size` x `size` cells of `side` pixels, with a margin of
    /// `margin` pixels in the last color of `colors`.
    #[kernel]
    pub fn paint(colors: &[u8], size: u32, side: u32, margin: u32, out: &mut [u8]) {
        let id = Global::id();
        let to = (id.y * Global::size().x + id.x) * 3;
        // Left of and above the cells these numbers wrap around, and are too large, too.
        let column = (id.x - margin) / side;
        let row = (id.y - margin) / side;
        let inside = id.x >= margin && id.y >= margin && column < size && row < size;
        let from = if inside {
            row * size + column
        } else {
            size * size
        } * 3;
        out[to] = colors[from];
        out[to + 1] = colors[from + 1];
        out[to + 2] = colors[from + 2];
    }

    #[allow(dead_code)] // Only the build script calls it.
    pub fn rehearse(device: &Device) -> Result<()> {
        let (from, to) = (device.buffer::<u8>(4)?, device.buffer::<u8>(3)?);
        device.run(Self::luma(&from, &to), 1)?;
        for blended in [false, true] {
            let order = UInt3::new(0, 1, 2);
            device.run(Self::convert(&from, 4, 4, order, blended, &to), [1, 1])?;
        }
        device.run(Self::paint(&from, 1, 1, 0, &to), [1, 1])?;
        Ok(())
    }
}
