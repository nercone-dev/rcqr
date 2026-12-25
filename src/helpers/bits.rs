use crate::error::Error;

/// Collects unsigned integers of up to 32 bits, most significant bit first.
#[derive(Clone, Debug, Default)]
pub struct BitWriter {
    bytes: Vec<u8>,
    length: usize,
}

impl BitWriter {
    pub fn new() -> BitWriter {
        BitWriter::default()
    }

    /// The number of bits written.
    pub fn len(&self) -> usize {
        self.length
    }

    pub fn is_empty(&self) -> bool {
        self.length == 0
    }

    pub fn write(&mut self, value: u32, width: u32) -> Result<(), Error> {
        if width > 32 || u64::from(value) >> width != 0 {
            return Err(Error::BitWidth);
        }
        for i in (0..width).rev() {
            if self.length % 8 == 0 {
                self.bytes.push(0);
            }
            let bit = (value >> i & 1) as u8;
            self.bytes[self.length / 8] |= bit << (7 - self.length % 8);
            self.length += 1;
        }
        Ok(())
    }

    /// The bits as bytes; the last byte is filled with zeros.
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

/// Reads unsigned integers of up to 32 bits, most significant bit first.
#[derive(Clone, Debug)]
pub struct BitReader<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8]) -> BitReader<'a> {
        BitReader { data, position: 0 }
    }

    /// The number of bits left.
    pub fn remaining(&self) -> usize {
        self.data.len() * 8 - self.position
    }

    pub fn read(&mut self, width: u32) -> Result<u32, Error> {
        if width > 32 {
            return Err(Error::BitWidth);
        }
        if width as usize > self.remaining() {
            return Err(Error::EndOfData);
        }
        let mut value = 0;
        for i in self.position..self.position + width as usize {
            value = value << 1 | u32::from(self.data[i / 8] >> (7 - i % 8) & 1);
        }
        self.position += width as usize;
        Ok(value)
    }
}
