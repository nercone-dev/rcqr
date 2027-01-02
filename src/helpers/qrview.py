from __future__ import annotations

from typing import ClassVar, List, Optional, Tuple

from .light import Light
from .luma import Luma
from .qrcode import QRCode
from .raster import Raster

class QRView:
    """A way to look at an image that shows QR codes which cannot be found in
    its pixels as they are.

    The image is made half as large halvings times. That takes away noise,
    and brings modules that are large, but blurred, to a size at which they
    can be sharpened. Then it is either sharpened and made twice as large,
    for small and for blurred modules, or softened, for noise. All have the
    same contrast everywhere, so that neither shadows nor lamps hide a symbol.
    """

    # Those that are used if nobody chooses others. The first ones take the least time for what
    # they find, and the last one takes more than the others together.
    ALL: ClassVar[Tuple[QRView, ...]]
    # The thresholds for each polarity (True if dark modules are lighter). In light, rather than in
    # sRGB values, layers on a bright background reach beyond the middle, and those on a dark one
    # stay far below it.
    THRESHOLDS: ClassVar[Tuple[Tuple[float, bool], ...]] = (
        (0.58, False), (0.45, True), (0.45, False), (0.3, True), (0.72, False), (0.6, True))
    # Modules of more pixels of a view are seen as well in one that is smaller.
    MOST_MODULE: ClassVar[float] = 8.0
    __slots__ = ("halvings", "sharp")

    def __init__(self, halvings: int, sharp: bool) -> None:
        if halvings < 0:
            raise ValueError("halvings must not be negative")
        self.halvings: int = halvings
        self.sharp: bool = sharp

    @property
    def scale(self) -> float:
        """How many pixels of the image a pixel of the view is wide."""
        return 2.0 ** self.halvings / (2 if self.sharp else 1)

    def suits(self, module: float) -> bool:
        """Whether symbols with modules of so many pixels of the image are seen
        better that way than in views that take less time. The last ones are
        for all that are larger, too."""
        return self.halvings == 2 or module / self.scale <= self.MOST_MODULE

    @property
    def least_module(self) -> float:
        """The smallest modules that are looked for, in pixels of the view."""
        return 2.0 if self.sharp else 1.0

    @property
    def step(self) -> int:
        """Every so many rows are searched. Those of a view that was made larger show little that is new."""
        return 2 if self.sharp else 1

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, QRView):
            return NotImplemented
        return (self.halvings, self.sharp) == (other.halvings, other.sharp)

    def __hash__(self) -> int:
        return hash((self.halvings, self.sharp))

    def __repr__(self) -> str:
        return f"QRView({self.halvings}, {self.sharp})"

QRView.ALL = (QRView(0, False), QRView(1, True), QRView(1, False), QRView(2, True), QRView(2, False), QRView(0, True))

class QRViews:
    """Makes the views of one image. What several of them need is made once."""

    __slots__ = ("luma", "levels")

    def __init__(self, luma: Luma) -> None:
        self.luma: Luma = luma
        # The image made half as large 0, 1, ... times.
        self.levels: List[Light] = []

    def look(self, view: QRView) -> Optional[Luma]:
        """The image seen that way; None if it would be too small for a
        symbol, or larger than an image may be."""
        width, height = self.luma.width >> view.halvings, self.luma.height >> view.halvings
        # At the size that it has before it is made twice as large.
        if min(width, height) < QRCode.MIN_SIZE or width * height * (4 if view.sharp else 1) > Raster.MAX_PIXELS:
            return None
        while len(self.levels) <= view.halvings:
            self.levels.append(self.levels[-1].halved() if self.levels else Light.from_luma(self.luma))
        light = self.levels[view.halvings]
        soft = light.softened()
        if not view.sharp:
            return soft.evened(soft)
        # The range is that of the image as it is: what sharpening adds to edges goes beyond it.
        return light.sharpened(soft).evened(soft).doubled()
