use std::slice;

use rcqr::helpers::PixelFormat;
use rcqr::{Error, QRErrorCorrection, RCQR, RCQR1Reading, RCQRTracker, Raster};

use crate::{Bytes, Status};

/// `rcqr_reading`
#[derive(Debug)]
pub struct Reading(RCQR1Reading);

/// An owning collection. Individual readings borrowed from it are stable
/// until the caller frees the entire collection.
pub struct Readings(Vec<(u64, Reading)>);

/// `rcqr_tracker`
#[derive(Debug)]
pub struct Tracker(RCQRTracker<RCQR>);

/// `rcqr_details`
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Details {
    layered: bool,
    level: u32,
    version: u8,
    mask: u8,
    size: u32,
    restored: u32,
    corners: [[f64; 2]; 4],
}

impl TryFrom<&RCQR1Reading> for Details {
    type Error = Status;

    fn try_from(reading: &RCQR1Reading) -> Result<Details, Status> {
        let code = reading.code();
        let level = code.error_correction();
        let level = QRErrorCorrection::ALL.iter().position(|&l| l == level);
        let corners = reading.location().and_then(|location| location.corners());
        let [a, b, c, d] = corners.ok_or(Status::Internal)?;
        let count = |n: usize| u32::try_from(n).map_err(|_| Status::Internal);
        Ok(Details {
            layered: reading.layered(),
            level: count(level.ok_or(Status::Internal)?)?,
            version: u8::try_from(code.version()).map_err(|_| Status::Internal)?,
            mask: code.mask(),
            size: count(code.size())?,
            restored: count(reading.restored())?,
            // Around the symbol, not row by row.
            corners: [a, b, d, c].map(|(x, y)| [x, y]),
        })
    }
}

/// # Safety
/// The bytes must be readable and unchanged for this call, or pixels NULL.
unsafe fn image<'a>(pixels: *const u8, length: usize, width: usize, height: usize, stride: usize, format: u32) -> Result<Raster<'a>, Status> {
    if pixels.is_null() || length > isize::MAX as usize {
        return Err(Status::InvalidArgument);
    }
    let format = match format {
        0 => PixelFormat::Gray,
        1 => PixelFormat::RGB,
        2 => PixelFormat::RGBA,
        3 => PixelFormat::RGBX,
        4 => PixelFormat::BGRA,
        5 => PixelFormat::BGRX,
        _ => return Err(Status::InvalidArgument),
    };
    if width.checked_mul(height).is_none_or(|n| n > Raster::MAX_PIXELS) {
        return Err(Status::TooLarge);
    }
    // SAFETY: as the caller promises.
    let pixels = unsafe { slice::from_raw_parts(pixels, length) };
    let raster = Raster::from_pixels(width, height, stride, format, pixels)?;
    Ok(raster)
}

/// # Safety
/// As for `rcqr_read`. The caller owns the collection returned through `out`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_read_all(
    pixels: *const u8,
    length: usize,
    width: usize,
    height: usize,
    stride: usize,
    format: u32,
    out: *mut *mut Readings,
) -> Status {
    Status::of(|| {
        if out.is_null() {
            return Err(Status::InvalidArgument);
        }
        // SAFETY: as the caller promises.
        let raster = unsafe { image(pixels, length, width, height, stride, format) }?;
        let readings = RCQR::read_all(&raster)?.into_iter();
        // One without a place is no reason to lose the others.
        let readings = readings.filter(|reading| reading.location().and_then(|location| location.corners()).is_some()).map(Reading);
        // SAFETY: out is not NULL, so valid.
        unsafe { out.write(Box::into_raw(Box::new(Readings((0..).zip(readings).collect())))) };
        Ok(())
    })
}

/// # Safety
/// `readings` is NULL or a live collection.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_readings_count(readings: *const Readings) -> usize {
    // SAFETY: as the caller promises.
    unsafe { readings.as_ref() }.map_or(0, |list| list.0.len())
}

/// # Safety
/// `readings` is NULL or a live collection. The result may be used only
/// while the collection lives and must not be freed separately.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_readings_get(readings: *const Readings, index: usize) -> *const Reading {
    // SAFETY: as the caller promises.
    unsafe { readings.as_ref() }.and_then(|list| list.0.get(index)).map_or(std::ptr::null(), |(_, reading)| std::ptr::from_ref(reading))
}

/// # Safety
/// `readings` is NULL or a live collection.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_readings_id(readings: *const Readings, index: usize) -> u64 {
    // SAFETY: as the caller promises.
    unsafe { readings.as_ref() }.and_then(|list| list.0.get(index)).map_or(u64::MAX, |(id, _)| *id)
}

/// # Safety
/// `out` is NULL or valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_tracker_new(out: *mut *mut Tracker) -> Status {
    Status::of(|| {
        if out.is_null() {
            return Err(Status::InvalidArgument);
        }
        // SAFETY: out is not NULL, so valid.
        unsafe { out.write(Box::into_raw(Box::new(Tracker(RCQRTracker::default())))) };
        Ok(())
    })
}

/// # Safety
/// `tracker` is NULL or a tracker that was not freed yet, and that no thread uses.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_tracker_free(tracker: *mut Tracker) {
    if !tracker.is_null() {
        // SAFETY: made by `rcqr_tracker_new` from a box.
        drop(unsafe { Box::from_raw(tracker) });
    }
}

/// # Safety
/// As for `rcqr_read_all`. `tracker` is NULL or a tracker that no other thread uses meanwhile.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_tracker_update(
    tracker: *mut Tracker,
    pixels: *const u8,
    length: usize,
    width: usize,
    height: usize,
    stride: usize,
    format: u32,
    out: *mut *mut Readings,
) -> Status {
    Status::of(|| {
        // SAFETY: as the caller promises.
        let tracker = unsafe { tracker.as_mut() }.ok_or(Status::InvalidArgument)?;
        if out.is_null() {
            return Err(Status::InvalidArgument);
        }
        // SAFETY: as the caller promises.
        let raster = unsafe { image(pixels, length, width, height, stride, format) }?;
        let sights = tracker.0.update(&raster)?.into_iter().map(|sight| (sight.id, Reading(sight.reading))).collect();
        // SAFETY: out is not NULL, so valid.
        unsafe { out.write(Box::into_raw(Box::new(Readings(sights)))) };
        Ok(())
    })
}

/// # Safety
/// `readings` is NULL or owned by the caller. No borrows may remain.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_readings_free(readings: *mut Readings) {
    if !readings.is_null() {
        // SAFETY: allocated by rcqr_read_all, exclusively owned by the caller.
        drop(unsafe { Box::from_raw(readings) });
    }
}

/// # Safety
///
/// `pixels` is NULL or has `length` bytes, which do not change meanwhile, and
/// `out` is NULL or valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_read(
    pixels: *const u8,
    length: usize,
    width: usize,
    height: usize,
    stride: usize,
    format: u32,
    out: *mut *mut Reading,
) -> Status {
    Status::of(|| {
        if out.is_null() {
            return Err(Status::InvalidArgument);
        }
        // SAFETY: as the caller promises.
        let raster = unsafe { image(pixels, length, width, height, stride, format) }?;
        let reading = RCQR::read(&raster).map_err(|error| match error {
            // Whatever else is wrong with a symbol, there is none that can be read.
            _ if error.is_of_device() => Status::from(error),
            Error::ImageTooLarge => Status::TooLarge,
            _ => Status::NotFound,
        })?;
        let reading = Box::new(Reading(reading));
        // SAFETY: it is not NULL, so valid.
        unsafe { out.write(Box::into_raw(reading)) };
        Ok(())
    })
}

/// # Safety
///
/// `reading` is NULL or a reading that was not freed yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_reading_free(reading: *mut Reading) {
    if !reading.is_null() {
        // SAFETY: made by `rcqr_read` from a box.
        drop(unsafe { Box::from_raw(reading) });
    }
}

/// # Safety
///
/// `reading` is NULL or a reading, `out` NULL or valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_reading_text(reading: *const Reading, out: *mut Bytes) -> Status {
    Status::of(|| {
        // SAFETY: as the caller promises.
        let reading = unsafe { reading.as_ref() }.ok_or(Status::InvalidArgument)?;
        if out.is_null() {
            return Err(Status::InvalidArgument);
        }
        // Whatever is wrong, it is the text.
        let text = reading.0.text().map_err(|_| Status::Text)?;
        // SAFETY: it is not NULL, so valid.
        unsafe { out.write(text.into_bytes().into()) };
        Ok(())
    })
}

/// # Safety
///
/// `reading` is NULL or a reading, `out` NULL or valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_reading_data(reading: *const Reading, out: *mut Bytes) -> Status {
    Status::of(|| {
        // SAFETY: as the caller promises.
        let reading = unsafe { reading.as_ref() }.ok_or(Status::InvalidArgument)?;
        if out.is_null() {
            return Err(Status::InvalidArgument);
        }
        // SAFETY: it is not NULL, so valid.
        unsafe { out.write(reading.0.code().data().into()) };
        Ok(())
    })
}

/// # Safety
///
/// `reading` is NULL or a reading, `out` NULL or valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_reading_details(reading: *const Reading, out: *mut Details) -> Status {
    Status::of(|| {
        // SAFETY: as the caller promises.
        let reading = unsafe { reading.as_ref() }.ok_or(Status::InvalidArgument)?;
        if out.is_null() {
            return Err(Status::InvalidArgument);
        }
        let details = Details::try_from(&reading.0)?;
        // SAFETY: it is not NULL, so valid.
        unsafe { out.write(details) };
        Ok(())
    })
}
