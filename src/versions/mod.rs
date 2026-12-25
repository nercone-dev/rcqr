//! One module per version of the RCQR specification (`spec/v<N>.md`).

mod base;
mod v1;

pub use base::{RCQRBase, RCQRReading};
pub use v1::{RCQR1, RCQR1Options, RCQR1Palette, RCQR1Reading, RCQR1References};
