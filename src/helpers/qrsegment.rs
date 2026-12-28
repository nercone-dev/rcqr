use encoding_rs::SHIFT_JIS;

use crate::error::Error;
use crate::helpers::{BitReader, BitWriter};

/// The kind of a segment; the value is its mode indicator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum QRMode {
    Numeric = 0b0001,
    Alphanumeric = 0b0010,
    StructuredAppend = 0b0011,
    Byte = 0b0100,
    FNC1First = 0b0101,
    ECI = 0b0111,
    Kanji = 0b1000,
    FNC1Second = 0b1001,
}

impl QRMode {
    pub const ALL: [QRMode; 8] = [
        QRMode::Numeric,
        QRMode::Alphanumeric,
        QRMode::StructuredAppend,
        QRMode::Byte,
        QRMode::FNC1First,
        QRMode::ECI,
        QRMode::Kanji,
        QRMode::FNC1Second,
    ];

    pub fn indicator(self) -> u32 {
        u32::from(self as u8)
    }

    pub fn from_indicator(indicator: u32) -> Result<QRMode, Error> {
        Self::ALL
            .into_iter()
            .find(|mode| mode.indicator() == indicator)
            .ok_or(Error::ModeIndicator)
    }

    /// The bits of the character count in a symbol of `version`, for the
    /// modes that have one.
    pub fn count_bits(self, version: usize) -> Option<u32> {
        let widths = match self {
            QRMode::Numeric => [10, 12, 14],
            QRMode::Alphanumeric => [9, 11, 13],
            QRMode::Byte => [8, 16, 16],
            QRMode::Kanji => [8, 10, 12],
            _ => return None,
        };
        Some(match version {
            0..=9 => widths[0],
            10..=26 => widths[1],
            _ => widths[2],
        })
    }
}

/// One segment of the data in a QR code.
///
/// `data` is what the segment carries: ASCII digits (Numeric), ASCII
/// characters (Alphanumeric), any bytes (Byte) or Shift JIS pairs (Kanji).
/// `number` is the value of a segment that carries no data: the ECI
/// designator (ECI), the application indicator (FNC1Second), or the
/// position, count and parity as one 16-bit number (StructuredAppend).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct QRSegment {
    mode: QRMode,
    data: Vec<u8>,
    number: u32,
}

impl QRSegment {
    pub const ALPHANUMERIC: &'static [u8; 45] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
    pub const ECI_LATIN1: [u32; 2] = [1, 3];
    pub const ECI_SHIFT_JIS: u32 = 20;
    pub const ECI_UTF8: u32 = 26;
    pub const ECI_ASCII: u32 = 27;

    /// Fails unless the segment can be written.
    pub fn new(mode: QRMode, data: Vec<u8>, number: u32) -> Result<QRSegment, Error> {
        let limit = match mode {
            QRMode::ECI => 1_000_000,
            QRMode::FNC1Second => 256,
            QRMode::StructuredAppend => 65536,
            _ => 1,
        };
        if number >= limit || (!data.is_empty() && mode.count_bits(1).is_none()) {
            return Err(Error::Segment);
        }
        match mode {
            QRMode::Numeric if !data.iter().all(u8::is_ascii_digit) => return Err(Error::Numeric),
            QRMode::Alphanumeric if !data.iter().all(|b| Self::ALPHANUMERIC.contains(b)) => {
                return Err(Error::Alphanumeric);
            }
            QRMode::Kanji => {
                if data.len() % 2 != 0 {
                    return Err(Error::Kanji);
                }
                for &[first, second] in data.as_chunks().0 {
                    Self::kanji_value(first, second)?;
                }
            }
            _ => {}
        }
        Ok(QRSegment { mode, data, number })
    }

    /// The 13-bit value of a Shift JIS pair.
    pub fn kanji_value(high: u8, low: u8) -> Result<u32, Error> {
        let pair = u32::from(high) << 8 | u32::from(low);
        let base = match pair {
            0x8140..=0x9FFC => 0x8140,
            0xE040..=0xEBBF => 0xC140,
            _ => return Err(Error::Kanji),
        };
        if !(0x40..=0xFC).contains(&low) || low == 0x7F {
            return Err(Error::Kanji);
        }
        let pair = pair - base;
        Ok((pair >> 8) * 0xC0 + (pair & 0xFF))
    }

    pub fn numeric(text: &str) -> Result<QRSegment, Error> {
        Self::new(QRMode::Numeric, text.as_bytes().to_vec(), 0)
    }

    pub fn alphanumeric(text: &str) -> Result<QRSegment, Error> {
        Self::new(QRMode::Alphanumeric, text.as_bytes().to_vec(), 0)
    }

    pub fn byte(data: impl Into<Vec<u8>>) -> QRSegment {
        QRSegment {
            mode: QRMode::Byte,
            data: data.into(),
            number: 0,
        }
    }

    pub fn kanji(text: &str) -> Result<QRSegment, Error> {
        let (data, _, unmappable) = SHIFT_JIS.encode(text);
        if unmappable {
            return Err(Error::Kanji);
        }
        Self::new(QRMode::Kanji, data.into_owned(), 0)
    }

    pub fn eci(designator: u32) -> Result<QRSegment, Error> {
        Self::new(QRMode::ECI, Vec::new(), designator)
    }

    /// The segments for `text`: one in the most compact of the numeric,
    /// alphanumeric and byte modes. Text beyond ASCII is UTF-8, announced by
    /// an ECI segment.
    pub fn for_text(text: &str) -> Vec<QRSegment> {
        if !text.is_empty() {
            let compact = Self::numeric(text).or_else(|_| Self::alphanumeric(text));
            if let Ok(segment) = compact {
                return vec![segment];
            }
        }
        let mut out = Vec::new();
        if !text.is_ascii() {
            out.push(QRSegment {
                mode: QRMode::ECI,
                data: Vec::new(),
                number: Self::ECI_UTF8,
            });
        }
        out.push(Self::byte(text));
        out
    }

    pub fn mode(&self) -> QRMode {
        self.mode
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn number(&self) -> u32 {
        self.number
    }

    /// The number of characters.
    pub fn count(&self) -> usize {
        match self.mode {
            QRMode::Kanji => self.data.len() / 2,
            _ => self.data.len(),
        }
    }

    fn alphanumeric_value(byte: u8) -> Result<u32, Error> {
        Self::ALPHANUMERIC
            .iter()
            .position(|&b| b == byte)
            .map(|value| value as u32)
            .ok_or(Error::Alphanumeric)
    }

    /// Appends the segment in the form it has in a symbol of `version`.
    pub fn write(&self, out: &mut BitWriter, version: usize) -> Result<(), Error> {
        out.write(self.mode.indicator(), 4)?;
        if let Some(width) = self.mode.count_bits(version) {
            let count = u32::try_from(self.count()).map_err(|_| Error::Capacity)?;
            out.write(count, width).map_err(|_| Error::Capacity)?;
        }
        match self.mode {
            QRMode::Numeric => {
                for group in self.data.chunks(3) {
                    let value = group
                        .iter()
                        .fold(0, |value, &b| value * 10 + u32::from(b - b'0'));
                    out.write(value, group.len() as u32 * 3 + 1)?;
                }
            }
            QRMode::Alphanumeric => {
                for group in self.data.chunks(2) {
                    let first = Self::alphanumeric_value(group[0])?;
                    match group.get(1) {
                        Some(&second) => {
                            out.write(first * 45 + Self::alphanumeric_value(second)?, 11)?;
                        }
                        None => out.write(first, 6)?,
                    }
                }
            }
            QRMode::Byte => {
                for &b in &self.data {
                    out.write(u32::from(b), 8)?;
                }
            }
            QRMode::Kanji => {
                for &[first, second] in self.data.as_chunks().0 {
                    out.write(Self::kanji_value(first, second)?, 13)?;
                }
            }
            QRMode::ECI => {
                if self.number < 1 << 7 {
                    out.write(self.number, 8)?;
                } else if self.number < 1 << 14 {
                    out.write(0b10 << 14 | self.number, 16)?;
                } else {
                    out.write(0b110 << 21 | self.number, 24)?;
                }
            }
            QRMode::StructuredAppend => out.write(self.number, 16)?,
            QRMode::FNC1Second => out.write(self.number, 8)?,
            QRMode::FNC1First => {}
        }
        Ok(())
    }

    /// Reads the segments in the data codewords of a symbol of `version`.
    pub fn read_all(data: &[u8], version: usize) -> Result<Vec<QRSegment>, Error> {
        let mut reader = BitReader::new(data);
        let mut segments = Vec::new();
        while reader.remaining() >= 4 {
            let indicator = reader.read(4)?;
            if indicator == 0 {
                break;
            }
            let mode = QRMode::from_indicator(indicator)?;
            segments.push(Self::read(&mut reader, mode, version)?);
        }
        Ok(segments)
    }

    /// Reads one segment whose mode indicator has been read.
    pub fn read(
        reader: &mut BitReader<'_>,
        mode: QRMode,
        version: usize,
    ) -> Result<QRSegment, Error> {
        let mut count = match mode.count_bits(version) {
            Some(width) => reader.read(width)?,
            None => 0,
        };
        let mut data = Vec::new();
        let mut number = 0;
        match mode {
            QRMode::Numeric => {
                while count > 0 {
                    let digits = count.min(3);
                    let value = reader.read(digits * 3 + 1)?;
                    if value >= 10u32.pow(digits) {
                        return Err(Error::Numeric);
                    }
                    for i in (0..digits).rev() {
                        data.push(b'0' + (value / 10u32.pow(i) % 10) as u8);
                    }
                    count -= digits;
                }
            }
            QRMode::Alphanumeric => {
                while count > 0 {
                    let characters = count.min(2);
                    let value = reader.read(if characters == 2 { 11 } else { 6 })?;
                    if value >= 45u32.pow(characters) {
                        return Err(Error::Alphanumeric);
                    }
                    if characters == 2 {
                        data.push(Self::ALPHANUMERIC[(value / 45) as usize]);
                    }
                    data.push(Self::ALPHANUMERIC[(value % 45) as usize]);
                    count -= characters;
                }
            }
            QRMode::Byte => {
                for _ in 0..count {
                    data.push(reader.read(8)? as u8);
                }
            }
            QRMode::Kanji => {
                for _ in 0..count {
                    let value = reader.read(13)?;
                    let pair = ((value / 0xC0) << 8) | (value % 0xC0);
                    let pair = pair + if pair < 0x1F00 { 0x8140 } else { 0xC140 };
                    // The largest value, 0x1FFF, gives less than 0x10000.
                    data.extend_from_slice(&(pair as u16).to_be_bytes());
                }
            }
            QRMode::ECI => {
                number = reader.read(8)?;
                if number & 0x80 == 0 {
                } else if number & 0x40 == 0 {
                    number = (number & 0x3F) << 8 | reader.read(8)?;
                } else if number & 0x20 == 0 {
                    number = (number & 0x1F) << 16 | reader.read(16)?;
                } else {
                    return Err(Error::Segment);
                }
            }
            QRMode::StructuredAppend => number = reader.read(16)?,
            QRMode::FNC1Second => number = reader.read(8)?,
            QRMode::FNC1First => {}
        }
        Self::new(mode, data, number)
    }

    /// The text of `segments`.
    ///
    /// Bytes are read in the character set of the last ECI segment before
    /// them. Without one they are UTF-8 if valid as such and ISO 8859-1
    /// otherwise. Fails for bytes that are invalid in the announced
    /// character set, or if that set is not supported.
    pub fn text_of(segments: &[QRSegment]) -> Result<String, Error> {
        // Bytes of consecutive segments are joined, as a character may span them.
        let mut runs: Vec<(Option<u32>, Vec<u8>)> = Vec::new();
        let mut charset = None;
        let mut fnc1 = false;
        for segment in segments {
            match segment.mode {
                QRMode::ECI => charset = Some(segment.number),
                QRMode::FNC1First | QRMode::FNC1Second => fnc1 = true,
                QRMode::StructuredAppend => {}
                mode => {
                    let key = match mode {
                        QRMode::Kanji => Some(Self::ECI_SHIFT_JIS),
                        _ => charset,
                    };
                    if runs.last().is_none_or(|(last, _)| *last != key) {
                        runs.push((key, Vec::new()));
                    }
                    if let Some((_, run)) = runs.last_mut() {
                        if fnc1 && mode == QRMode::Alphanumeric {
                            Self::extend_fnc1(run, &segment.data);
                        } else {
                            run.extend_from_slice(&segment.data);
                        }
                    }
                }
            }
        }
        let mut out = String::new();
        for (charset, data) in &runs {
            out.push_str(&Self::decode_bytes(data, *charset)?);
        }
        Ok(out)
    }

    /// Appends alphanumeric data of a symbol with FNC1, in which "%" stands
    /// for the separator (GS) and "%%" for "%".
    fn extend_fnc1(run: &mut Vec<u8>, data: &[u8]) {
        let mut bytes = data.iter().copied().peekable();
        while let Some(b) = bytes.next() {
            run.push(if b != b'%' {
                b
            } else if bytes.next_if_eq(&b'%').is_some() {
                b'%'
            } else {
                0x1D
            });
        }
    }

    /// The text of `data` in the character set of an ECI designator (`None`: none given).
    pub fn decode_bytes(data: &[u8], charset: Option<u32>) -> Result<String, Error> {
        let latin1 = || data.iter().map(|&b| char::from(b)).collect();
        let utf8 = std::str::from_utf8(data).map(str::to_owned);
        match charset {
            None => Ok(utf8.unwrap_or_else(|_| latin1())),
            Some(n) if Self::ECI_LATIN1.contains(&n) => Ok(latin1()),
            Some(Self::ECI_SHIFT_JIS) => SHIFT_JIS
                .decode_without_bom_handling_and_without_replacement(data)
                .map(|text| text.into_owned())
                .ok_or(Error::Text),
            Some(Self::ECI_UTF8) => utf8.map_err(|_| Error::Text),
            Some(Self::ECI_ASCII) if data.is_ascii() => utf8.map_err(|_| Error::Text),
            Some(Self::ECI_ASCII) => Err(Error::Text),
            Some(n) => Err(Error::CharacterSet(n)),
        }
    }
}
