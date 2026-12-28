use std::ffi::{CStr, c_char};
use std::panic::{AssertUnwindSafe, catch_unwind};

use rcqr::Error;

/// `rcqr_status`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub enum Status {
    OK = 0,
    InvalidArgument = 1,
    Capacity = 2,
    Palette = 3,
    NotFound = 4,
    TooLarge = 5,
    Text = 6,
    OutOfMemory = 7,
    Internal = 8,
}

impl Status {
    const ALL: [Status; 9] = [
        Status::OK,
        Status::InvalidArgument,
        Status::Capacity,
        Status::Palette,
        Status::NotFound,
        Status::TooLarge,
        Status::Text,
        Status::OutOfMemory,
        Status::Internal,
    ];

    fn message(self) -> &'static CStr {
        match self {
            Status::OK => c"Success",
            Status::InvalidArgument => c"Invalid argument",
            Status::Capacity => {
                c"The text does not fit in a QR code of this error correction level"
            }
            Status::Palette => c"The colors cannot be told apart",
            Status::NotFound => c"The image shows no symbol that can be read",
            Status::TooLarge => c"The image is too large",
            Status::Text => c"The text of the symbol cannot be read",
            Status::OutOfMemory => c"There is too little memory",
            Status::Internal => c"Internal failure",
        }
    }

    /// Runs `body`, whose panics must not reach C.
    pub(crate) fn of(body: impl FnOnce() -> Result<(), Status>) -> Status {
        // What `body` changes is only written once it succeeds.
        match catch_unwind(AssertUnwindSafe(body)) {
            Ok(Ok(())) => Status::OK,
            Ok(Err(status)) => status,
            Err(_) => Status::Internal,
        }
    }
}

impl From<Error> for Status {
    fn from(error: Error) -> Status {
        match error {
            Error::Capacity | Error::BitWidth => Status::Capacity,
            Error::Palette => Status::Palette,
            Error::ImageData | Error::ModuleSize => Status::InvalidArgument,
            Error::ImageTooLarge => Status::TooLarge,
            Error::Text | Error::CharacterSet(_) => Status::Text,
            Error::OutOfMemory => Status::OutOfMemory,
            Error::Device | Error::Backend => Status::Internal,
            _ => Status::NotFound,
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn rcqr_status_message(status: u32) -> *const c_char {
    let known = Status::ALL.into_iter().find(|s| *s as u32 == status);
    known.map_or(c"Unknown status", Status::message).as_ptr()
}
