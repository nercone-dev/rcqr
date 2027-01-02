//! The native methods of `dev.nercone.rcqr.core.RCQRNative`, a Kotlin object
//! of the application in `apps/android`.
//!
//! A failure becomes a `RuntimeException`. `prepare` has to be called first, once. Methods that make a symbol give
//! `null` for a text that does not fit in one. A palette is 15 bytes: red, green
//! and blue of the front, the background and the three layers.

#[cfg(target_os = "android")]
mod bitmap;
mod error;
mod failure;
mod input;
mod output;

#[cfg(target_os = "android")]
use bitmap::LockedBitmap;
use error::BridgeError;
use failure::Failure;
use input::Input;
use jni::objects::{JByteArray, JByteBuffer, JObject};
use jni::sys::{jint, jlong};
use jni::{EnvUnowned, jni_mangle};
use output::Output;
use rcqr::{Error, RCQR, RCQRPalette, RCQRTracker};

#[jni_mangle("dev.nercone.rcqr.core.RCQRNative")]
pub fn prepare<'local>(mut env: EnvUnowned<'local>, _: JObject<'local>) {
    env.with_env(Failure::prepare).resolve::<Failure>()
}

/// The colors of a palette of the specification: 0 dark, 1 light, 2 vivid.
#[jni_mangle("dev.nercone.rcqr.core.RCQRNative")]
pub fn preset_palette<'local>(mut env: EnvUnowned<'local>, _: JObject<'local>, preset: jint) -> JByteArray<'local> {
    env.with_env(|env| -> Result<_, BridgeError> {
        let palette = match preset {
            0 => RCQRPalette::DARK,
            1 => RCQRPalette::LIGHT,
            2 => RCQRPalette::VIVID,
            _ => return Err(BridgeError::Argument),
        };
        let mut colors = [palette.front(), palette.background()].concat();
        colors.extend(palette.layers().as_flattened());
        Ok(env.byte_array_from_slice(&colors)?)
    })
    .resolve::<Failure>()
}

/// 0 if a reader could not tell the colors apart, 1 if only readers of RCQR
/// can be expected to read them, and 2 if ordinary ones can, too.
#[jni_mangle("dev.nercone.rcqr.core.RCQRNative")]
pub fn check_palette<'local>(mut env: EnvUnowned<'local>, _: JObject<'local>, palette: JByteArray<'local>) -> jint {
    env.with_env(|env| -> Result<_, BridgeError> {
        match Input::palette(env, &palette) {
            Ok(palette) => Ok(1 + jint::from(palette.compatible())),
            Err(BridgeError::RCQR(Error::Palette)) => Ok(0),
            Err(error) => Err(error),
        }
    })
    .resolve::<Failure>()
}

/// The color of each module of the symbol for a text in UTF-8, row by row, three bytes each.
#[jni_mangle("dev.nercone.rcqr.core.RCQRNative")]
pub fn symbol_colors<'local>(
    mut env: EnvUnowned<'local>,
    _: JObject<'local>,
    text: JByteArray<'local>,
    palette: JByteArray<'local>,
    level: jint,
) -> JByteArray<'local> {
    env.with_env(|env| -> Result<_, BridgeError> {
        let Some(symbol) = Input::symbol(env, &text, &palette, level)? else {
            return Ok(JByteArray::null());
        };
        let colors = symbol.colors()?;
        Ok(env.byte_array_from_slice(colors.cells().as_flattened())?)
    })
    .resolve::<Failure>()
}

/// The symbol as an SVG image.
#[jni_mangle("dev.nercone.rcqr.core.RCQRNative")]
pub fn symbol_svg<'local>(
    mut env: EnvUnowned<'local>,
    _: JObject<'local>,
    text: JByteArray<'local>,
    palette: JByteArray<'local>,
    level: jint,
) -> JByteArray<'local> {
    env.with_env(|env| -> Result<_, BridgeError> {
        let Some(symbol) = Input::symbol(env, &text, &palette, level)? else {
            return Ok(JByteArray::null());
        };
        let svg = symbol.to_svg(RCQR::DEFAULT_QUIET_ZONE);
        Ok(env.byte_array_from_slice(svg.as_bytes())?)
    })
    .resolve::<Failure>()
}

/// The symbol as a PNG image with sides of at least `side` pixels.
#[jni_mangle("dev.nercone.rcqr.core.RCQRNative")]
pub fn symbol_png<'local>(
    mut env: EnvUnowned<'local>,
    _: JObject<'local>,
    text: JByteArray<'local>,
    palette: JByteArray<'local>,
    level: jint,
    side: jint,
) -> JByteArray<'local> {
    env.with_env(|env| -> Result<_, BridgeError> {
        let Some(symbol) = Input::symbol(env, &text, &palette, level)? else {
            return Ok(JByteArray::null());
        };
        let side = usize::try_from(side).map_err(|_| BridgeError::Argument)?;
        let modules = symbol.size() + 2 * RCQR::DEFAULT_QUIET_ZONE;
        let raster = symbol.to_raster(side.div_ceil(modules), RCQR::DEFAULT_QUIET_ZONE)?;
        Ok(env.byte_array_from_slice(&raster.to_png()?)?)
    })
    .resolve::<Failure>()
}

/// Reads all RCQRs and ordinary QR codes in a direct buffer of RGBA pixels, whose
/// fourth samples mean nothing.
#[jni_mangle("dev.nercone.rcqr.core.RCQRNative")]
pub fn read<'local>(mut env: EnvUnowned<'local>, _: JObject<'local>, pixels: JByteBuffer<'local>, width: jint, height: jint, stride: jint) -> JObject<'local> {
    env.with_env(|env| -> Result<_, BridgeError> {
        let size = |value: jint| usize::try_from(value).map_err(|_| BridgeError::Argument);
        let (width, height, stride) = (size(width)?, size(height)?, size(stride)?);
        let data = env.get_direct_buffer_address(&pixels)?;
        let length = env.get_direct_buffer_capacity(&pixels)?;
        // SAFETY: the buffer has so many bytes, lives as long as this call, and the
        // Kotlin side does not write to it meanwhile.
        let data = unsafe { std::slice::from_raw_parts(data, length) };
        let raster = Input::raster(width, height, stride, data)?;
        Output::readings(env, &RCQR::read_all(&raster)?)
    })
    .resolve::<Failure>()
}

/// A tracker, which follows codes from image to image. It has to be given to
/// `free_tracker` once, after which it means nothing.
#[jni_mangle("dev.nercone.rcqr.core.RCQRNative")]
pub fn new_tracker<'local>(mut env: EnvUnowned<'local>, _: JObject<'local>) -> jlong {
    env.with_env(|_| -> Result<_, BridgeError> { Ok(Box::into_raw(Box::new(RCQRTracker::<RCQR>::default())) as jlong) }).resolve::<Failure>()
}

#[jni_mangle("dev.nercone.rcqr.core.RCQRNative")]
pub fn free_tracker<'local>(mut env: EnvUnowned<'local>, _: JObject<'local>, tracker: jlong) {
    env.with_env(|_| -> Result<_, BridgeError> {
        if tracker != 0 {
            // SAFETY: the Kotlin side gives what `new_tracker` made, once, and uses it no more.
            drop(unsafe { Box::from_raw(tracker as *mut RCQRTracker<RCQR>) });
        }
        Ok(())
    })
    .resolve::<Failure>()
}

/// Reads the next image of a tracker, as `read` does.
#[jni_mangle("dev.nercone.rcqr.core.RCQRNative")]
pub fn track<'local>(
    mut env: EnvUnowned<'local>,
    _: JObject<'local>,
    tracker: jlong,
    pixels: JByteBuffer<'local>,
    width: jint,
    height: jint,
    stride: jint,
) -> JObject<'local> {
    env.with_env(|env| -> Result<_, BridgeError> {
        let size = |value: jint| usize::try_from(value).map_err(|_| BridgeError::Argument);
        let (width, height, stride) = (size(width)?, size(height)?, size(stride)?);
        let data = env.get_direct_buffer_address(&pixels)?;
        let length = env.get_direct_buffer_capacity(&pixels)?;
        // SAFETY: as in `read`.
        let data = unsafe { std::slice::from_raw_parts(data, length) };
        let raster = Input::raster(width, height, stride, data)?;
        // SAFETY: it is 0, or the Kotlin side gives a tracker that was not freed, to one thread at a time.
        let tracker = unsafe { (tracker as *mut RCQRTracker<RCQR>).as_mut() }.ok_or(BridgeError::Argument)?;
        Output::sights(env, &tracker.update(&raster)?)
    })
    .resolve::<Failure>()
}

/// The same for the pixels of an `android.graphics.Bitmap` of the kind
/// `ARGB_8888`, which are not copied on the way.
#[cfg(target_os = "android")]
#[jni_mangle("dev.nercone.rcqr.core.RCQRNative")]
pub fn read_bitmap<'local>(mut env: EnvUnowned<'local>, _: JObject<'local>, bitmap: JObject<'local>) -> JObject<'local> {
    env.with_env(|env| -> Result<_, BridgeError> {
        // It is unlocked before anything is made in Java: nothing may be called while an exception waits.
        let readings = {
            let bitmap = LockedBitmap::new(env, &bitmap)?;
            let raster = bitmap.raster()?;
            RCQR::read_all(&raster)?
        };
        Output::readings(env, &readings)
    })
    .resolve::<Failure>()
}
