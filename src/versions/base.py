from __future__ import annotations

from abc import ABC, abstractmethod
from typing import ClassVar, List, Optional, Sequence

from ..helpers import QRCode, QRLocation, Raster
from ..helpers.raster import RGB

class RCQRReading(ABC):
    """What every RCQR version reports about a symbol it has read."""

    __slots__ = ()

    @property
    @abstractmethod
    def code(self) -> QRCode:
        """The QR code in the symbol, with its errors corrected."""

    @property
    @abstractmethod
    def layered(self) -> bool:
        """Whether the colored layers were read; False for an ordinary QR code."""

    @property
    @abstractmethod
    def location(self) -> Optional[QRLocation]:
        """Where the symbol is in the image; None if it was read from the
        colors of its modules."""

    @property
    @abstractmethod
    def text(self) -> str:
        """The text in the symbol."""

    @abstractmethod
    def moved(self, x: float, y: float) -> RCQRReading:
        """The same reading for an image of which the one that was read is
        the part that begins at (x, y)."""

class RCQRBase(ABC):
    """The interface every RCQR version implements.

    Each version defines its own layers and colors; what they share is that
    a symbol is a QR code with colored layers behind it, which can be drawn
    and read back.
    """

    VERSION: ClassVar[int]
    __slots__ = ()

    @classmethod
    @abstractmethod
    def from_text(cls, text: str) -> RCQRBase:
        ...

    @classmethod
    @abstractmethod
    def read(cls, raster: Raster) -> RCQRReading:
        """Reads the symbol in an image."""

    @classmethod
    @abstractmethod
    def read_all(cls, raster: Raster) -> Sequence[RCQRReading]:
        """Reads all symbols in an image; none give an empty list."""

    @classmethod
    @abstractmethod
    def read_colors(cls, colors: Sequence[Sequence[RGB]]) -> RCQRReading:
        """Reads a symbol from the color of each of its modules."""

    @property
    @abstractmethod
    def code(self) -> QRCode:
        ...

    @abstractmethod
    def colors(self) -> List[List[RGB]]:
        """The color of each module."""

    @abstractmethod
    def to_svg(self) -> str:
        ...

    @abstractmethod
    def to_raster(self) -> Raster:
        ...
