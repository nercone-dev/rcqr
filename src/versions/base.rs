use crate::error::Error;
use crate::helpers::{Grid, QRCode, RGB, Raster};

/// What every RCQR version reports about a symbol it has read.
pub trait RCQRReading {
    /// The QR code in the symbol, with its errors corrected.
    fn code(&self) -> &QRCode;
    /// Whether the colored layers were read; `false` for an ordinary QR code.
    fn layered(&self) -> bool;
    /// The text in the symbol.
    fn text(&self) -> Result<String, Error>;
}

/// The interface every RCQR version implements.
///
/// Each version defines its own layers and colors; what they share is that a
/// symbol is a QR code with colored layers behind it, which can be drawn and
/// read back.
pub trait RCQRBase: Sized {
    /// The version of the specification, as in `spec/v<VERSION>.md`.
    const VERSION: u32;
    type Reading: RCQRReading;

    fn from_text(text: &str) -> Result<Self, Error>;
    /// Reads the symbol in an image.
    fn read(raster: &Raster) -> Result<Self::Reading, Error>;
    /// Reads a symbol from the color of each of its modules.
    fn read_colors(colors: &Grid<RGB>) -> Result<Self::Reading, Error>;
    fn code(&self) -> &QRCode;
    /// The color of each module.
    fn colors(&self) -> Grid<RGB>;
    fn to_svg(&self) -> String;
    fn to_raster(&self) -> Result<Raster, Error>;
}
