use crate::error::Error;
use crate::helpers::{Mirrored, Processor};
use crate::kernels::LightKernels;
use mibri::Buffer;

/// The brightness of an image: one value of 0 to 255 per pixel, row by row
/// from the top left. Made by [`crate::helpers::Raster::to_luma`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Luma {
    width: usize,
    height: usize,
    data: Mirrored<u8>,
}

impl Luma {
    /// # Panics
    ///
    /// Unless there is at least one pixel and `data` has one value for each.
    pub fn new(width: usize, height: usize, data: Vec<u8>) -> Luma {
        Self::from_mirrored(width, height, Mirrored::new(data))
    }

    /// The same as [`Self::new`], for data that may be on the device already.
    ///
    /// # Panics
    ///
    /// As [`Self::new`] does.
    pub fn from_mirrored(width: usize, height: usize, data: Mirrored<u8>) -> Luma {
        assert!(!data.is_empty() && width.checked_mul(height) == Some(data.len()));
        Luma { width, height, data }
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// The value of each pixel.
    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// The values on the shared [`crate::helpers::Processor`].
    pub fn buffer(&self) -> Result<&Buffer<u8>, Error> {
        self.data.buffer()
    }

    /// The same image with twice as many pixels in each direction, on smooth curves through those
    /// here. This one is freed on the way, as both can be large.
    pub fn doubled(self) -> Result<Luma, Error> {
        let processor = Processor::shared()?;
        let (wide, high) = (self.width * 2, self.height * 2);
        let (width, height) = (Processor::count(self.width)?, Processor::count(self.height)?);
        let across = processor.buffer::<u8>(wide * self.height)?;
        processor.run(LightKernels::double_across(self.buffer()?, width, &across), height)?;
        drop(self);
        let out = processor.buffer::<u8>(wide * high)?;
        processor.run(LightKernels::double_down(&across, Processor::count(wide)?, height, &out), Processor::count(high)?)?;
        drop(across);
        Ok(Luma::from_mirrored(wide, high, Mirrored::from_buffer(out)?))
    }

    /// # Panics
    ///
    /// If the row is outside the image.
    pub fn row(&self, y: usize) -> &[u8] {
        &self.data[y * self.width..(y + 1) * self.width]
    }

    /// The value between the centers of the pixels around a point, in
    /// proportion to how near they are. Pixel (0, 0) covers the points from
    /// (0, 0) to (1, 1); outside the image, its border goes on.
    pub fn at(&self, x: f64, y: f64) -> f64 {
        // A float that does not fit is cut off at the ends of the range.
        let split = |value: f64, size: usize| {
            let value = (value - 0.5).clamp(0.0, (size - 1) as f64);
            let whole = value as usize;
            (whole, (whole + 1).min(size - 1), value - whole as f64)
        };
        let (left, right, dx) = split(x, self.width);
        let (top, bottom, dy) = split(y, self.height);
        let between = |row: &[u8]| {
            let (a, b) = (f64::from(row[left]), f64::from(row[right]));
            a + (b - a) * dx
        };
        let (a, b) = (between(self.row(top)), between(self.row(bottom)));
        a + (b - a) * dy
    }
}
