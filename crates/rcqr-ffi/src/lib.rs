//! The C interface of RCQR. `include/rcqr.h` describes it.
//!
//! Enumerations are taken as plain integers, because C allows any value in them.

mod bytes;
mod palette;
mod reading;
mod status;
mod symbol;

pub use bytes::Bytes;
pub use palette::Palette;
pub use reading::{Details, Reading, Readings, Tracker};
pub use status::Status;
pub use symbol::Symbol;
