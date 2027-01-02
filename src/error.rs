use std::fmt;

/// Every failure the RCQR library can report.
///
/// The messages are those of the Python implementation's `ValueError`s,
/// except for failures of the device, which only this implementation has.
/// No variant allocates, so attempts that fail (the common case while a
/// symbol is being searched for) cost nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A Reed-Solomon block is longer than the field allows, or shorter than its check symbols.
    BlockLength,
    /// An erasure is outside its block or given twice.
    ErasurePosition,
    /// A block has more errors than its check symbols can correct.
    TooManyErrors,
    /// An integer does not fit in its bit width.
    BitWidth,
    /// The data ends inside a segment.
    EndOfData,
    /// Points do not define a homography.
    Homography,
    /// A point maps to infinity.
    Infinity,
    /// Pixel data does not have the length its size implies.
    ImageData,
    /// The image is not a PNG image.
    NotPNG,
    /// The PNG image is damaged.
    InvalidPNG,
    /// The image has too many pixels.
    ImageTooLarge,
    /// A segment has a number or data that its mode does not allow.
    Segment,
    /// A character outside the numeric mode.
    Numeric,
    /// A character outside the alphanumeric mode.
    Alphanumeric,
    /// A character outside the Kanji mode.
    Kanji,
    /// A mode indicator that the standard does not define.
    ModeIndicator,
    /// Bytes that are invalid in their character set.
    Text,
    /// An ECI designator whose character set is not supported.
    CharacterSet(u32),
    /// The QR code version is not 1 to 40.
    Version,
    /// The mask is not 0 to 7.
    Mask,
    /// The number of modules is not that of a QR code.
    SymbolSize,
    /// The data does not fit in the symbol.
    Capacity,
    /// Neither copy of the format information can be read.
    FormatInformation,
    /// A block of the symbol has too many errors.
    Uncorrectable,
    /// The colors of a palette cannot be told apart.
    Palette,
    /// The symbol does not show the colors of its layers.
    Calibration,
    /// The module size is 0.
    ModuleSize,
    /// The image shows no symbol.
    NotFound,
    /// The device that computes, or the program for an image, has too little memory.
    OutOfMemory,
    /// The device that computes is missing or failed.
    Device,
    /// The environment variable `MIBRI_BACKEND` names no backend.
    Backend,
}

impl Error {
    /// Whether this says nothing about the input, but that the device failed.
    pub fn is_of_device(&self) -> bool {
        matches!(self, Error::OutOfMemory | Error::Device | Error::Backend)
    }
}

impl From<mibri::Error> for Error {
    fn from(error: mibri::Error) -> Error {
        match error {
            mibri::Error::OutOfMemory(_) => Error::OutOfMemory,
            _ => Error::Device,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Error::BlockLength => "Reed-Solomon block is too long",
            Error::ErasurePosition => "invalid erasure position",
            Error::TooManyErrors => "too many errors",
            Error::BitWidth => "value does not fit in the bit width",
            Error::EndOfData => "unexpected end of data",
            Error::Homography => "the points do not define a homography",
            Error::Infinity => "the point maps to infinity",
            Error::ImageData => "image data does not match its size",
            Error::NotPNG => "not a PNG image",
            Error::InvalidPNG => "invalid PNG image",
            Error::ImageTooLarge => "image is too large",
            Error::Segment => "Invalid segment",
            Error::Numeric => "Invalid numeric character",
            Error::Alphanumeric => "Invalid alphanumeric character",
            Error::Kanji => "Invalid Kanji character",
            Error::ModeIndicator => "Unknown mode indicator",
            Error::Text => "Invalid text",
            Error::CharacterSet(designator) => {
                return write!(f, "Unsupported character set: ECI {designator}");
            }
            Error::Version => "QR code version must be 1 to 40",
            Error::Mask => "Mask must be 0 to 7",
            Error::SymbolSize => "Invalid symbol size",
            Error::Capacity => "Data does not fit in the symbol",
            Error::FormatInformation => "Format information cannot be read",
            Error::Uncorrectable => "Too many errors to correct",
            Error::Palette => "Palette colors cannot be told apart",
            Error::Calibration => "Symbol does not show the layer colors",
            Error::ModuleSize => "Module size must be 1 or greater",
            Error::NotFound => "No symbol found",
            Error::OutOfMemory => "There is too little memory",
            Error::Device => "The device that computes is missing or failed",
            Error::Backend => "MIBRI_BACKEND must be cpu, metal, vulkan, cuda or hip",
        })
    }
}

impl std::error::Error for Error {}
