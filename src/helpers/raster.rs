use std::io::Cursor;

use crate::error::Error;
use crate::helpers::Luma;

/// Red, green and blue, 0 to 255 each.
pub type RGB = [u8; 3];

/// An image of 8-bit RGB pixels, row by row from the top left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raster {
    width: usize,
    height: usize,
    data: Vec<u8>,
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
            data,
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
    pub fn to_luma(&self) -> Luma {
        let data = self
            .data
            .chunks_exact(3)
            .map(|pixel| Self::luma([pixel[0], pixel[1], pixel[2]]))
            .collect();
        Luma::new(self.width, self.height, data)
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
        let blend = |value: u8, alpha: u8| {
            let (value, alpha) = (u32::from(value), u32::from(alpha));
            ((value * alpha + 255 * (255 - alpha) + 127) / 255) as u8
        };
        let data = match info.color_type {
            png::ColorType::Rgb => samples,
            png::ColorType::Grayscale => samples.iter().flat_map(|&v| [v; 3]).collect(),
            png::ColorType::GrayscaleAlpha => samples
                .chunks_exact(2)
                .flat_map(|p| [blend(p[0], p[1]); 3])
                .collect(),
            png::ColorType::Rgba => samples
                .chunks_exact(4)
                .flat_map(|p| [0, 1, 2].map(|i| blend(p[i], p[3])))
                .collect(),
            // EXPAND turns indexed pixels into RGB or RGBA.
            png::ColorType::Indexed => return Err(Error::InvalidPNG),
        };
        Raster::new(width, height, data).map_err(|_| Error::InvalidPNG)
    }
}
