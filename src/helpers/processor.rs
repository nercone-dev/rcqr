use std::sync::OnceLock;

use mibri::ir::Scalar;
use mibri::kernel::{Float, KernelType};
use mibri::{BackendKind, Buffer, Device, DeviceOptions, Invocation, Size};

use crate::error::Error;

mibri::precompiled!(static KERNELS);
static SHARED: OnceLock<Processor> = OnceLock::new();

/// What computes: a device of [Mibri](mibri), with the kernels of this crate.
///
/// The library uses one for everything, [`Self::shared`]. It is the processor
/// of the machine unless the program chooses another device with
/// [`Self::share`], or the person who runs it with the environment variable
/// `MIBRI_BACKEND`. It stays the same until the program ends, also if it is a GPU that fails.
#[derive(Clone, Debug)]
pub struct Processor {
    device: Device,
}

impl Processor {
    /// The environment variable with the name of the backend to use.
    pub const VARIABLE: &'static str = Device::BACKEND;
    /// The threads that [`Self::options`] asks for at most. More read an
    /// image a little sooner, but take far more of the processor's time (.docs/design.md).
    pub const MAX_THREADS: usize = 1;

    /// Uses an open device. With other options than [`Self::options`], it
    /// has to compile or interpret the kernels of this crate.
    pub fn new(device: Device) -> Processor {
        Processor { device }
    }

    /// The options for a device that has the kernels of this crate, with at
    /// most [`Self::MAX_THREADS`] threads if it is the processor.
    pub fn options() -> DeviceOptions {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        DeviceOptions { precompiled: vec![&KERNELS], threads: Some(cores.min(Self::MAX_THREADS)), ..DeviceOptions::default() }
    }

    /// Opens the first device of a backend.
    pub fn open(backend: BackendKind) -> Result<Processor, Error> {
        Ok(Self::new(Device::with_backend(backend, Self::options())?))
    }

    /// The one that the library uses. It is opened when it is first needed.
    pub fn shared() -> Result<&'static Processor, Error> {
        if let Some(processor) = SHARED.get() {
            return Ok(processor);
        }
        let backend = match std::env::var(Self::VARIABLE) {
            Ok(name) if !name.is_empty() => {
                let name = name.to_lowercase();
                BackendKind::ALL.into_iter().find(|kind| kind.name() == name).ok_or(Error::Backend)?
            }
            Err(std::env::VarError::NotUnicode(_)) => return Err(Error::Backend),
            _ => BackendKind::CPU,
        };
        let processor = Self::open(backend)?;
        // If another thread was faster, its processor is used by both.
        Ok(SHARED.get_or_init(|| processor))
    }

    /// Makes this the one that the library uses. Fails, and gives it back,
    /// if there is one already: call it before anything else.
    pub fn share(self) -> Result<(), Processor> {
        SHARED.set(self)
    }

    pub fn device(&self) -> &Device {
        &self.device
    }

    /// Whether the device computes with `f64`, and otherwise with `f32`.
    pub fn has_float64(&self) -> bool {
        self.device.info().float64
    }

    /// Memory of the device for `length` elements.
    pub fn buffer<T: KernelType>(&self, length: usize) -> Result<Buffer<T>, Error> {
        Ok(self.device.buffer(length)?)
    }

    /// Memory of the device with a copy of `data`.
    pub fn upload<T: KernelType>(&self, data: &[T]) -> Result<Buffer<T>, Error> {
        Ok(self.device.buffer_from(data)?)
    }

    /// The same for numbers with a fraction, as those the device computes with.
    pub fn upload_reals<T: Float>(&self, data: impl IntoIterator<Item = f64>) -> Result<Buffer<T>, Error> {
        let data: Vec<T> = data.into_iter().map(T::from_f64).collect();
        self.upload(&data)
    }

    /// The numbers with a fraction in a buffer.
    pub fn read_reals<T: Float>(buffer: &Buffer<T>) -> Result<Vec<f64>, Error> {
        let number = |value: T| match T::SCALAR {
            Scalar::F32 => f64::from(f32::from_bits(value.to_bits() as u32)),
            _ => f64::from_bits(value.to_bits()),
        };
        Ok(buffer.read()?.into_iter().map(number).collect())
    }

    /// The size of something on the device, which counts with 32 bits.
    pub fn count(value: usize) -> Result<u32, Error> {
        u32::try_from(value).map_err(|_| Error::ImageTooLarge)
    }

    /// Runs one kernel.
    pub fn run(&self, kernel: Invocation, size: impl Into<Size>) -> Result<(), Error> {
        self.device.run(kernel, size)?;
        Ok(())
    }
}
