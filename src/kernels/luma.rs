use mibri::algorithm::{Luma, PixelOrder};
use mibri::{Buffer, Device, Fence, Result};

/// Kernels of [Mibri](mibri::algorithm::Luma) for the brightness of images.
pub struct LumaKernels;

impl LumaKernels {
    /// The orders of samples for which they are compiled, and whether the last sample is the opacity.
    pub const FORMATS: [(PixelOrder, bool); 5] = [
        (PixelOrder::RGB, false),
        (PixelOrder::RGBA, false),
        (PixelOrder::RGBA, true),
        (PixelOrder::BGRA, false),
        (PixelOrder::BGRA, true),
    ];

    /// Starts to compute the luma of some pixels. Those that are not opaque are blended with white.
    pub fn run(
        device: &Device,
        order: PixelOrder,
        blended: bool,
        pixels: &Buffer<u8>,
        out: &Buffer<u8>,
    ) -> Result<Fence> {
        // Of more pixels, Mibri says that they do not fit.
        let count = u32::try_from(out.len()).unwrap_or(u32::MAX);
        let luma = Luma::new(count, 1, order);
        let luma = if blended { luma.over_white() } else { luma };
        let mut commands = device.commands();
        luma.record(&mut commands, pixels, out)?;
        commands.submit()
    }

    #[allow(dead_code)] // Only the build script calls it.
    pub fn rehearse(device: &Device) -> Result<()> {
        for (order, blended) in Self::FORMATS {
            // Some devices take four pixels at once where that is possible.
            for count in [4, 5] {
                let (from, to) = (device.buffer(count * 4)?, device.buffer(count)?);
                let samples = if order == PixelOrder::RGB { 3 } else { 4 };
                let from = from.slice(..count * samples);
                Self::run(device, order, blended, &from, &to)?;
            }
        }
        Ok(())
    }
}
