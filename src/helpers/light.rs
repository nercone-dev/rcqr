use mibri::Buffer;
use mibri::kernel::UInt2;

use crate::error::Error;
use crate::helpers::{Luma, Mirrored, Processor};
use crate::kernels::{BurstKernels, LightKernels};

/// An image with one number per pixel in proportion to the light there, 0 to 65535.
///
/// Lenses blur light, and sensors add noise to it. So both can be undone here, while the values
/// in the files of images are on a curve. Made from a [`Luma`], and turned into one again.
#[derive(Clone, Debug)]
pub struct Light {
    width: usize,
    height: usize,
    data: Buffer<u16>,
}

impl Light {
    pub const MAX: f64 = 65535.0;
    /// Where the light differs by less than this, [`Self::evened`] does not show it any larger.
    pub const MIN_RANGE: u32 = 131;

    /// The share of the full light that an sRGB value of 0 to 255 stands for.
    pub fn of_srgb(value: f64) -> f64 {
        let value = value / 255.0;
        if value <= 0.04045 { value / 12.92 } else { ((value + 0.055) / 1.055).powf(2.4) }
    }

    /// The sRGB value that stands for a share of the full light.
    pub fn to_srgb(light: f64) -> f64 {
        let light = light.clamp(0.0, 1.0);
        255.0 * if light <= 0.0031308 { light * 12.92 } else { 1.055 * light.powf(1.0 / 2.4) - 0.055 }
    }

    /// The number for each sRGB value, on the device.
    pub(super) fn table() -> Result<Buffer<u16>, Error> {
        let table: Vec<u16> = (0..256).map(|value| (Self::of_srgb(f64::from(value)) * Self::MAX).round() as u16).collect();
        Processor::shared()?.upload(&table)
    }

    pub fn from_luma(luma: &Luma) -> Result<Light, Error> {
        let table = Self::table()?;
        let pixels = luma.width() * luma.height();
        let data = luma.buffer()?;
        Self::made(luma.width(), luma.height(), |out| Ok((LightKernels::look_up(data, &table, out), Processor::count(pixels)?)))
    }

    /// The image of this size that a kernel makes.
    fn made(width: usize, height: usize, kernel: impl FnOnce(&Buffer<u16>) -> Result<(mibri::Invocation, u32), Error>) -> Result<Light, Error> {
        let processor = Processor::shared()?;
        let data = processor.buffer(width * height)?;
        let (kernel, count) = kernel(&data)?;
        processor.run(kernel, count)?;
        Ok(Light { width, height, data })
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// The number of each pixel, row by row from the top left.
    pub fn data(&self) -> Result<Vec<u16>, Error> {
        Ok(self.data.read()?)
    }

    /// For each shift (right and down, in pixels), how much this image differs from another one that
    /// shows the same that much further. Nothing is compared within `margin` pixels of the border.
    ///
    /// # Panics
    ///
    /// If the other one has another size, a shift is larger than the margin, or that leaves nothing.
    pub fn differences(&self, other: &Light, margin: usize, shifts: &[(i32, i32)]) -> Result<Vec<u32>, Error> {
        assert!((other.width, other.height) == (self.width, self.height) && margin * 2 < self.width && margin * 2 + 1 < self.height);
        assert!(shifts.iter().all(|(x, y)| x.unsigned_abs().max(y.unsigned_abs()) as usize <= margin));
        if shifts.is_empty() {
            return Ok(Vec::new());
        }
        let processor = Processor::shared()?;
        let out = processor.buffer(shifts.len())?;
        let places: Vec<i32> = shifts.iter().flat_map(|&(x, y)| [x, y]).collect();
        let (width, height) = (Processor::count(self.width)?, Processor::count(self.height)?);
        let kernel = BurstKernels::differences(&self.data, &other.data, width, height, Processor::count(margin)?, &processor.upload(&places)?, &out);
        processor.run(kernel, Processor::count(shifts.len())?)?;
        Ok(out.read()?)
    }

    /// Half as large, with the mean of each four pixels. Fails if nothing would be left.
    pub fn halved(&self) -> Result<Light, Error> {
        let (width, height) = (self.width / 2, self.height / 2);
        if width < 1 || height < 1 {
            return Err(Error::ImageData);
        }
        let row = Processor::count(self.width)?;
        Self::made(width, height, |out| Ok((LightKernels::halve(&self.data, row, out), Processor::count(height)?)))
    }

    /// A little blurred, which takes away most of the noise.
    pub fn softened(&self) -> Result<Light, Error> {
        let (width, height) = (Processor::count(self.width)?, Processor::count(self.height)?);
        Self::made(self.width, self.height, |out| Ok((LightKernels::soften(&self.data, width, height, out), height)))
    }

    /// With details of a few pixels made stronger, which undoes blur. `soft` is this image softened.
    ///
    /// # Panics
    ///
    /// If `soft` has another size.
    pub fn sharpened(&self, soft: &Light) -> Result<Light, Error> {
        assert!((soft.width, soft.height) == (self.width, self.height));
        let softer = soft.softened()?;
        let pixels = Processor::count(self.width * self.height)?;
        Self::made(self.width, self.height, |out| Ok((LightKernels::sharpen(&self.data, &soft.data, &softer.data, out), pixels)))
    }

    /// The image with the same contrast everywhere: from the darkest to the brightest place around,
    /// each pixel has a brightness of 0 to 255. These places are looked for in `base`, which may be
    /// this image or one with less noise.
    ///
    /// # Panics
    ///
    /// If `base` has another size.
    pub fn evened(&self, base: &Light) -> Result<Luma, Error> {
        assert!((base.width, base.height) == (self.width, self.height));
        let processor = Processor::shared()?;
        let tile = LightKernels::TILE as usize;
        let (columns, rows) = (self.width.div_ceil(tile), self.height.div_ceil(tile));
        let (width, height) = (Processor::count(self.width)?, Processor::count(self.height)?);
        let ranges = processor.buffer::<UInt2>(columns * rows)?;
        processor.run(LightKernels::ranges(&base.data, width, height, &ranges), [Processor::count(columns)?, Processor::count(rows)?])?;
        let ranges = ranges.read()?;
        let (mut low, mut factors) = (Vec::with_capacity(ranges.len()), Vec::with_capacity(ranges.len()));
        for row in 0..rows {
            for column in 0..columns {
                let near = (row.max(1) - 1..(row + 2).min(rows))
                    .flat_map(|row| (column.max(1) - 1..(column + 2).min(columns)).map(move |column| row * columns + column));
                let (least, most) = near.fold((u32::MAX, 0), |(least, most), i| (least.min(ranges[i].x), most.max(ranges[i].y)));
                low.push(least);
                factors.push((255 << LightKernels::FRACTION) / (most - least).max(Self::MIN_RANGE));
            }
        }
        let out = processor.buffer::<u8>(self.width * self.height)?;
        let kernel = LightKernels::even(&self.data, &processor.upload(&low)?, &processor.upload(&factors)?, width, height, &out);
        processor.run(kernel, height)?;
        Ok(Luma::from_mirrored(self.width, self.height, Mirrored::from_buffer(out)?))
    }
}
