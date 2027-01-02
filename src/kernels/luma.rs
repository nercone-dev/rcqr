use mibri::prelude::*;
use mibri::{Device, Result};

/// Kernels for the brightness of images.
pub struct LumaKernels;

impl LumaKernels {
    /// The samples of a pixel, the places of red and blue among them, and whether the last
    /// one is the opacity, for which [`Self::luma`] is compiled. Green is the second one.
    pub const FORMATS: [(u32, u32, u32, bool); 5] = [(3, 0, 2, false), (4, 0, 2, false), (4, 0, 2, true), (4, 2, 0, false), (4, 2, 0, true)];

    /// The Rec. 601 luma of each pixel, rounded to the nearest. Those that are not opaque
    /// are blended with white first.
    #[kernel]
    pub fn luma(#[constant] samples: u32, #[constant] red: u32, #[constant] blue: u32, #[constant] blended: bool, pixels: &[u8], out: &mut [u8]) {
        let i = Grid::id().x;
        let first = i * samples;
        let mut total = 500u32;
        #[unroll]
        for (place, weight) in [(red, 299u32), (1, 587), (blue, 114)] {
            let value = pixels[first + place] as u32;
            let value = if blended {
                let alpha = pixels[first + samples - 1] as u32;
                (value * alpha + (255 - alpha) * 255 + 127) / 255
            } else {
                value
            };
            total += value * weight;
        }
        // The weights add up to 1000, so this is at most 255.
        out[i] = (total / 1000) as u8;
    }

    #[allow(dead_code)] // Only the build script calls it.
    pub fn rehearse(device: &Device) -> Result<()> {
        let (pixels, out) = (device.buffer(4)?, device.buffer(1)?);
        Self::FORMATS.into_iter().try_for_each(|(samples, red, blue, blended)| device.run(Self::luma(samples, red, blue, blended, &pixels, &out), 1))
    }
}
