use std::io::Cursor;
use std::sync::OnceLock;

use mibri::algorithm::PixelOrder;
use mibri::{Fence, MemoryLocation};

use crate::error::Error;
use crate::helpers::{Grid, Luma, Mirrored, Processor};
use crate::kernels::LumaKernels;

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
    pub fn order(self) -> [usize; 3] {
        match self {
            PixelFormat::Gray | PixelFormat::GrayAlpha => [0, 0, 0],
            PixelFormat::RGB | PixelFormat::RGBA | PixelFormat::RGBX => [0, 1, 2],
            PixelFormat::BGRA | PixelFormat::BGRX => [2, 1, 0],
        }
    }

    /// The color of a pixel, blended with white if it is not opaque.
    ///
    /// # Panics
    ///
    /// If it has fewer than [`Self::samples`].
    pub fn color(self, pixel: &[u8]) -> RGB {
        let color = self.order().map(|place| pixel[place]);
        if !self.has_alpha() {
            return color;
        }
        let alpha = u32::from(pixel[self.samples() - 1]);
        // Rounded to the nearest; at most 255.
        color.map(|value| ((u32::from(value) * alpha + 255 * (255 - alpha) + 127) / 255) as u8)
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
#[derive(Clone, Debug)]
pub struct Raster {
    width: usize,
    height: usize,
    format: PixelFormat,
    /// The pixels in this format, without bytes between rows.
    source: Vec<u8>,
    /// The same as RGB, once somebody asks for it.
    data: OnceLock<Vec<u8>>,
}

impl Raster {
    pub const MAX_PIXELS: usize = 1 << 26;
    pub const PNG_SIGNATURE: [u8; 8] = *b"\x89PNG\r\n\x1a\n";
    /// The pixels whose luma is computed at once. No more of them have to be on the device.
    const BAND: usize = 1 << 19;

    pub fn new(width: usize, height: usize, data: Vec<u8>) -> Result<Raster, Error> {
        Self::from_packed(width, height, PixelFormat::RGB, data)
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
        let (Some(row @ 1..), Some(size)) = (row, size) else {
            return Err(Error::ImageData);
        };
        let data = data.get(..size).filter(|_| row <= stride);
        let data = data.ok_or(Error::ImageData)?;
        let source = if row == stride {
            data.to_vec()
        } else {
            let mut source = Vec::with_capacity(row * height);
            for line in data.chunks(stride) {
                source.extend_from_slice(&line[..row]);
            }
            source
        };
        Self::from_packed(width, height, format, source)
    }

    /// The image in pixels of any format without bytes between rows.
    fn from_packed(
        width: usize,
        height: usize,
        format: PixelFormat,
        source: Vec<u8>,
    ) -> Result<Raster, Error> {
        let size = width
            .checked_mul(height)
            .and_then(|n| n.checked_mul(format.samples()));
        if width < 1 || height < 1 || size != Some(source.len()) {
            return Err(Error::ImageData);
        }
        Ok(Raster {
            width,
            height,
            format,
            source,
            data: OnceLock::new(),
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
        let mut data = background.repeat(width * width);
        if colors.size() == 0 {
            return Self::new(width, width, data);
        }
        let inner = &mut data[margin * width * 3..];
        for (row, lines) in (0..colors.size()).zip(inner.chunks_exact_mut(width * side * 3)) {
            let (first, others) = lines.split_at_mut(width * 3);
            let cells = first[margin * 3..].chunks_exact_mut(side * 3);
            for (cell, color) in cells.zip(colors.row(row)) {
                cell.as_chunks_mut().0.fill(*color);
            }
            // All lines of a cell are the same.
            for line in others.chunks_exact_mut(width * 3) {
                line.copy_from_slice(first);
            }
        }
        Self::new(width, width, data)
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    /// The pixels, three bytes each.
    pub fn data(&self) -> &[u8] {
        if self.format == PixelFormat::RGB {
            return &self.source;
        }
        self.data.get_or_init(|| {
            let pixels = self.source.chunks_exact(self.format.samples());
            let mut data = vec![0; self.width * self.height * 3];
            for (to, pixel) in data.as_chunks_mut().0.iter_mut().zip(pixels) {
                *to = self.format.color(pixel);
            }
            data
        })
    }

    /// # Panics
    ///
    /// If the pixel is outside the image.
    pub fn pixel(&self, x: usize, y: usize) -> RGB {
        assert!(x < self.width, "pixel is outside the image");
        let samples = self.format.samples();
        let first = (y * self.width + x) * samples;
        self.format.color(&self.source[first..first + samples])
    }

    /// Rec. 601 luma of a color, 0 to 255.
    pub fn luma(color: RGB) -> u8 {
        let [r, g, b] = color.map(u32::from);
        // The weights add up to 1000, so the result is at most 255.
        ((299 * r + 587 * g + 114 * b + 500) / 1000) as u8
    }

    /// The luma of every pixel.
    pub fn to_luma(&self) -> Result<Luma, Error> {
        let order = match self.format {
            // The luma of a gray is that gray.
            PixelFormat::Gray => {
                return Ok(Luma::new(self.width, self.height, self.source.clone()));
            }
            PixelFormat::GrayAlpha => {
                let pixels = self.source.chunks_exact(self.format.samples());
                let data = pixels.map(|pixel| self.format.color(pixel)[0]).collect();
                return Ok(Luma::new(self.width, self.height, data));
            }
            PixelFormat::RGB => PixelOrder::RGB,
            PixelFormat::RGBA | PixelFormat::RGBX => PixelOrder::RGBA,
            PixelFormat::BGRA | PixelFormat::BGRX => PixelOrder::BGRA,
        };
        let processor = Processor::shared()?;
        let samples = self.format.samples();
        let count = self.width * self.height;
        let out = processor.buffer::<u8>(count)?;
        let band = count.min(Self::BAND);
        let device = processor.device();
        let pixels = device.buffer_in::<u8>(band * samples, MemoryLocation::HostWrite)?;
        let mut before: Option<Fence> = None;
        for (number, source) in self.source.chunks(band * samples).enumerate() {
            // The memory of the band before can be written again once its work is done.
            if let Some(fence) = before.take() {
                fence.wait()?;
            }
            pixels.write(source)?;
            let first = number * band;
            before = Some(LumaKernels::run(
                device,
                order,
                self.format.has_alpha(),
                &pixels.slice(..source.len()),
                &out.slice(first..first + source.len() / samples),
            )?);
        }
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
                writer.write_image_data(self.data())?;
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
            png::ColorType::Rgb => PixelFormat::RGB,
            png::ColorType::Grayscale => PixelFormat::Gray,
            png::ColorType::GrayscaleAlpha => PixelFormat::GrayAlpha,
            png::ColorType::Rgba => PixelFormat::RGBA,
            // EXPAND turns indexed pixels into RGB or RGBA.
            png::ColorType::Indexed => return Err(Error::InvalidPNG),
        };
        Raster::from_packed(width, height, format, samples)
    }
}

/// Whether the pixels are the same, whatever format they came in.
impl PartialEq for Raster {
    fn eq(&self, other: &Raster) -> bool {
        (self.width, self.height) == (other.width, other.height) && self.data() == other.data()
    }
}

impl Eq for Raster {}
