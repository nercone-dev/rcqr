use std::sync::OnceLock;

use mibri::kernel::{Element, Float};
use mibri::{
    BackendKind, Buffer, Commands, Device, DeviceOptions, Dispatch, Invocation, Precompiled,
};

use crate::error::Error;

static KERNELS: Precompiled = mibri::precompiled!();
static SHARED: OnceLock<Processor> = OnceLock::new();

/// What computes: a device of [Mibri](mibri), with the kernels of this crate.
///
/// The library uses one for everything, [`Self::shared`]. It is the processor
/// of the machine unless the program chooses another device with
/// [`Self::share`], or the person who runs it with the environment variable
/// `MIBRI_BACKEND`.
#[derive(Clone, Debug)]
pub struct Processor {
    device: Device,
}

impl Processor {
    /// The environment variable with the name of the backend to use.
    pub const VARIABLE: &'static str = "MIBRI_BACKEND";
    /// The threads that [`Self::options`] asks for at most. More hardly read an
    /// image sooner, but take more of the processor's time (.docs/design.md).
    pub const MAX_THREADS: usize = 4;

    /// Uses an open device. With other options than [`Self::options`], it
    /// has to compile or interpret the kernels of this crate.
    pub fn new(device: Device) -> Processor {
        Processor { device }
    }

    /// The options for a device that has the kernels of this crate, with at
    /// most [`Self::MAX_THREADS`] threads if it is the processor.
    pub fn options() -> DeviceOptions {
        DeviceOptions {
            precompiled: vec![&KERNELS],
            threads: Some(DeviceOptions::usual_threads().min(Self::MAX_THREADS)),
            ..DeviceOptions::default()
        }
    }

    /// Opens the first device of a backend.
    pub fn open(backend: BackendKind) -> Result<Processor, Error> {
        let devices = Device::list_of(backend);
        let info = devices.first().ok_or(Error::Device)?;
        Ok(Self::new(Device::open(info, Self::options())?))
    }

    /// The one that the library uses. It is opened when it is first needed.
    pub fn shared() -> Result<&'static Processor, Error> {
        if let Some(processor) = SHARED.get() {
            return Ok(processor);
        }
        let backend = match std::env::var(Self::VARIABLE) {
            Ok(name) if !name.is_empty() => BackendKind::from_name(&name).ok_or(Error::Backend)?,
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
    pub fn buffer<T: Element>(&self, length: usize) -> Result<Buffer<T>, Error> {
        Ok(self.device.buffer(length)?)
    }

    /// Memory of the device with a copy of `data`.
    pub fn upload<T: Element>(&self, data: &[T]) -> Result<Buffer<T>, Error> {
        Ok(self.device.buffer_from(data)?)
    }

    /// The same for numbers with a fraction, as those the device computes with.
    pub fn upload_reals<T: Float>(
        &self,
        data: impl IntoIterator<Item = f64>,
    ) -> Result<Buffer<T>, Error> {
        let data: Vec<T> = data.into_iter().map(T::from_f64).collect();
        self.upload(&data)
    }

    /// The numbers with a fraction in a buffer.
    pub fn read_reals<T: Float>(buffer: &Buffer<T>) -> Result<Vec<f64>, Error> {
        if size_of::<T>() == size_of::<f64>() {
            return Ok(buffer.cast::<f64>()?.read()?);
        }
        let values = buffer.cast::<f32>()?.read()?;
        Ok(values.into_iter().map(f64::from).collect())
    }

    /// The size of something on the device, which counts with 32 bits.
    pub fn count(value: usize) -> Result<u32, Error> {
        u32::try_from(value).map_err(|_| Error::ImageTooLarge)
    }

    /// An empty list of work for the device.
    pub fn commands(&self) -> Commands {
        self.device.commands()
    }

    /// Runs one kernel.
    pub fn run(&self, kernel: Invocation, size: impl Into<Dispatch>) -> Result<(), Error> {
        self.device.run(kernel, size)?;
        Ok(())
    }
}
