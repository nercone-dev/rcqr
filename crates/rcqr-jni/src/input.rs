use jni::Env;
use jni::objects::JByteArray;
use jni::sys::jint;
use rcqr::helpers::PixelFormat;
use rcqr::{Error, QRErrorCorrection, RCQR, RCQR1Options, RCQRPalette, Raster};

use crate::error::BridgeError;

/// What native methods are given.
pub struct Input;

impl Input {
    /// An image of RGBA pixels, whose opacity is not looked at.
    pub fn raster(
        width: usize,
        height: usize,
        stride: usize,
        data: &[u8],
    ) -> Result<Raster, BridgeError> {
        // Before anything is copied.
        let pixels = width.checked_mul(height);
        if pixels.is_none_or(|pixels| pixels > Raster::MAX_PIXELS) {
            return Err(Error::ImageTooLarge.into());
        }
        let format = PixelFormat::RGBX;
        Ok(Raster::from_pixels(width, height, stride, format, data)?)
    }

    pub fn palette(env: &mut Env, colors: &JByteArray) -> Result<RCQRPalette, BridgeError> {
        let colors = env.convert_byte_array(colors)?;
        let (&[front, background, a, b, c], []) = colors.as_chunks::<3>() else {
            return Err(BridgeError::Argument);
        };
        Ok(RCQRPalette::new(front, background, [a, b, c])?)
    }

    /// The symbol for a text in UTF-8; `None` if the text does not fit in one.
    pub fn symbol(
        env: &mut Env,
        text: &JByteArray,
        palette: &JByteArray,
        level: jint,
    ) -> Result<Option<RCQR>, BridgeError> {
        let text = env.convert_byte_array(text)?;
        let text = str::from_utf8(&text).map_err(|_| BridgeError::Argument)?;
        let level = usize::try_from(level)
            .ok()
            .and_then(|level| QRErrorCorrection::ALL.get(level));
        let options = RCQR1Options {
            palette: Self::palette(env, palette)?,
            error_correction: *level.ok_or(BridgeError::Argument)?,
            ..RCQR1Options::default()
        };
        match RCQR::from_text_with(text, &options) {
            Ok(symbol) => Ok(Some(symbol)),
            // Too long for any version, or even for the number of its characters.
            Err(Error::Capacity | Error::BitWidth) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
}
