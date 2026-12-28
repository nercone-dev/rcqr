use std::io::Cursor;

use mibri::Buffer;
use mibri::kernel::UInt3;

use crate::error::Error;
use crate::helpers::{Grid, Luma, Mirrored, Processor};
use crate::kernels::RasterKernels;

/// Red, green and blue, 0 to 255 each.
pub type RGB = [u8; 3];

/// The order of the 8-bit samples of a pixel in memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PixelFormat {
    Gray,
    /// Gray and its opacity.
    GrayAlpha,
    RGB,
    /// With the opacity.
    RGBA,
    /// With a fourth sample that means nothing.
    RGBX,
    /// With the opacity.
    BGRA,
    /// With a fourth sample that means nothing.
    BGRX,
}

impl PixelFormat {
    /// The number of samples, and so of bytes, of a pixel.
    pub fn samples(self) -> usize {
        match self {
            PixelFormat::Gray => 1,
            PixelFormat::GrayAlpha => 2,
            PixelFormat::RGB => 3,
            PixelFormat::RGBA | PixelFormat::RGBX | PixelFormat::BGRA | PixelFormat::BGRX => 4,
        }
    }

    /// The places of red, green and blue in a pixel.
    pub fn order(self) -> [u32; 3] {
        match self {
            PixelFormat::Gray | PixelFormat::GrayAlpha => [0, 0, 0],
            PixelFormat::RGB | PixelFormat::RGBA | PixelFormat::RGBX => [0, 1, 2],
            PixelFormat::BGRA | PixelFormat::BGRX => [2, 1, 0],
        }
    }

    /// Whether the last sample is the opacity.
    pub fn has_alpha(self) -> bool {
        matches!(
            self,
            PixelFormat::GrayAlpha | PixelFormat::RGBA | PixelFormat::BGRA
        )
    }
}

/// An image of 8-bit RGB pixels, row by row from the top left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raster {
    width: usize,
    height: usize,
    data: Mirrored<u8>,
}

impl Raster {
    pub const MAX_PIXELS: usize = 1 << 26;
    pub const PNG_SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";

    pub fn new(width: usize, height: usize, data: Vec<u8>) -> Result<Raster, Error> {
        let size = width.checked_mul(height).and_then(|n| n.checked_mul(3));
        if width < 1 || height < 1 || size != Some(data.len()) {
            return Err(Error::ImageData);
        }
        Ok(Raster {
            width,
            height,
            data: Mirrored::new(data),
        })
    }

    /// The image in pixels of any format, whose rows begin `stride` bytes
    /// apart. Pixels that are not opaque are blended with white.
    pub fn from_pixels(
        width: usize,
        height: usize,
        stride: usize,
        format: PixelFormat,
        data: &[u8],
    ) -> Result<Raster, Error> {
        let row = width.checked_mul(format.samples());
        // The last row may end with its last pixel.
        let size = height
            .checked_sub(1)
            .and_then(|rows| rows.checked_mul(stride))
            .and_then(|rows| rows.checked_add(row?));
        let data = match (row, size) {
            (Some(1..), Some(size)) if row <= Some(stride) => data.get(..size),
            _ => None,
        };
        // What follows the image is not needed on the device.
        let data = data.ok_or(Error::ImageData)?;
        let pixels = width.checked_mul(height).ok_or(Error::ImageTooLarge)?;
        let length = pixels.checked_mul(3).ok_or(Error::ImageTooLarge)?;
        // The kernel counts the bytes of both images with 32 bits.
        Processor::count(length.max(data.len()))?;
        let processor = Processor::shared()?;
        let source = processor.upload(data)?;
        let out = processor.buffer(length)?;
        let [red, green, blue] = format.order();
        let kernel = RasterKernels::convert(
            &source,
            Processor::count(stride)?,
            Processor::count(format.samples())?,
            UInt3::new(red, green, blue),
            format.has_alpha(),
            &out,
        );
        processor.run(
            kernel,
            [Processor::count(width)?, Processor::count(height)?],
        )?;
        Ok(Raster {
            width,
            height,
            data: Mirrored::from_buffer(out)?,
        })
    }

    /// An image of the cells of a table, `side` pixels wide each, with a
    /// margin of `margin` pixels around them.
    pub fn from_grid(
        colors: &Grid<RGB>,
        side: usize,
        margin: usize,
        background: RGB,
    ) -> Result<Raster, Error> {
        if side < 1 {
            return Err(Error::ModuleSize);
        }
        let width = margin
            .checked_mul(2)
            .zip(colors.size().checked_mul(side))
            .and_then(|(margins, cells)| margins.checked_add(cells))
            .filter(|n| {
                n.checked_mul(*n)
                    .is_some_and(|pixels| pixels <= Self::MAX_PIXELS)
            })
            .ok_or(Error::ImageTooLarge)?;
        if width < 1 {
            return Err(Error::ImageData);
        }
        let processor = Processor::shared()?;
        let mut table = colors.cells().as_flattened().to_vec();
        table.extend(background);
        let out = processor.buffer(width * width * 3)?;
        let kernel = RasterKernels::paint(
            &processor.upload(&table)?,
            Processor::count(colors.size())?,
            Processor::count(side)?,
            Processor::count(margin)?,
            &out,
        );
        processor.run(kernel, [Processor::count(width)?; 2])?;
        Ok(Raster {
            width,
            height: width,
            data: Mirrored::from_buffer(out)?,
        })
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    /// The samples on the shared [`Processor`].
    pub fn buffer(&self) -> Result<&Buffer<u8>, Error> {
        self.data.buffer()
    }

    /// # Panics
    ///
    /// If the pixel is outside the image.
    pub fn pixel(&self, x: usize, y: usize) -> RGB {
        assert!(x < self.width, "pixel is outside the image");
        let i = (y * self.width + x) * 3;
        [self.data[i], self.data[i + 1], self.data[i + 2]]
    }

    /// Rec. 601 luma of a color, 0 to 255.
    pub fn luma(color: RGB) -> u8 {
        let [r, g, b] = color.map(u32::from);
        // The weights add up to 1000, so the result is at most 255.
        ((299 * r + 587 * g + 114 * b + 500) / 1000) as u8
    }

    /// The luma of every pixel.
    pub fn to_luma(&self) -> Result<Luma, Error> {
        let processor = Processor::shared()?;
        let pixels = self.width * self.height;
        Processor::count(self.data.len())?;
        let out = processor.buffer(pixels)?;
        let kernel = RasterKernels::luma(self.buffer()?, &out);
        processor.run(
            kernel,
            Processor::count(pixels)?.div_ceil(RasterKernels::RUN),
        )?;
        let data = Mirrored::from_buffer(out)?;
        Ok(Luma::from_mirrored(self.width, self.height, data))
    }

    pub fn to_png(&self) -> Result<Vec<u8>, Error> {
        let (width, height) = (u32::try_from(self.width), u32::try_from(self.height));
        let (Ok(width), Ok(height)) = (width, height) else {
            return Err(Error::ImageTooLarge);
        };
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(png::Compression::High);
        encoder
            .write_header()
            .and_then(|mut writer| {
                writer.write_image_data(&self.data)?;
                writer.finish()
            })
            .map_err(|_| Error::ImageTooLarge)?;
        Ok(out)
    }

    /// Reads a PNG image of any color type, bit depth and interlacing (see
    /// [`Self::from_png_within`]).
    pub fn from_png(png: &[u8]) -> Result<Raster, Error> {
        Self::from_png_within(png, Self::MAX_PIXELS)
    }

    /// Reads a PNG image of at most `max_pixels` pixels.
    ///
    /// Transparent pixels are blended with white, and 16-bit samples keep
    /// their upper 8 bits. A larger image is refused before its pixels are
    /// decompressed.
    pub fn from_png_within(png: &[u8], max_pixels: usize) -> Result<Raster, Error> {
        if !png.starts_with(&Self::PNG_SIGNATURE) {
            return Err(Error::NotPNG);
        }
        let limits = png::Limits {
            bytes: max_pixels.saturating_mul(8),
        };
        let mut options = png::DecodeOptions::default();
        // Damage is reported wherever the format lets it be noticed.
        options.set_ignore_checksums(false);
        options.set_skip_ancillary_crc_failures(false);
        let mut decoder = png::Decoder::new_with_options(Cursor::new(png), options);
        // Neither changes the pixels, and both can be compressed to a fraction of their size.
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        decoder.set_limits(limits);
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let header = decoder.read_header_info().map_err(|_| Error::InvalidPNG)?;
        let (width, height) = (header.width as usize, header.height as usize);
        let pixels = width.checked_mul(height).ok_or(Error::ImageTooLarge)?;
        if pixels > max_pixels {
            return Err(Error::ImageTooLarge);
        }
        let mut reader = decoder.read_info().map_err(|_| Error::InvalidPNG)?;
        // The decoder relies on a palette of whole colors, and on no more alpha values than colors.
        let info = reader.info();
        if info.color_type == png::ColorType::Indexed {
            let palette = info.palette.as_ref().map_or(0, |palette| palette.len());
            let alphas = info.trns.as_ref().map_or(0, |alphas| alphas.len());
            if palette % 3 != 0 || alphas > palette / 3 {
                return Err(Error::InvalidPNG);
            }
        }
        let size = reader.output_buffer_size().ok_or(Error::ImageTooLarge)?;
        let mut samples = vec![0; size];
        let info = reader
            .next_frame(&mut samples)
            .map_err(|_| Error::InvalidPNG)?;
        // The end of the image is read too, so that damage there is noticed.
        reader.finish().map_err(|_| Error::InvalidPNG)?;
        samples.truncate(info.buffer_size());
        let format = match info.color_type {
            png::ColorType::Rgb => return Raster::new(width, height, samples),
            png::ColorType::Grayscale => PixelFormat::Gray,
            png::ColorType::GrayscaleAlpha => PixelFormat::GrayAlpha,
            png::ColorType::Rgba => PixelFormat::RGBA,
            // EXPAND turns indexed pixels into RGB or RGBA.
            png::ColorType::Indexed => return Err(Error::InvalidPNG),
        };
        Raster::from_pixels(width, height, width * format.samples(), format, &samples)
    }
}
