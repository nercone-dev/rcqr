from __future__ import annotations

import math
from operator import index
from typing import Any, ClassVar, Dict, List, Optional, Sequence, Set, Tuple

from ..helpers import Light, QRCode, QRErrorCorrection, QRLocation, QRLocator, QRPatch, QRSegment, QRView, Raster
from ..helpers.qrpatch import LinearRGB
from ..helpers.raster import RGB
from .base import RCQRBase, RCQRReading

Scaled = Tuple[int, int, int]

class RCQR1Palette:
    """The colors of a symbol: the front (dark modules of the QR code), the
    background, and the three layers from the bottom up (red, green, blue).

    A layer is given by the color it is painted with at half opacity.
    """

    LAYERS: ClassVar[int] = 3
    # Composites are exact in eighths, as three layers halve a color three times.
    SCALE: ClassVar[int] = 8
    # The contrast ratio up to which ordinary readers can be expected to work
    # (spec/v1.md section 4).
    MAX_RATIO: ClassVar[float] = 1 / 3
    # What every palette has to keep (spec/v1.md section 4).
    RATIO_LIMIT: ClassVar[float] = 2 / 3
    MIN_DISTANCE: ClassVar[int] = 12

    DARK: ClassVar[RCQR1Palette]
    LIGHT: ClassVar[RCQR1Palette]
    VIVID: ClassVar[RCQR1Palette]

    __slots__ = ("front", "background", "layers")

    def __init__(self, front: RGB, background: RGB, layers: Sequence[RGB]) -> None:
        self.front: RGB = self.checked(front)
        self.background: RGB = self.checked(background)
        self.layers: Tuple[RGB, ...] = tuple(self.checked(layer) for layer in layers)
        if len(self.layers) != self.LAYERS:
            raise ValueError("Invalid palette")
        colors = [*self.composites(), tuple(value * self.SCALE for value in self.front)]
        limit = (self.MIN_DISTANCE * self.SCALE) ** 2
        if (not all(0 < ratio <= self.RATIO_LIMIT for ratio in self.ratios()[1:])
                or any(sum((x - y) ** 2 for x, y in zip(a, b)) < limit for i, a in enumerate(colors) for b in colors[:i])):
            raise ValueError("Palette colors cannot be told apart")

    @staticmethod
    def checked(color: Any) -> RGB:
        """color as three plain integers, from any sequence of integers of 0 to 255."""
        try:
            r, g, b = (index(value) for value in color)
        except (TypeError, ValueError):
            raise ValueError("Invalid color") from None
        if not (0 <= r <= 255 and 0 <= g <= 255 and 0 <= b <= 255):
            raise ValueError("Invalid color")
        return r, g, b

    def composite(self, layers: int) -> Scaled:
        """The color where the layers in the bit set layers (1 red, 2 green,
        4 blue) lie on the background, in units of 1/8."""
        color = [value * self.SCALE for value in self.background]
        for i, layer in enumerate(self.layers):
            if layers >> i & 1:
                color = [(c + v * self.SCALE) // 2 for c, v in zip(color, layer)]
        return color[0], color[1], color[2]

    def composites(self) -> List[Scaled]:
        """The composite of every set of layers, by bit set."""
        return [self.composite(layers) for layers in range(1 << self.LAYERS)]

    def color(self, layers: int) -> RGB:
        """The composite of layers rounded to 8 bits."""
        r, g, b = ((value + self.SCALE // 2) // self.SCALE for value in self.composite(layers))
        return r, g, b

    def ratios(self) -> List[float]:
        """For each composite, how far its luma is on the way from the background to the front."""
        def luma(color: Sequence[int]) -> int:
            return 299 * color[0] + 587 * color[1] + 114 * color[2]

        background = luma(self.background) * self.SCALE
        span = luma(self.front) * self.SCALE - background
        if span == 0:
            raise ValueError("Palette colors cannot be told apart")
        return [(luma(color) - background) / span for color in self.composites()]

    @property
    def compatible(self) -> bool:
        """Whether the contrast suffices for ordinary QR code readers (spec/v1.md section 4)."""
        return max(self.ratios()) <= self.MAX_RATIO

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, RCQR1Palette):
            return NotImplemented
        return (self.front, self.background, self.layers) == (other.front, other.background, other.layers)

    def __hash__(self) -> int:
        return hash((self.front, self.background, self.layers))

    def __repr__(self) -> str:
        return f"RCQR1Palette({self.front}, {self.background}, {list(self.layers)})"

RCQR1Palette.DARK = RCQR1Palette((255, 255, 255), (24, 24, 24), [(210, 51, 55), (75, 143, 92), (76, 113, 174)])
RCQR1Palette.LIGHT = RCQR1Palette((24, 24, 24), (255, 255, 255), [(255, 106, 103), (130, 216, 149), (128, 177, 255)])
RCQR1Palette.VIVID = RCQR1Palette((255, 255, 255), (24, 24, 24), [(255, 79, 84), (114, 212, 138), (114, 167, 255)])

class RCQR1References:
    """The colors a reader expects, measured in the symbol itself.

    front and composites are in units of 1/8. limit is the squared distance
    at which a color counts as entirely different: at least that between the
    two closest references (see with_noise).
    """

    __slots__ = ("front", "composites", "limit")

    # Two references closer than this (in 8-bit units) cannot be told apart.
    MIN_DISTANCE: ClassVar[int] = 6
    # The noise is the squared distance that this share (in percent) of the
    # modules keeps to its nearest reference; limit is at least NOISE_FACTOR times that.
    NOISE_PERCENTILE: ClassVar[int] = 50
    NOISE_FACTOR: ClassVar[int] = 16

    def __init__(self, front: Scaled, composites: Sequence[Scaled]) -> None:
        self.front: Scaled = front
        self.composites: Tuple[Scaled, ...] = tuple(composites)
        colors = [front, *composites]
        self.limit: int = min(self.distance(a, b) for i, a in enumerate(colors) for b in colors[:i])

    @staticmethod
    def distance(a: Sequence[int], b: Sequence[int]) -> int:
        return (a[0] - b[0]) ** 2 + (a[1] - b[1]) ** 2 + (a[2] - b[2]) ** 2

    @classmethod
    def from_primaries(cls, front: RGB, background: RGB, primaries: Sequence[RGB]) -> RCQR1References:
        """The references that follow from the front, the background and the
        three colors of a single layer on the background (spec/v1.md section 5)."""
        scale = RCQR1Palette.SCALE
        composites = []
        for layers in range(1 << len(primaries)):
            color = [value * scale for value in background]
            for i, primary in enumerate(primaries):
                if layers >> i & 1:
                    # Half opacity: c' = (c + layer) / 2, where layer = 2 * primary - background.
                    # The differences from the background are multiples of 8, 4 and 2: exact.
                    color = [p * scale + (c - b * scale) // 2 for c, p, b in zip(color, primary, background)]
            composites.append((color[0], color[1], color[2]))
        return cls((front[0] * scale, front[1] * scale, front[2] * scale), composites)

    @property
    def distinct(self) -> bool:
        return self.limit >= (self.MIN_DISTANCE * RCQR1Palette.SCALE) ** 2

    def with_noise(self, colors: Sequence[Sequence[RGB]]) -> RCQR1References:
        """The same references with a limit that suits the noise in colors.

        In a noisy image the front is still easy to tell from the rest while
        the layers are not. A higher limit lets the clear differences outweigh
        the faint ones; without noise, every module counts the same.
        """
        distances = []
        for row in colors:
            for color in row:
                scaled = [value * RCQR1Palette.SCALE for value in color]
                distances.append(min(self.distance(scaled, reference) for reference in (*self.composites, self.front)))
        noise = sorted(distances)[len(distances) * self.NOISE_PERCENTILE // 100]
        out = type(self)(self.front, self.composites)
        out.limit = max(self.limit, self.NOISE_FACTOR * noise)
        return out

    def costs(self, color: RGB) -> List[int]:
        """The squared distance of a color to each composite and, last, to the front, at most limit."""
        scaled = [value * RCQR1Palette.SCALE for value in color]
        return [min(self.limit, self.distance(scaled, reference)) for reference in (*self.composites, self.front)]

class RCQR1Shades:
    """The colors of a symbol in an image in which noise and blur hide them,
    in proportion to light, and in which directions how much noise there is."""

    # The unit of whitened, of which the noise has so many, and the largest number there.
    UNIT: ClassVar[float] = 256.0
    MOST: ClassVar[float] = 8191.0
    # The squared distance, in units of the noise, at which a color counts as entirely different.
    LIMIT: ClassVar[float] = 25.0
    # The least noise, so that none at all is no exception.
    LEAST_NOISE: ClassVar[float] = 1e-5
    # Modules with the same color from which on that color is measured.
    MIN_MODULES: ClassVar[float] = 8.0
    # Farther from its color than this, in any channel, a module is damaged.
    DAMAGED: ClassVar[float] = 1.0
    __slots__ = ("colors", "whitening")

    def __init__(self, references: RCQR1References) -> None:
        # The composites by bit set, then the front.
        self.colors: List[LinearRGB] = []
        for color in (*references.composites, references.front):
            red, green, blue = [Light.of_srgb(value / RCQR1Palette.SCALE) / QRPatch.BRIGHT for value in color]
            self.colors.append((red, green, blue))
        # Takes differences of colors to those with the same noise in each direction.
        self.whitening: List[List[float]] = [[0.0] * 3 for _ in range(3)]

    def measure(self, colors: Sequence[LinearRGB], looks: Sequence[Tuple[int, float]]) -> None:
        """Measures both in the colors of the modules, by which color each of
        them most likely has, and how certain that is."""
        sums = [[0.0] * 4 for _ in self.colors]
        for color, (look, certainty) in zip(colors, looks):
            sums[look] = [total + certainty * value for total, value in zip(sums[look], (*color, 1.0))]
        for look, (red, green, blue, count) in enumerate(sums):
            if count > self.MIN_MODULES:
                self.colors[look] = (red / count, green / count, blue / count)
        noise = [[0.0] * 3 for _ in range(3)]
        total = 0.0
        for color, (look, certainty) in zip(colors, looks):
            difference = [value - usual for value, usual in zip(color, self.colors[look])]
            if any(abs(value) > self.DAMAGED for value in difference):
                continue
            # Uncertain ones are those with much noise, so they count a little, too.
            weight = max(certainty, 0.05)
            for row, a in zip(noise, difference):
                for i, b in enumerate(difference):
                    row[i] += weight * a * b
            total += weight
        for i, row in enumerate(noise):
            row[:] = [value / max(total, 1.0) for value in row]
            row[i] += self.LEAST_NOISE
        # The inverse of the Cholesky factor of the noise.
        factor = [[0.0] * 3 for _ in range(3)]
        for i in range(3):
            for j in range(i + 1):
                rest = noise[i][j] - sum(factor[i][k] * factor[j][k] for k in range(j))
                factor[i][j] = math.sqrt(max(rest, self.LEAST_NOISE * 1e-3)) if i == j else rest / factor[j][j]
        for column in range(3):
            for i in range(3):
                rest = (1.0 if i == column else 0.0) - sum(factor[i][k] * self.whitening[k][column] for k in range(i))
                self.whitening[i][column] = rest / factor[i][i]

    def whitened(self, color: LinearRGB) -> Scaled:
        """A color in units in which the noise is the same in each direction."""
        red, green, blue = [
            int(min(max(math.floor(sum(a * b for a, b in zip(row, color)) * self.UNIT + 0.5), -self.MOST), self.MOST))
            for row in self.whitening]
        return red, green, blue

class RCQR1Reading(RCQRReading):
    """A symbol that has been read.

    restored is the number of modules whose own color said something else
    than the corrected symbol has there.
    """

    __slots__ = ("_code", "references", "restored", "_location")

    def __init__(self, code: QRCode, references: Optional[RCQR1References], restored: int,
                 location: Optional[QRLocation] = None) -> None:
        self._code: QRCode = code
        self.references: Optional[RCQR1References] = references
        self.restored: int = restored
        self._location: Optional[QRLocation] = location

    @property
    def code(self) -> QRCode:
        return self._code

    @property
    def layered(self) -> bool:
        return self.references is not None

    @property
    def location(self) -> Optional[QRLocation]:
        return self._location

    @property
    def text(self) -> str:
        return self._code.text

    def moved(self, x: float, y: float) -> RCQR1Reading:
        location = None if self._location is None else self._location.moved(x, y)
        return RCQR1Reading(self._code, self.references, self.restored, location)

class RCQR1(RCQRBase):
    """An RCQR as defined by spec/v1.md: a QR code in front of three
    half-transparent layers, each showing the same code flipped.

    The layers are flipped left to right (red), turned by 180 degrees
    (green) and flipped top to bottom (blue).
    """

    VERSION: ClassVar[int] = 1
    # The least number of dark and of light calibration modules (spec/v1.md section 3).
    MIN_CALIBRATION: ClassVar[int] = 4
    DEFAULT_QUIET_ZONE: ClassVar[int] = 4
    DEFAULT_MODULE_SIZE: ClassVar[int] = 8
    __slots__ = ("_code", "palette")

    def __init__(self, code: QRCode, palette: Optional[RCQR1Palette] = None) -> None:
        if not self.calibratable(code.modules):
            raise ValueError("Symbol does not show the layer colors")
        self._code: QRCode = code
        self.palette: RCQR1Palette = palette if palette is not None else RCQR1Palette.DARK

    @classmethod
    def from_text(cls, text: str, palette: Optional[RCQR1Palette] = None,
                  error_correction: QRErrorCorrection = QRErrorCorrection.M,
                  version: Optional[int] = None, mask: Optional[int] = None) -> RCQR1:
        return cls.from_segments(QRSegment.for_text(text), palette, error_correction, version, mask)

    @classmethod
    def from_bytes(cls, data: bytes, palette: Optional[RCQR1Palette] = None,
                   error_correction: QRErrorCorrection = QRErrorCorrection.M,
                   version: Optional[int] = None, mask: Optional[int] = None) -> RCQR1:
        return cls.from_segments([QRSegment.byte(data)], palette, error_correction, version, mask)

    @classmethod
    def from_segments(cls, segments: Sequence[QRSegment], palette: Optional[RCQR1Palette] = None,
                      error_correction: QRErrorCorrection = QRErrorCorrection.M,
                      version: Optional[int] = None, mask: Optional[int] = None) -> RCQR1:
        """The symbol for segments, in the smallest QR code version and with
        the best mask, among those that show the layer colors."""
        for code in QRCode.candidates(segments, error_correction, version, mask):
            if cls.calibratable(code.modules):
                return cls(code, palette)
        raise ValueError("Symbol does not show the layer colors")

    # Structure

    @staticmethod
    def partners(size: int, row: int, column: int) -> Tuple[Tuple[int, int], ...]:
        """The modules that the red, green and blue layers show behind (row, column)."""
        return ((row, size - 1 - column), (size - 1 - row, size - 1 - column), (size - 1 - row, column))

    @staticmethod
    def calibration_modules(size: int) -> List[Tuple[int, int]]:
        """The light modules of the top left finder pattern and its separator.

        There, and at the same places of the other two finder patterns
        counted from their corners, only one layer can be visible.
        """
        return [(row, column) for row in range(8) for column in range(8)
                if max(abs(row - 3), abs(column - 3)) in (2, 4)]

    @classmethod
    def calibratable(cls, modules: Sequence[Sequence[bool]]) -> bool:
        """Whether enough modules behind the finder patterns are dark, and enough light, to measure the colors."""
        size = len(modules)
        dark = sum(modules[size - 1 - row][size - 1 - column] for row, column in cls.calibration_modules(size))
        return cls.MIN_CALIBRATION <= dark <= len(cls.calibration_modules(size)) - cls.MIN_CALIBRATION

    @property
    def code(self) -> QRCode:
        return self._code

    @property
    def size(self) -> int:
        return self._code.size

    def layers(self, row: int, column: int) -> Optional[int]:
        """The bit set of the layers visible at a module (1 red, 2 green, 4 blue); None for the front."""
        modules = self._code.modules
        if modules[row][column]:
            return None
        return sum(modules[r][c] << i for i, (r, c) in enumerate(self.partners(self.size, row, column)))

    def colors(self) -> List[List[RGB]]:
        table = [self.palette.color(layers) for layers in range(1 << RCQR1Palette.LAYERS)]
        out = []
        for row in range(self.size):
            layers = [self.layers(row, column) for column in range(self.size)]
            out.append([self.palette.front if bits is None else table[bits] for bits in layers])
        return out

    # Drawing

    def to_svg(self, quiet_zone: int = DEFAULT_QUIET_ZONE) -> str:
        """The symbol as an SVG image in which one unit is one module."""
        if quiet_zone < 0:
            raise ValueError("Quiet zone must not be negative")
        size = self.size
        modules = self._code.modules
        side = size + quiet_zone * 2
        out = [
            f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{-quiet_zone} {-quiet_zone} {side} {side}" shape-rendering="crispEdges">',
            f'<rect x="{-quiet_zone}" y="{-quiet_zone}" width="{side}" height="{side}" fill="{self.hex(self.palette.background)}"/>',
        ]
        for i, color in enumerate(self.palette.layers):
            grid = []
            for row in range(size):
                places = [self.partners(size, row, column)[i] for column in range(size)]
                grid.append([modules[r][c] for r, c in places])
            out.append(f'<path fill="{self.hex(color)}" fill-opacity="0.5" d="{self.path(grid)}"/>')
        out.append(f'<path fill="{self.hex(self.palette.front)}" d="{self.path(modules)}"/>')
        out.append("</svg>")
        return "\n".join(out) + "\n"

    @staticmethod
    def hex(color: RGB) -> str:
        return "#%02x%02x%02x" % color

    @staticmethod
    def path(grid: Sequence[Sequence[bool]]) -> str:
        """SVG path data that covers the True cells of grid, one outline per group of cells that
        share edges and one per hole in a group. Holes that touch at a corner count as one.

        Outlines keep the cells on their right, so holes run the other way around and stay empty
        under either fill rule.
        """
        def filled(x: int, y: int) -> bool:
            return 0 <= y < len(grid) and 0 <= x < len(grid[y]) and grid[y][x]

        out: List[str] = []
        traced: Set[Tuple[int, int]] = set()
        for top, row in enumerate(grid):
            for left in range(len(row)):
                # Every outline has an upper edge, and the first one found starts at a corner.
                if not filled(left, top) or filled(left, top - 1) or (left, top) in traced:
                    continue
                out.append(f"M{left} {top}")
                x, y, dx, dy, length = left, top, 1, 0, 0
                while True:
                    if dx == 1:
                        traced.add((x, y))
                    x, y, length = x + dx, y + dy, length + 1
                    if not filled(x + (dx - dy - 1) // 2, y + (dx + dy - 1) // 2):
                        turn = (-dy, dx)
                    elif filled(x + (dx + dy - 1) // 2, y + (dy - dx - 1) // 2):
                        turn = (dy, -dx)
                    else:
                        continue
                    if (x, y, *turn) == (left, top, 1, 0):
                        break
                    out.append(f"{'h' if dx else 'v'}{length * (dx + dy)}")
                    (dx, dy), length = turn, 0
                out.append("z")
        return "".join(out)

    def to_raster(self, module_size: int = DEFAULT_MODULE_SIZE, quiet_zone: int = DEFAULT_QUIET_ZONE) -> Raster:
        """The symbol as an image with module_size pixels per module."""
        if quiet_zone < 0:
            raise ValueError("Quiet zone must not be negative")
        if module_size < 1:
            raise ValueError("Module size must be 1 or greater")
        side = (self.size + quiet_zone * 2) * module_size
        if side * side > Raster.MAX_PIXELS:
            raise ValueError("image is too large")
        background = bytes(self.palette.background)
        margin = background * (quiet_zone * module_size)
        blank = background * side * (quiet_zone * module_size)
        rows = []
        for colors in self.colors():
            rows.append((margin + b"".join(bytes(color) * module_size for color in colors) + margin) * module_size)
        return Raster(side, side, blank + b"".join(rows) + blank)

    # Reading

    @classmethod
    def read(cls, raster: Raster) -> RCQR1Reading:
        """Reads the symbol in an image; also reads an ordinary QR code.

        If the image holds several, one of them is read. Raises ValueError
        if none can be read.
        """
        return cls.read_in(raster, QRView.ALL)

    @classmethod
    def read_in(cls, raster: Raster, views: Sequence[QRView]) -> RCQR1Reading:
        """The same as read, but if the symbol cannot be read in the pixels as
        they are, it is only looked for in these views. Fewer of them take
        less time."""
        return QRLocator.read_symbols(raster, False, views, cls._read_at, cls._restore_at)[0]

    @classmethod
    def read_all(cls, raster: Raster) -> List[RCQR1Reading]:
        """All distinct symbols in the image, including copies with the same
        data. An image without a readable symbol gives an empty list."""
        return cls.read_all_in(raster, QRView.ALL)

    @classmethod
    def read_all_in(cls, raster: Raster, views: Sequence[QRView]) -> List[RCQR1Reading]:
        """The same as read_all, but symbols that cannot be read in the pixels
        as they are are only looked for in these views. Fewer of them take
        less time."""
        readings = QRLocator.read_symbols(raster, True, views, cls._read_at, cls._restore_at)

        def position(reading: RCQR1Reading) -> Tuple[float, float, float]:
            assert reading.location is not None
            xs, ys = zip(*reading.location.corners())
            return sum(xs) / 4, sum(ys) / 4, max(ys) - min(ys)

        # Small differences in the estimated centers should not reorder a row.
        readings.sort(key=lambda reading: position(reading)[1])
        start = 0
        while start < len(readings):
            _, y, height = position(readings[start])
            end = start + 1
            while end < len(readings) and position(readings[end])[1] <= y + height / 3:
                end += 1
            readings[start:end] = sorted(readings[start:end], key=lambda reading: position(reading)[0])
            start = end
        return readings

    @classmethod
    def _read_at(cls, colors: List[List[RGB]], location: QRLocation) -> RCQR1Reading:
        reading = cls.read_colors(colors)
        return RCQR1Reading(reading.code, reading.references, reading.restored, location)

    @classmethod
    def _restore_at(cls, patch: QRPatch, location: QRLocation) -> RCQR1Reading:
        reading = cls.read_patch(patch)
        return RCQR1Reading(reading.code, reading.references, reading.restored, location)

    @classmethod
    def read_patch(cls, patch: QRPatch) -> RCQR1Reading:
        """Reads a symbol whose modules have to be taken apart.

        What was learned from the modules that are known suffices for most.
        If the symbol shows layers, the colors that they should have are
        known for all modules as soon as most of their values are, and they
        are learned from again.
        """
        colors = patch.colors()
        function = QRCode.function_modules(QRCode.version_of(patch.size))
        front, light = cls.contrast(colors, function)
        own = cls.threshold(colors, front, light)
        references = cls.calibrate(colors, front, light)
        if references is not None:
            modules, confidence = cls.reconcile(colors, references.with_noise(colors), function, own)
            try:
                code = QRCode.decode(modules, confidence)
                return RCQR1Reading(code, references, cls.differences(own, code.modules))
            except ValueError:
                pass
        try:
            code = QRCode.decode(own, cls.certainty(colors, front, light))
            return RCQR1Reading(code, None, cls.differences(own, code.modules))
        except ValueError:
            if references is None:
                raise
        shades = RCQR1Shades(references)
        limit = int(shades.LIMIT * shades.UNIT ** 2)
        looks = cls.looks(modules, confidence)
        seen = patch.colors_like([[(shades.colors[look], certainty) for look, certainty in row] for row in looks])
        shades.measure([color for row in seen for color in row], [look for row in looks for look in row])
        usual = [shades.whitened(color) for color in shades.colors]
        costs = [[[min(limit, RCQR1References.distance(color, other)) for other in usual]
                  for color in map(shades.whitened, row)] for row in seen]
        modules, confidence = cls.decide(costs, limit, function, own)
        code = QRCode.decode(modules, confidence)
        return RCQR1Reading(code, references, cls.differences(own, code.modules))

    @classmethod
    def looks(cls, modules: Sequence[Sequence[bool]], confidence: Sequence[Sequence[int]]) -> List[List[Tuple[int, float]]]:
        """Which of the references each module has if these are the values of
        all (the last one is the front), and how certain that is, from 0 to 1."""
        size = len(modules)
        out = []
        for row in range(size):
            line = []
            for column in range(size):
                certainty = confidence[row][column]
                look = 1 << RCQR1Palette.LAYERS
                if not modules[row][column]:
                    partners = cls.partners(size, row, column)
                    look = sum(modules[r][c] << layer for layer, (r, c) in enumerate(partners))
                    certainty = min(certainty, *(confidence[r][c] for r, c in partners))
                line.append((look, certainty / QRCode.MAX_CONFIDENCE))
            out.append(line)
        return out

    @staticmethod
    def certainty(colors: Sequence[Sequence[RGB]], front: RGB, light: RGB) -> List[List[int]]:
        """How certain the value of each module is by its own color: not at
        all in the middle between the front and the usual light module, and
        entirely where it is like one of them."""
        total, most = Raster.luma(front) + Raster.luma(light), max(abs(Raster.luma(front) - Raster.luma(light)), 1)
        limit = QRCode.MAX_CONFIDENCE
        return [[min(abs(2 * Raster.luma(color) - total) * limit // most, limit) for color in row] for row in colors]

    @classmethod
    def contrast(cls, colors: Sequence[Sequence[RGB]], function: Sequence[Sequence[Optional[bool]]]) -> Tuple[RGB, RGB]:
        """The usual colors of dark and of light modules, by those whose value is known."""
        dark, light = [[color for row, known in zip(colors, function) for color, is_dark in zip(row, known) if is_dark is value]
                       for value in (True, False)]
        return cls.median(dark), cls.median(light)

    @classmethod
    def read_colors(cls, colors: Sequence[Sequence[RGB]]) -> RCQR1Reading:
        """Reads a symbol from the color of each module, without the quiet zone.

        If the layers cannot be used, the symbol is read as an ordinary QR
        code from its front alone.
        """
        colors = [[RCQR1Palette.checked(color) for color in row] for row in colors]
        size = len(colors)
        function = QRCode.function_modules(QRCode.version_of(size))
        if any(len(row) != size for row in colors):
            raise ValueError("Invalid symbol size")
        front, light = cls.contrast(colors, function)
        own = cls.threshold(colors, front, light)
        references = cls.calibrate(colors, front, light)
        if references is not None:
            modules, confidence = cls.reconcile(colors, references.with_noise(colors), function, own)
            try:
                code = QRCode.decode(modules, confidence)
                return RCQR1Reading(code, references, cls.differences(own, code.modules))
            except ValueError:
                pass
        code = QRCode.decode(own)
        return RCQR1Reading(code, None, cls.differences(own, code.modules))

    @staticmethod
    def median(colors: Sequence[RGB]) -> RGB:
        """The median of each channel."""
        r, g, b = (sorted(channel)[len(colors) // 2] for channel in zip(*colors))
        return r, g, b

    @staticmethod
    def differences(a: Sequence[Sequence[bool]], b: Sequence[Sequence[bool]]) -> int:
        return sum(x != y for left, right in zip(a, b) for x, y in zip(left, right))

    @staticmethod
    def threshold(colors: Sequence[Sequence[RGB]], front: RGB, light: RGB) -> List[List[bool]]:
        """Whether each module is nearer to the front than to the usual light module, by luma."""
        dark, bright = Raster.luma(front), Raster.luma(light)
        return [[abs(Raster.luma(color) - dark) < abs(Raster.luma(color) - bright) for color in row] for row in colors]

    @classmethod
    def calibrate(cls, colors: Sequence[Sequence[RGB]], front: RGB, light: RGB) -> Optional[RCQR1References]:
        """Measures the background and the color of each layer (spec/v1.md
        section 5); None if the symbol shows no layers there."""
        size = len(colors)
        last = size - 1
        places = cls.calibration_modules(size)
        # The corners in the order of the layers they show: red, green, blue.
        corners = [[colors[last - r][c] for r, c in places], [colors[r][c] for r, c in places],
                   [colors[r][last - c] for r, c in places]]
        # A module that looks like the front is damaged. A layer keeps a third
        # of the way from the front (spec/v1.md section 4), so half of that is left for noise.
        dark, bright = Raster.luma(front), Raster.luma(light)
        corners = [[color for color in corner if abs(Raster.luma(color) - dark) * 6 > abs(dark - bright)]
                   for corner in corners]
        if any(len(corner) < 2 * cls.MIN_CALIBRATION for corner in corners):
            return None
        # The first guesses skip a few modules, which may be damaged: the
        # background is farthest from the front, a layer farthest from the background.
        shown = sorted((color for corner in corners for color in corner), key=lambda c: -abs(Raster.luma(c) - dark))
        background = shown[cls.MIN_CALIBRATION + 1]
        primaries = [sorted(corner, key=lambda c: -RCQR1References.distance(c, background))[cls.MIN_CALIBRATION // 2]
                     for corner in corners]
        for _ in range(4):
            plain: List[RGB] = []
            tinted: List[List[RGB]] = [[], [], []]
            for i, corner in enumerate(corners):
                for color in corner:
                    if RCQR1References.distance(color, primaries[i]) < RCQR1References.distance(color, background):
                        tinted[i].append(color)
                    else:
                        plain.append(color)
            if not plain or not all(tinted):
                return None
            background = cls.median(plain)
            primaries = [cls.median(group) for group in tinted]
        references = RCQR1References.from_primaries(front, background, primaries)
        return references if references.distinct else None

    @classmethod
    def reconcile(cls, colors: Sequence[Sequence[RGB]], references: RCQR1References,
                  function: Sequence[Sequence[Optional[bool]]],
                  own: Sequence[Sequence[bool]]) -> Tuple[List[List[bool]], List[List[int]]]:
        """The most likely value of every module and how certain it is.

        A module and its partners show each other's values, so they are
        decided together: every combination of values predicts a color for
        each of them, and the combination nearest to the colors seen wins
        (spec/v1.md section 6).
        """
        # Many modules have the same color.
        costs_of = {color: references.costs(color) for color in {color for row in colors for color in row}}
        return cls.decide([[costs_of[color] for color in row] for row in colors], references.limit, function, own)

    @classmethod
    def decide(cls, costs_of: Sequence[Sequence[Sequence[int]]], limit: int, function: Sequence[Sequence[Optional[bool]]],
               own: Sequence[Sequence[bool]]) -> Tuple[List[List[bool]], List[List[int]]]:
        """reconcile, by how far each module is from each composite and, last,
        from the front: at most limit, in any unit."""
        size = len(costs_of)
        modules = [list(row) for row in own]
        confidence = [[0] * size for _ in range(size)]
        # Most groups have the same shape.
        shapes: Dict[Tuple[Tuple[int, ...], ...], List[List[int]]] = {}
        for row in range((size + 1) // 2):
            for column in range((size + 1) // 2):
                group = list(dict.fromkeys(((row, column), *cls.partners(size, row, column))))
                partners = tuple(tuple(group.index(p) for p in cls.partners(size, r, c)) for r, c in group)
                if partners not in shapes:
                    shapes[partners] = [
                        [-1 if values >> i & 1 else sum((values >> p & 1) << layer for layer, p in enumerate(shown))
                         for i, shown in enumerate(partners)]
                        for values in range(1 << len(group))]
                costs = [costs_of[r][c] for r, c in group]
                known = [function[r][c] for r, c in group]
                # best[i][v]: the least cost at which module i has the value v.
                best: List[List[Optional[int]]] = [[None, None] for _ in group]
                fixed = sum(1 << i for i, k in enumerate(known) if k is not None)
                expected = sum(1 << i for i, k in enumerate(known) if k)
                # What each module shows, by the values of the group: the last cost is that of the front.
                for values, shown in enumerate(shapes[partners]):
                    if values & fixed != expected:
                        continue
                    cost = 0
                    for module, look in zip(costs, shown):
                        cost += module[look]
                    for i in range(len(group)):
                        least = best[i][values >> i & 1]
                        if least is None or cost < least:
                            best[i][values >> i & 1] = cost
                for (r, c), (light, dark) in zip(group, best):
                    if light is None or dark is None:
                        modules[r][c] = light is None
                        confidence[r][c] = QRCode.MAX_CONFIDENCE
                    elif light != dark:
                        modules[r][c] = dark < light
                        # Three colors that agree make a module certain.
                        confidence[r][c] = min(QRCode.MAX_CONFIDENCE,
                                               QRCode.MAX_CONFIDENCE * abs(dark - light) // (3 * limit))
        return modules, confidence

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, RCQR1):
            return NotImplemented
        return self._code == other._code and self.palette == other.palette

    def __hash__(self) -> int:
        return hash((self._code, self.palette))

    def __repr__(self) -> str:
        return f"RCQR1({self._code!r}, {self.palette!r})"
