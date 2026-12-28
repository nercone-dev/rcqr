use std::slice;

use rcqr::{QRErrorCorrection, RCQR, RCQR1Options};

use crate::{Bytes, Palette, Status};

/// `rcqr_symbol`
#[derive(Debug)]
pub struct Symbol(RCQR);

impl Symbol {
    /// Gives `out` the bytes that `body` makes of a symbol.
    ///
    /// # Safety
    ///
    /// `symbol` is NULL or a symbol, `out` NULL or valid for writing.
    unsafe fn give(
        symbol: *const Symbol,
        out: *mut Bytes,
        body: impl FnOnce(&RCQR) -> Result<Vec<u8>, Status>,
    ) -> Status {
        Status::of(|| {
            // SAFETY: as the caller promises.
            let symbol = unsafe { symbol.as_ref() }.ok_or(Status::InvalidArgument)?;
            if out.is_null() {
                return Err(Status::InvalidArgument);
            }
            let bytes = body(&symbol.0)?.into();
            // SAFETY: it is not NULL, so valid. What was there needs no drop.
            unsafe { out.write(bytes) };
            Ok(())
        })
    }
}

/// # Safety
///
/// `text` is NULL or has `length` bytes, `palette` is NULL or valid for
/// reading, and `out` NULL or valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_symbol_new(
    text: *const u8,
    length: usize,
    palette: *const Palette,
    level: u32,
    out: *mut *mut Symbol,
) -> Status {
    Status::of(|| {
        if text.is_null() || length > isize::MAX as usize || out.is_null() {
            return Err(Status::InvalidArgument);
        }
        // SAFETY: as the caller promises.
        let (text, palette) = unsafe { (slice::from_raw_parts(text, length), palette.as_ref()) };
        let text = str::from_utf8(text).map_err(|_| Status::InvalidArgument)?;
        let level = QRErrorCorrection::ALL.get(level as usize);
        let options = RCQR1Options {
            palette: (*palette.ok_or(Status::InvalidArgument)?).try_into()?,
            error_correction: *level.ok_or(Status::InvalidArgument)?,
            ..RCQR1Options::default()
        };
        let symbol = Box::new(Symbol(RCQR::from_text_with(text, &options)?));
        // SAFETY: it is not NULL, so valid.
        unsafe { out.write(Box::into_raw(symbol)) };
        Ok(())
    })
}

/// # Safety
///
/// `symbol` is NULL or a symbol that was not freed yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_symbol_free(symbol: *mut Symbol) {
    if !symbol.is_null() {
        // SAFETY: made by `rcqr_symbol_new` from a box.
        drop(unsafe { Box::from_raw(symbol) });
    }
}

/// # Safety
///
/// `symbol` is NULL or a symbol.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_symbol_size(symbol: *const Symbol) -> usize {
    // SAFETY: as the caller promises.
    unsafe { symbol.as_ref() }.map_or(0, |symbol| symbol.0.size())
}

/// # Safety
///
/// `symbol` is NULL or a symbol, `out` NULL or valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_symbol_colors(symbol: *const Symbol, out: *mut Bytes) -> Status {
    let body = |symbol: &RCQR| Ok(symbol.colors()?.cells().as_flattened().to_vec());
    // SAFETY: as the caller promises.
    unsafe { Symbol::give(symbol, out, body) }
}

/// # Safety
///
/// `symbol` is NULL or a symbol, `out` NULL or valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_symbol_svg(
    symbol: *const Symbol,
    quiet_zone: usize,
    out: *mut Bytes,
) -> Status {
    let body = |symbol: &RCQR| Ok(symbol.to_svg(quiet_zone).into_bytes());
    // SAFETY: as the caller promises.
    unsafe { Symbol::give(symbol, out, body) }
}

/// # Safety
///
/// `symbol` is NULL or a symbol, `out` NULL or valid for writing.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_symbol_png(
    symbol: *const Symbol,
    module_size: usize,
    quiet_zone: usize,
    out: *mut Bytes,
) -> Status {
    let body = |symbol: &RCQR| Ok(symbol.to_raster(module_size, quiet_zone)?.to_png()?);
    // SAFETY: as the caller promises.
    unsafe { Symbol::give(symbol, out, body) }
}
