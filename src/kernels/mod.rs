//! The work that a Mibri device does, one type per helper that asks for it.
//!
//! These files are also a part of the build script, which compiles every
//! kernel together with the crate. So they depend on nothing but Mibri, and
//! each type has a function `rehearse` that uses each of its kernels once.
//!
//! Numbers with a fraction are of the type `T`: `f64` where the device has it,
//! `f32` elsewhere. Mibri rounds each operation once, in the order that is
//! written, so every device with `f64` gives the results of the Python
//! implementation.

mod burst;
mod light;
mod luma;
mod qrcode;
mod qrlocator;
mod rcqr1;
mod reedsolomon;

pub use burst::BurstKernels;
pub use light::LightKernels;
pub use luma::LumaKernels;
pub use qrcode::QRCodeKernels;
pub use qrlocator::QRLocatorKernels;
pub use rcqr1::RCQR1Kernels;
pub use reedsolomon::ReedSolomonKernels;

use mibri::{Device, Result};

/// Every kernel of the crate.
pub struct Kernels;

impl Kernels {
    /// Uses every kernel once, so that the build script finds it.
    #[allow(dead_code)] // Only the build script calls it.
    pub fn rehearse(device: &Device) -> Result<()> {
        LumaKernels::rehearse(device)?;
        LightKernels::rehearse(device)?;
        BurstKernels::rehearse(device)?;
        ReedSolomonKernels::rehearse(device)?;
        QRCodeKernels::rehearse(device)?;
        RCQR1Kernels::rehearse(device)?;
        if device.info().float64 { QRLocatorKernels::rehearse::<f64>(device) } else { QRLocatorKernels::rehearse::<f32>(device) }
    }
}
