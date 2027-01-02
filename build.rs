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
    precompiler.record(&Profile::processor(), Kernels::rehearse)?;
    #[cfg(feature = "metal")]
    if std::env::var("CARGO_CFG_TARGET_VENDOR").as_deref() == Ok("apple") {
        precompiler.record(&Profile::metal(), Kernels::rehearse)?;
    }
    precompiler.finish()
}
