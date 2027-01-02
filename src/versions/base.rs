use crate::error::Error;
use crate::helpers::{Grid, QRCode, QRLocation, QRView, RGB, Raster};

/// What every RCQR version reports about a symbol it has read.
pub trait RCQRReading {
    /// The QR code in the symbol, with its errors corrected.
    fn code(&self) -> &QRCode;
    /// Whether the colored layers were read; `false` for an ordinary QR code.
    fn layered(&self) -> bool;
    /// Where the symbol is in the image; `None` if it was read from the
    /// colors of its modules.
    fn location(&self) -> Option<&QRLocation>;
    /// The text in the symbol.
    fn text(&self) -> Result<String, Error>;
    /// The same reading for an image of which the one that was read is the part
    /// that begins at (`x`, `y`).
    fn moved(self, x: f64, y: f64) -> Self
    where
        Self: Sized;
}

/// The interface every RCQR version implements.
///
/// Each version defines its own layers and colors; what they share is that a
/// symbol is a QR code with colored layers behind it, which can be drawn and
/// read back.
pub trait RCQRBase: Sized {
    /// The version of the specification, as in `spec/v<VERSION>.md`.
    const VERSION: u32;
    type Reading: RCQRReading + Sized;

    fn from_text(text: &str) -> Result<Self, Error>;
    /// Reads the symbol in an image.
    fn read(raster: &Raster) -> Result<Self::Reading, Error>;
    /// Reads all symbols in an image; none give an empty vector.
    fn read_all(raster: &Raster) -> Result<Vec<Self::Reading>, Error>;
    /// The same as [`Self::read`], but a symbol that cannot be read in the pixels as they are is only
    /// looked for in these views. A version that knows none reads as always.
    fn read_in(raster: &Raster, _views: &[QRView]) -> Result<Self::Reading, Error> {
        Self::read(raster)
    }
    /// The same as [`Self::read_all`], with such views.
    fn read_all_in(raster: &Raster, _views: &[QRView]) -> Result<Vec<Self::Reading>, Error> {
        Self::read_all(raster)
    }
    /// Reads a symbol from the color of each of its modules.
    fn read_colors(colors: &Grid<RGB>) -> Result<Self::Reading, Error>;
    fn code(&self) -> &QRCode;
    /// The color of each module.
    fn colors(&self) -> Result<Grid<RGB>, Error>;
    fn to_svg(&self) -> String;
    fn to_raster(&self) -> Result<Raster<'static>, Error>;
}
