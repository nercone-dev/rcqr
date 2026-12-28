use std::ptr;

/// `rcqr_bytes`
#[derive(Debug)]
#[repr(C)]
pub struct Bytes {
    data: *mut u8,
    length: usize,
}

impl From<Vec<u8>> for Bytes {
    fn from(data: Vec<u8>) -> Bytes {
        let data = Box::leak(data.into_boxed_slice());
        Bytes {
            data: data.as_mut_ptr(),
            length: data.len(),
        }
    }
}

/// # Safety
///
/// `bytes` comes from a function of this library, and was not freed yet, or
/// its data is NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rcqr_bytes_free(bytes: Bytes) {
    if !bytes.data.is_null() {
        // SAFETY: made by `Bytes::from` from a box of this length.
        drop(unsafe { Box::from_raw(ptr::slice_from_raw_parts_mut(bytes.data, bytes.length)) });
    }
}
