//! One module per version of the RCQR specification (`spec/v<N>.md`).

mod base;
mod tracker;
mod v1;

pub use base::{RCQRBase, RCQRReading};
pub use tracker::{RCQRSight, RCQRTracker, RCQRTrackerOptions};
pub use v1::{RCQR1, RCQR1Options, RCQR1Palette, RCQR1Reading, RCQR1References};
