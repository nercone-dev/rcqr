use crate::error::Error;
use crate::helpers::{Light, Luma, QRCode, Raster};

/// A way to look at an image that shows QR codes which cannot be found in its pixels as they are.
///
/// All have the same contrast everywhere, so that neither shadows nor lamps hide a symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct QRView {
    /// How often the image is made half as large. That takes away noise, and brings modules that
    /// are large, but blurred, to a size at which they can be sharpened.
    pub halvings: u32,
    /// Whether it is sharpened and then made twice as large, for small and for blurred modules,
    /// rather than softened, for noise.
    pub sharp: bool,
}

impl QRView {
    /// Those that are used if nobody chooses others. The first ones take the least time for what
    /// they find, and the last one takes more than the others together.
    pub const ALL: [QRView; 6] = [
        QRView { halvings: 0, sharp: false },
        QRView { halvings: 1, sharp: true },
        QRView { halvings: 1, sharp: false },
        QRView { halvings: 2, sharp: true },
        QRView { halvings: 2, sharp: false },
        QRView { halvings: 0, sharp: true },
    ];
    /// The thresholds for each polarity (`true` if dark modules are lighter). In light, rather than
    /// in sRGB values, layers on a bright background reach beyond the middle, and those on a
    /// dark one stay far below it.
    pub const THRESHOLDS: [(f64, bool); 6] = [(0.58, false), (0.45, true), (0.45, false), (0.3, true), (0.72, false), (0.6, true)];

    /// Modules of more pixels of a view are seen as well in one that is smaller.
    const MOST_MODULE: f64 = 8.0;

    /// How many pixels of the image a pixel of the view is wide.
    pub fn scale(&self) -> f64 {
        f64::from(self.halvings).exp2() / if self.sharp { 2.0 } else { 1.0 }
    }

    /// Whether symbols with modules of so many pixels of the image are seen better that way than in
    /// views that take less time. The last ones are for all that are larger, too.
    pub fn suits(&self, module: f64) -> bool {
        self.halvings == 2 || module / self.scale() <= Self::MOST_MODULE
    }

    /// The smallest modules that are looked for, in pixels of the view.
    pub fn least_module(&self) -> f64 {
        if self.sharp { 2.0 } else { 1.0 }
    }

    /// Every so many rows are searched. Those of a view that was made larger show little that is new.
    pub fn step(&self) -> usize {
        if self.sharp { 2 } else { 1 }
    }
}

/// Makes the views of one image. What several of them need is made once.
#[derive(Clone, Debug)]
pub struct QRViews {
    luma: Luma,
    /// The image made half as large 0, 1, ... times.
    levels: Vec<Light>,
}

impl QRViews {
    pub fn new(luma: Luma) -> QRViews {
        QRViews { luma, levels: Vec::new() }
    }

    /// The image seen that way; `None` if it would be too small for a symbol, or larger than an image may be.
    pub fn look(&mut self, view: QRView) -> Result<Option<Luma>, Error> {
        let halvings = view.halvings as usize;
        let size = |length: usize| length.checked_shr(view.halvings).unwrap_or(0);
        let (width, height) = (size(self.luma.width()), size(self.luma.height()));
        // At the size that it has before it is made twice as large.
        let pixels = (width * height).saturating_mul(if view.sharp { 4 } else { 1 });
        if width.min(height) < QRCode::MIN_SIZE || pixels > Raster::MAX_PIXELS {
            return Ok(None);
        }
        while self.levels.len() <= halvings {
            let light = match self.levels.last() {
                Some(light) => light.halved()?,
                None => Light::from_luma(&self.luma)?,
            };
            self.levels.push(light);
        }
        let light = &self.levels[halvings];
        // All of these can be large, so each is freed as soon as the next one is there.
        let soft = light.softened()?;
        if !view.sharp {
            return soft.evened(&soft).map(Some);
        }
        // The range is that of the image as it is: what sharpening adds to edges goes beyond it.
        let even = light.sharpened(&soft)?.evened(&soft)?;
        drop(soft);
        even.doubled().map(Some)
    }
}
