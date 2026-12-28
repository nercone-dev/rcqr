use std::ops::Deref;
use std::sync::OnceLock;

use mibri::Buffer;
use mibri::kernel::Element;

use crate::error::Error;
use crate::helpers::Processor;

/// Data that the device can use, too: its copy there is made when it is first
/// needed, and then kept.
#[derive(Clone, Debug)]
pub struct Mirrored<T> {
    data: Vec<T>,
    buffer: OnceLock<Buffer<T>>,
}

impl<T: Element> Mirrored<T> {
    pub fn new(data: Vec<T>) -> Mirrored<T> {
        Mirrored {
            data,
            buffer: OnceLock::new(),
        }
    }

    /// The contents of a buffer, which nothing may change any more.
    pub fn from_buffer(buffer: Buffer<T>) -> Result<Mirrored<T>, Error> {
        Ok(Mirrored {
            data: buffer.read()?,
            buffer: OnceLock::from(buffer),
        })
    }

    /// The copy on the shared [`Processor`].
    pub fn buffer(&self) -> Result<&Buffer<T>, Error> {
        if let Some(buffer) = self.buffer.get() {
            return Ok(buffer);
        }
        let buffer = Processor::shared()?.upload(&self.data)?;
        Ok(self.buffer.get_or_init(|| buffer))
    }
}

impl<T> Deref for Mirrored<T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.data
    }
}

/// Whether the data are the same, wherever there are copies of it.
impl<T: PartialEq> PartialEq for Mirrored<T> {
    fn eq(&self, other: &Mirrored<T>) -> bool {
        self.data == other.data
    }
}

impl<T: Eq> Eq for Mirrored<T> {}
