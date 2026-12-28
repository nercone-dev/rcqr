use std::ffi::{c_int, c_void};
use std::ptr;
use std::slice;

use jni::Env;
use jni::objects::JObject;
use jni::sys::{JNIEnv, jobject};
use rcqr::Raster;
use rcqr::helpers::PixelFormat;

use crate::error::BridgeError;

/// `AndroidBitmapInfo` of `android/bitmap.h`.
#[derive(Default)]
#[repr(C)]
struct BitmapInfo {
    width: u32,
    height: u32,
    stride: u32,
    format: i32,
    flags: u32,
}

#[link(name = "jnigraphics")]
unsafe extern "C" {
    fn AndroidBitmap_getInfo(env: *mut JNIEnv, bitmap: jobject, info: *mut BitmapInfo) -> c_int;
    fn AndroidBitmap_lockPixels(
        env: *mut JNIEnv,
        bitmap: jobject,
        pixels: *mut *mut c_void,
    ) -> c_int;
    fn AndroidBitmap_unlockPixels(env: *mut JNIEnv, bitmap: jobject) -> c_int;
}

/// The pixels of an `android.graphics.Bitmap`, which stay in their place until this is dropped.
pub struct LockedBitmap<'a, 'local> {
    env: *mut JNIEnv,
    bitmap: &'a JObject<'local>,
    info: BitmapInfo,
    pixels: *const u8,
}

impl<'a, 'local> LockedBitmap<'a, 'local> {
    /// `ANDROID_BITMAP_FORMAT_RGBA_8888`
    const RGBA: i32 = 1;

    /// Fails for anything but a bitmap of the kind `ARGB_8888` whose memory
    /// can be reached.
    pub fn new(env: &mut Env, bitmap: &'a JObject<'local>) -> Result<Self, BridgeError> {
        if bitmap.as_raw().is_null() {
            return Err(BridgeError::Argument);
        }
        let env = env.get_raw();
        let mut info = BitmapInfo::default();
        // SAFETY: the environment is that of this thread, the object is not null, and what
        // is no bitmap gives an error.
        if unsafe { AndroidBitmap_getInfo(env, bitmap.as_raw(), &mut info) } != 0
            || info.format != Self::RGBA
        {
            return Err(BridgeError::Argument);
        }
        let mut pixels = ptr::null_mut();
        // SAFETY: as above.
        if unsafe { AndroidBitmap_lockPixels(env, bitmap.as_raw(), &mut pixels) } != 0
            || pixels.is_null()
        {
            return Err(BridgeError::Argument);
        }
        Ok(LockedBitmap {
            env,
            bitmap,
            info,
            pixels: pixels.cast(),
        })
    }

    /// The image, whose opacity is not looked at.
    pub fn raster(&self) -> Result<Raster, BridgeError> {
        let size = |value: u32| usize::try_from(value).map_err(|_| BridgeError::Argument);
        let (width, height) = (size(self.info.width)?, size(self.info.height)?);
        let stride = size(self.info.stride)?;
        let length = stride.checked_mul(height).ok_or(BridgeError::Argument)?;
        // SAFETY: the bitmap has so many rows of so many bytes, and is locked.
        let data = unsafe { slice::from_raw_parts(self.pixels, length) };
        let format = PixelFormat::RGBX;
        Ok(Raster::from_pixels(width, height, stride, format, data)?)
    }
}

impl Drop for LockedBitmap<'_, '_> {
    fn drop(&mut self) {
        // SAFETY: it was locked by `new`, on the same thread, as this is neither Send nor Sync.
        unsafe { AndroidBitmap_unlockPixels(self.env, self.bitmap.as_raw()) };
    }
}
