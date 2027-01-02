from .helpers import QRCode, QRErrorCorrection, QRSegment, Raster
from .versions import RCQR1, RCQR1Palette, RCQR1Reading, RCQRBase, RCQRReading, RCQRSight, RCQRTracker

# The latest version. Code that must keep one version's behaviour across
# releases should name that version (RCQR1, RCQR1Palette) instead.
RCQR = RCQR1
RCQRPalette = RCQR1Palette

__all__ = ["RCQRBase", "RCQRReading", "RCQRSight", "RCQRTracker", "RCQR1", "RCQR1Palette", "RCQR1Reading", "RCQR", "RCQRPalette", "QRCode",
           "QRErrorCorrection", "QRSegment", "Raster"]
