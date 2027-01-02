use mibri::prelude::*;
use mibri::{Device, Result};

/// Kernels that add up images of the same scene. They compute with whole numbers alone.
pub struct BurstKernels;

impl BurstKernels {
    /// For each of `shifts`, how much an image differs from another one that lies so many pixels
    /// (x and y) further: the sum of the differences in every second row, in 256ths per pixel.
    /// Nothing is compared within `margin` pixels of the border, which no shift may exceed.
    #[kernel]
    pub fn differences(a: &[u16], b: &[u16], width: u32, height: u32, margin: u32, shifts: &[i32], out: &mut [u32]) {
        let i = Grid::id().x;
        let (right, down) = (shifts[i * 2], shifts[i * 2 + 1]);
        let mut total = 0u32;
        for line in 0..(height - 2 * margin) / 2 {
            let y = margin + line * 2;
            let (from, other) = (y * width, ((y as i32 + down) * width as i32 + right) as u32);
            let mut sum = 0u32;
            for x in margin..width - margin {
                sum += (a[from + x] as i32 - b[other + x] as i32).abs() as u32;
            }
            total += sum / (width - 2 * margin);
        }
        out[i] = total;
    }

    /// Adds the light of a row of pixels of `samples` bytes, of which `order` has the places of red,
    /// green and blue, to what is there, for those that are inside. `counts` tells for each pixel
    /// how often that was done.
    #[kernel]
    pub fn add(
        pixels: &[u8],
        table: &[u16],
        samples: u32,
        stride: u32,
        order: &[u32],
        width: u32,
        height: u32,
        right: i32,
        down: i32,
        sums: &mut [u32],
        counts: &mut [u8],
    ) {
        let y = Grid::id().x;
        let from = y as i32 + down;
        if from >= 0 && from < height as i32 {
            let first = (-right).max(0) as u32;
            let end = (width as i32 - right.max(0)).max(0) as u32;
            let row = from as u32 * stride;
            for x in first..end {
                let pixel = row + (x as i32 + right) as u32 * samples;
                let to = (y * width + x) * 3;
                #[unroll]
                for channel in 0..3u32 {
                    sums[to + channel] += table[pixels[pixel + order[channel]] as u32] as u32;
                }
                counts[y * width + x] += 1;
            }
        }
    }

    /// The mean of each channel times `gain` / 256, as its place in `table`, which has the sRGB
    /// value for every 16th light.
    #[kernel]
    pub fn mean(sums: &[u32], counts: &[u8], gain: u32, table: &[u8], out: &mut [u8]) {
        let i = Grid::id().x;
        let light = sums[i] / (counts[i / 3] as u32).max(1);
        out[i] = table[(light * gain / 256).min(65535) / 16];
    }

    #[allow(dead_code)] // Only the build script calls it.
    pub fn rehearse(device: &Device) -> Result<()> {
        let (bytes, counts, out) = (device.buffer::<u8>(4096)?, device.buffer::<u8>(1)?, device.buffer::<u8>(3)?);
        let (light, sums) = (device.buffer::<u16>(256)?, device.buffer::<u32>(3)?);
        let (shifts, order) = (device.buffer::<i32>(2)?, device.buffer::<u32>(3)?);
        device.run(Self::differences(&light, &light, 4, 4, 1, &shifts, &sums), 1)?;
        device.run(Self::add(&bytes, &light, 3, 3, &order, 1, 1, 0, 0, &sums, &counts), 1)?;
        device.run(Self::mean(&sums, &counts, 256, &bytes, &out), 3)?;
        Ok(())
    }
}
