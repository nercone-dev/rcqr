//! Compiles the kernels together with the crate, for processors and for Apple's GPUs.

#[allow(dead_code)] // The crate uses more of it than the build script.
#[path = "src/kernels/mod.rs"]
mod kernels;

use kernels::Kernels;
use mibri::{Precompiler, Profile, Result};

fn main() -> Result<()> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=src/kernels");
    let mut precompiler = Precompiler::for_build_script()?;
    for profile in precompiler.processors()? {
        precompiler.record(profile, Kernels::rehearse)?;
    }
    if std::env::var_os("CARGO_FEATURE_METAL").is_some()
        && std::env::var("CARGO_CFG_TARGET_VENDOR").as_deref() == Ok("apple")
    {
        // Whether the GPU has matrix units makes a kernel another one, though none here uses them.
        for matrix_units in [false, true] {
            precompiler.record(Profile::metal(matrix_units), Kernels::rehearse)?;
        }
    }
    precompiler.finish()
}
