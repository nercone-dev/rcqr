//! RCQR: QR codes that are more reliable with colors.
//!
//! An RCQR is an ordinary QR code with colored layers behind it that repeat
//! its content, so that a reader can recover modules that are damaged.
//!
//! Each version of the specification has its own types in [`versions`].
//! [`RCQR`] and [`RCQRPalette`] name the latest version; code that must keep
//! one version's behaviour across releases should name that version
//! ([`RCQR1`], [`RCQR1Palette`]) instead.

mod error;
pub mod helpers;
mod kernels;
pub mod versions;

pub use error::Error;
pub use helpers::{QRCode, QRErrorCorrection, QRSegment, Raster};
pub use versions::{RCQR1, RCQR1Options, RCQR1Palette, RCQR1Reading, RCQRBase, RCQRReading, RCQRSight, RCQRTracker, RCQRTrackerOptions};

/// The latest version of RCQR.
pub type RCQR = RCQR1;
/// The colors of the latest version of RCQR.
pub type RCQRPalette = RCQR1Palette;
