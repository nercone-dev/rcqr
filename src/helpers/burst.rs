use mibri::Buffer;

use crate::error::Error;
use crate::helpers::{Light, Processor, Raster};
use crate::kernels::BurstKernels;

/// Images of the same scene, one after another, that are added up, as cameras do it in the dark.
///
/// The noise of each is another one, so less of it is left the more there are. Between them the
/// camera moves a little: each image is moved to where it fits the first one best, by whole pixels.
#[derive(Clone, Debug)]
pub struct Burst {
    width: usize,
    height: usize,
    /// The first image made half as large once, twice, ..., in which the others are looked for.
    levels: Vec<Light>,
    /// For each channel of each pixel of the first image, the light of all images there.
    sums: Buffer<u32>,
    /// The number of images that have each pixel.
    counts: Buffer<u8>,
    count: usize,
    /// How much further the last image shows what the first one shows, in pixels.
    shift: (i32, i32),
}

impl Burst {
    /// Further images would be counted wrong.
    pub const MAX_COUNT: usize = 255;
    /// The image is made half as large so often, and as often is the shift made more exact.
    const LEVELS: usize = 5;
    /// How far an image may have moved since the last one, in pixels of the smallest level.
    const REACH: i32 = 2;
    /// The smallest side of a level. In a smaller one there is too little to compare.
    const MIN_SIDE: usize = 32;
    /// The image is made so much brighter at most.
    const MAX_GAIN: u32 = 16;

    /// Begins with an image. Fails if it is too small to tell how the next ones moved.
    pub fn new(raster: &Raster) -> Result<Burst, Error> {
        let processor = Processor::shared()?;
        let (width, height) = (raster.width(), raster.height());
        let levels = Self::levels(raster)?;
        let pixels = width * height;
        let (sums, counts) = (processor.buffer(pixels * 3)?, processor.buffer(pixels)?);
        let mut burst = Burst { width, height, levels, sums, counts, count: 0, shift: (0, 0) };
        burst.put(raster)?;
        Ok(burst)
    }

    pub fn count(&self) -> usize {
        self.count
    }

    /// How much further the last image shows what the first one shows, in pixels to the right and down.
    pub fn shift(&self) -> (i32, i32) {
        self.shift
    }

    fn levels(raster: &Raster) -> Result<Vec<Light>, Error> {
        let mut levels = vec![Light::from_luma(&raster.to_luma()?)?.halved()?];
        while levels.len() < Self::LEVELS {
            match levels.last() {
                Some(last) if last.width().min(last.height()) >= 2 * Self::MIN_SIDE => levels.push(last.halved()?),
                _ => break,
            }
        }
        if levels[0].width().min(levels[0].height()) < Self::MIN_SIDE {
            return Err(Error::ImageData);
        }
        Ok(levels)
    }

    /// Adds the next image, and tells whether it could be: not if it has another size, if it shows
    /// less than half of what the first one shows, or if there are [`Self::MAX_COUNT`].
    pub fn add(&mut self, raster: &Raster) -> Result<bool, Error> {
        if (raster.width(), raster.height()) != (self.width, self.height) || self.count >= Self::MAX_COUNT {
            return Ok(false);
        }
        let levels = Self::levels(raster)?;
        let mut shift = self.shift;
        let last = levels.len() - 1;
        for (number, (first, next)) in self.levels.iter().zip(&levels).enumerate().rev() {
            let scale = 2 << number;
            let reach = if number == last { Self::REACH } else { 1 };
            let middle = (Self::divided(shift.0, scale), Self::divided(shift.1, scale));
            let found = Self::nearest(first, next, middle, reach)?;
            let Some(found) = found else {
                return Ok(false);
            };
            shift = (found.0 * scale, found.1 * scale);
        }
        self.shift = shift;
        self.put(raster)?;
        Ok(true)
    }

    /// Rounded to the nearest.
    fn divided(value: i32, by: i32) -> i32 {
        (value + by / 2).div_euclid(by)
    }

    /// Of the shifts up to `reach` pixels from `middle`, that with which the images differ the
    /// least; `None` if they would have less than half in common.
    fn nearest(first: &Light, next: &Light, middle: (i32, i32), reach: i32) -> Result<Option<(i32, i32)>, Error> {
        let mut shifts: Vec<(i32, i32)> = (-reach..=reach).flat_map(|y| (-reach..=reach).map(move |x| (x, y))).collect();
        // Of equal ones the nearest counts. Where there is nothing to see, all are equal.
        shifts.sort_by_key(|(x, y)| x * x + y * y);
        let shifts: Vec<(i32, i32)> = shifts.into_iter().map(|(x, y)| (middle.0 + x, middle.1 + y)).collect();
        let margin = shifts.iter().map(|(x, y)| x.unsigned_abs().max(y.unsigned_abs())).max().unwrap_or(0) as usize;
        if margin * 4 > first.width().min(first.height()) {
            return Ok(None);
        }
        let differences = first.differences(next, margin, &shifts)?;
        Ok(shifts.into_iter().zip(differences).min_by_key(|(_, difference)| *difference).map(|(shift, _)| shift))
    }

    fn put(&mut self, raster: &Raster) -> Result<(), Error> {
        raster.add_light(&self.sums, &self.counts, self.shift)?;
        self.count += 1;
        Ok(())
    }

    /// The mean of the images, where the first one has its pixels. It is made brighter if it is
    /// dark, as the 256 values of an image would show too little of it otherwise.
    pub fn image(&self) -> Result<Raster<'static>, Error> {
        let processor = Processor::shared()?;
        // By the smallest level, in which single bright pixels do not count.
        let brightest = self.levels[self.levels.len() - 1].data()?.into_iter().max().unwrap_or(0);
        let gain = (256 * 52_000 / u32::from(brightest).max(1)).clamp(256, 256 * Self::MAX_GAIN);
        let table: Vec<u8> = (0..4096).map(|light| Light::to_srgb((f64::from(light) + 0.5) * 16.0 / Light::MAX).round() as u8).collect();
        let values = self.width * self.height * 3;
        let out = processor.buffer::<u8>(values)?;
        let kernel = BurstKernels::mean(&self.sums, &self.counts, gain, &processor.upload(&table)?, &out);
        processor.run(kernel, Processor::count(values)?)?;
        Raster::new(self.width, self.height, out.read()?)
    }
}
