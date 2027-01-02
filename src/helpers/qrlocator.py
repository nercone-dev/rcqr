from __future__ import annotations

import math
import re
from functools import lru_cache
from typing import Callable, ClassVar, Dict, Iterable, Iterator, List, Optional, Pattern, Sequence, Tuple, TypeVar

from .homography import Homography, Point
from .luma import Luma
from .warp import Warp
from .qrcode import QRCode
from .qrpatch import QRPatch
from .qrview import QRView, QRViews
from .raster import RGB, Raster

T = TypeVar("T")

class QRLocation:
    """Where a QR code is in an image: its size in modules, the map from
    module coordinates (x right, y down, from the outer corner of the top
    left module) to pixels, and whether its dark modules are the lighter ones."""

    # Locations whose corners all differ by less than this many modules show the same colors.
    SAME: ClassVar[float] = 0.1
    __slots__ = ("size", "transform", "inverted")

    def __init__(self, size: int, transform: Homography, inverted: bool) -> None:
        self.size: int = size
        self.transform: Homography = transform
        self.inverted: bool = inverted

    def corners(self) -> List[Point]:
        """The four corners of the symbol in pixels; raises ValueError if one is at infinity."""
        return [self.transform.apply(x, y) for x, y in ((0, 0), (self.size, 0), (0, self.size), (self.size, self.size))]

    def moved(self, x: float, y: float) -> QRLocation:
        """The same location in an image of which this one is the part that begins at (x, y)."""
        return QRLocation(self.size, self.transform.moved(x, y), self.inverted)

    def scaled(self, factor: float) -> QRLocation:
        """The same location in an image that is this many times as large."""
        return QRLocation(self.size, self.transform.scaled(factor), self.inverted)

    def mirrors(self, other: QRLocation) -> bool:
        """Whether this is the other location seen in a mirror: the same place
        with rows and columns exchanged."""
        return self.size == other.size and self.transform.matrix == other.transform.transposed().matrix

    def is_near(self, other: QRLocation) -> bool:
        """Whether reading at either location gives about the same colors."""
        return self.is_within(other, self.SAME)

    def is_within(self, other: QRLocation, modules: float) -> bool:
        """Whether all corners of the other one are within so many modules of those of this one."""
        if self.size != other.size or self.inverted != other.inverted:
            return False
        try:
            a, b = self.corners(), other.corners()
        except ValueError:
            return False
        distances = [math.hypot(x1 - x0, y1 - y0) for (x0, y0), (x1, y1) in zip([a[0], a[0], *a], [a[1], a[2], *b])]
        return max(distances[2:]) < modules * min(distances[:2]) / self.size

class QRFinder:
    """A finder pattern candidate: its center in pixels, the module size
    estimated there, and the number of scan lines that crossed it (0 for one
    that was not seen whole, but follows from the others)."""

    __slots__ = ("x", "y", "module", "hits")

    def __init__(self, x: float, y: float, module: float, hits: int = 1) -> None:
        self.x: float = x
        self.y: float = y
        self.module: float = module
        self.hits: int = hits

    def scaled(self, factor: float) -> QRFinder:
        """The same finder pattern in an image that is this many times as large."""
        return QRFinder(self.x * factor, self.y * factor, self.module * factor, self.hits)

    def distance(self, other: QRFinder) -> float:
        return math.hypot(other.x - self.x, other.y - self.y)

    def is_near(self, other: QRFinder) -> bool:
        """Whether the other is at about the same place, so that both are the same finder pattern."""
        return max(abs(self.x - other.x), abs(self.y - other.y)) < 2 * self.module

class QRLocator:
    """Finds QR codes in an image, in both polarities and any orientation.

    A pixel counts as dark (in the sense of the standard) if it lies further
    than threshold on the way from the background to the darkest value
    around it, so values in between, such as the layers of an RCQR, count
    as light. Between the centers of pixels the brightness is interpolated,
    which places edges more finely than whole pixels.
    """

    # Beyond the middle: composites of layers may reach it (spec/v1.md section 4).
    THRESHOLDS: ClassVar[Tuple[float, ...]] = (0.6, 0.75, 0.45)
    TILES: ClassVar[int] = 16
    MIN_CONTRAST: ClassVar[int] = 24
    # A finder pattern is three modules high at its center, so a real one is crossed more than once.
    MIN_HITS: ClassVar[int] = 2
    # Side of the cells, in pixels, by which candidates are looked up.
    CELL: ClassVar[int] = 32
    # Smaller modules, in pixels, cannot be told apart.
    MIN_MODULE: ClassVar[float] = 1.0
    # Candidates in reserve for later passes, once the larger symbols are read.
    GROUP: ClassVar[int] = 36
    MAX_FINDERS: ClassVar[int] = GROUP * len(THRESHOLDS)
    MAX_FAILED_WARPS: ClassVar[int] = 6
    # The most modules that are looked at in all places where symbols may be. Images with
    # many symbols need less than a tenth of it, those made to be slow would take more (.docs/design.md).
    MAX_TRIED_MODULES: ClassVar[int] = 1 << 21
    # Places within a module of each other show the same symbol. If it could not be read in so many
    # of them, it is damaged.
    MAX_RETRIES: ClassVar[int] = 8
    # So many triples in a row that have a place for a symbol, but show none, tell that the image has no more.
    MAX_FAILED_TRIPLES: ClassVar[int] = 256
    # The most modules that are taken apart (QRPatch) in all places, each of which takes many times
    # as long as one that is only looked at.
    MAX_PATCHED_MODULES: ClassVar[int] = 1 << 18
    MAX_TRIPLES: ClassVar[int] = 36
    # The most symbols of which one finder pattern is missing.
    MAX_PAIRS: ClassVar[int] = 10
    SCAN_LINES: ClassVar[int] = 400
    # The largest size estimated for a symbol, in modules; it has 177 at most.
    MAX_ESTIMATE: ClassVar[float] = 200.0
    # By distance from the center, whether the modules around it are dark.
    FINDER: ClassVar[Tuple[bool, ...]] = (True, True, False, True, False)
    ALIGNMENT: ClassVar[Tuple[bool, ...]] = (True, False, True)
    # The matching modules, of 81 and 25, from which on a pattern is taken as found.
    FINDER_MATCHES: ClassVar[int] = 60
    ALIGNMENT_MATCHES: ClassVar[int] = 22
    REFINE_ROUNDS: ClassVar[int] = 8
    # Modules with sides below this many pixels share so many of them that
    # their colors have to be separated.
    MIXED_SIDE: ClassVar[float] = 2.0
    MIXED_POINTS: ClassVar[int] = 4
    MIXED_ROUNDS: ClassVar[int] = 6
    RUNS: ClassVar[Pattern[bytes]] = re.compile(rb"\x00+|\x01+")

    def __init__(self, raster: Raster, inverted: bool, threshold: float = 0.6, luma: Optional[Luma] = None,
                 least: float = MIN_MODULE, step: Optional[int] = None) -> None:
        """luma is that of the raster, or a view of it; several locators can
        share it. Modules of less than least pixels are not looked for, and
        only every step-th row is searched, or as many as the size of the
        image asks for."""
        if not 0 < threshold < 1:
            raise ValueError("threshold must be between 0 and 1")
        self.luma: Luma = raster.to_luma() if luma is None else luma
        self.inverted: bool = inverted
        self.threshold: float = threshold
        self.least: float = least
        self.step: Optional[int] = step
        width, height = self.luma.width, self.luma.height
        self.tile: int = max(8, (max(width, height) + self.TILES - 1) // self.TILES)
        self.columns: int = (width + self.tile - 1) // self.tile
        self.limits: List[int] = self.tile_limits()
        # For each pixel, 1 if it is dark and 0 otherwise.
        self.pixels: bytes = self.dark_pixels()
        # The finder pattern candidates, those crossed most often first.
        self.finders: List[QRFinder] = []
        # Whether they were only searched for in some rows.
        self.left_out: bool = False
        # The candidates that were found in these. Symbols of them alone are not looked for again.
        self.tried: List[QRFinder] = []
        self.search()

    @classmethod
    def locate(cls, raster: Raster) -> Iterator[QRLocation]:
        """Yields the possible places of QR codes, the likelier ones first.

        Symbols with three finder patterns come first, then those of which
        one is covered. In a large image, all of this is done once more with
        the rows that were left out. A place that is about the same as an earlier one is left out.
        """
        known: List[QRLocation] = []
        for location in cls.candidates(raster):
            if not any(location.is_near(other) for other in known):
                known.append(location)
                yield location

    @classmethod
    def candidates(cls, raster: Raster) -> Iterator[QRLocation]:
        """The same as locate, with places that are about the same."""
        for locator, partial in cls.passes(raster):
            yield from locator.partial_locations() if partial else locator.locations()

    @classmethod
    def passes(cls, raster: Raster) -> Iterator[Tuple[QRLocator, bool]]:
        """Each threshold and polarity, first with all three finders, then with two."""
        # An image with less than one pixel per module shows none.
        if min(raster.width, raster.height) < cls.MIN_MODULE * QRCode.MIN_SIZE:
            return
        luma = raster.to_luma()
        locators = []
        for threshold in cls.THRESHOLDS:
            for inverted in (False, True):
                locator = cls(raster, inverted, threshold, luma)
                if len(locator.finders) >= 2:
                    locators.append(locator)
                yield locator, False
        for locator in locators:
            yield locator, True
        # Three finder patterns or more were seen in some rows, but no symbol that can be read.
        hasty = [locator for locator in locators if locator.left_out]
        for locator in hasty:
            locator.search_every_row()
            yield locator, False
        for locator in hasty:
            yield locator, True

    def tile_limits(self) -> List[int]:
        """For each tile, the luma from which (inverted) or up to which a pixel is dark."""
        luma, tile, columns = self.luma, self.tile, self.columns
        rows = (luma.height + tile - 1) // tile
        step = max(1, tile // 24)
        low = [255] * (rows * columns)
        high = [0] * (rows * columns)
        for y in range(0, luma.height, step):
            start = y * luma.width
            row = y // tile * columns
            for column in range(columns):
                # The columns that are looked at are the multiples of step.
                first = -(-column * tile // step) * step
                part = luma.data[start + first:start + min((column + 1) * tile, luma.width):step]
                if part:
                    low[row + column] = min(low[row + column], min(part))
                    high[row + column] = max(high[row + column], max(part))
        out = []
        for row in range(rows):
            for column in range(columns):
                near = [r * columns + c for r in range(max(0, row - 1), min(rows, row + 2))
                        for c in range(max(0, column - 1), min(columns, column + 2))]
                least, most = min(low[i] for i in near), max(high[i] for i in near)
                if most - least < self.MIN_CONTRAST:
                    out.append(256 if self.inverted else -1)
                elif self.inverted:
                    out.append(least + math.ceil((most - least) * self.threshold))
                else:
                    out.append(most - math.ceil((most - least) * self.threshold))
        return out

    def dark_pixels(self) -> bytes:
        tables = {limit: bytes((value >= limit) if self.inverted else (value <= limit) for value in range(256))
                  for limit in set(self.limits)}
        width, tile, data = self.luma.width, self.tile, self.luma.data
        parts = []
        for y in range(self.luma.height):
            start = y * width
            row = y // tile * self.columns
            for column in range(self.columns):
                part = data[start + column * tile:start + min((column + 1) * tile, width)]
                parts.append(part.translate(tables[self.limits[row + column]]))
        return b"".join(parts)

    def dark(self, x: int, y: int) -> bool:
        """Whether the pixel is dark; pixels outside the image are not."""
        if not (0 <= x < self.luma.width and 0 <= y < self.luma.height):
            return False
        return self.pixels[y * self.luma.width + x] == 1

    def dark_at(self, point: Point) -> bool:
        """Whether a point is dark, by the brightness between the pixels around it."""
        x, y = point
        if not (0 <= x < self.luma.width and 0 <= y < self.luma.height):
            return False
        limit = self.limits[int(y) // self.tile * self.columns + int(x) // self.tile]
        value = self.luma.at(x, y)
        return value >= limit if self.inverted else value <= limit

    def darkness(self, transform: Homography) -> Callable[[float, float], bool]:
        """dark_at(transform.apply(x, y)) as a function of x and y, for the many places where it is needed."""
        a, b, c, d, e, f, g, h, i = transform.matrix
        width, height, data = self.luma.width, self.luma.height, self.luma.data
        right, bottom = width - 1.0, height - 1.0
        limits, tile, columns, inverted = self.limits, self.tile, self.columns, self.inverted
        infinity = transform.INFINITY

        def dark(x: float, y: float) -> bool:
            w = g * x + h * y + i
            if not abs(w) >= infinity:
                raise ValueError("the point maps to infinity")
            u, v = (a * x + b * y + c) / w, (d * x + e * y + f) / w
            if not (0 <= u < width and 0 <= v < height):
                return False
            limit = limits[int(v) // tile * columns + int(u) // tile]
            u -= 0.5
            v -= 0.5
            u = 0.0 if u < 0 else right if u > right else u
            v = 0.0 if v < 0 else bottom if v > bottom else v
            j, k = int(u), int(v)
            u -= j
            v -= k
            place = k * width + j
            value = data[place]
            if u:
                value += (data[place + 1] - value) * u
            if v:
                below = data[place + width]
                if u:
                    below += (data[place + width + 1] - below) * u
                value += (below - value) * v
            return value >= limit if inverted else value <= limit

        return dark

    @staticmethod
    def crossing(limit: int, before: int, after: int) -> float:
        """Where the brightness passes limit between the centers of two
        neighboring pixels with these values, as a share of the way."""
        if before == after:
            return 0.5
        return min(max((limit - before) / (after - before), 0.0), 1.0)

    # Finder patterns

    @classmethod
    def module_of(cls, runs: Sequence[float]) -> Optional[float]:
        """The module size if five runs have the proportions 1:1:3:1:1 of a finder pattern."""
        module = sum(runs) / 7
        if module < cls.MIN_MODULE:
            return None
        slack = module * 0.6
        if (all(abs(runs[i] - module) < slack for i in (0, 1, 3, 4)) and abs(runs[2] - 3 * module) < 2 * slack):
            return module
        return None

    def cross(self, x: int, y: int, dx: int, dy: int, longest: float) -> Optional[Tuple[float, float]]:
        """The (center, module size) of a finder pattern on the horizontal or
        vertical line through (x, y), measured along that line."""
        if not self.dark(x, y):
            return None
        width, height, pixels = self.luma.width, self.luma.height, self.pixels
        start = x * dx + y * dy
        size = width if dx else height
        place, stride = y * width + x, dx + dy * width
        sides = []
        for sign in (-1, 1):
            distance = 1
            for state in (1, 0, 1):
                while (pixels[place + sign * distance * stride] if 0 <= start + sign * distance < size else 0) == state:
                    distance += 1
                    if distance > longest:
                        return None
                after = start + sign * distance
                if 0 <= after < size:
                    i = place + sign * distance * stride
                    limit = self.limits[(y + sign * distance * dy) // self.tile * self.columns
                                        + (x + sign * distance * dx) // self.tile]
                    edge = self.crossing(limit, self.luma.data[i - sign * stride], self.luma.data[i])
                else:
                    # The image ends half a pixel from the center of the last one.
                    edge = 0.5
                sides.append(after + 0.5 - sign * (1 - edge))
                distance += 1
        a, b, c, d, e, f = sides
        module = self.module_of((b - c, a - b, d - a, e - d, f - e))
        if module is None:
            return None
        return (c + f) / 2, module

    def search(self) -> None:
        height = self.luma.height
        step = max(1, height // self.SCAN_LINES) if self.step is None else self.step
        rows = range(step // 2, height, step)
        crossed = self.scan(rows)
        found = self.merge(crossed)
        # A step that was asked for stays.
        self.left_out = step > 1 and self.step is None
        if len(found) < 3 and self.left_out:
            crossed += self.scan(y for y in range(height) if y not in rows)
            # Stable: those of a row stay in their order.
            crossed.sort(key=lambda place: place[0])
            found = self.merge(crossed)
            self.left_out = False
        self.finders = self.likeliest(found)

    def search_every_row(self) -> None:
        """Searches for the finder patterns in every row. Only symbols with
        one that was not found before are looked for from then on."""
        self.tried = self.finders[:self.GROUP]
        self.finders = self.likeliest(self.merge(self.scan(range(self.luma.height))))
        self.left_out = False

    def is_new(self, finder: QRFinder) -> bool:
        """Whether a finder pattern was not found before."""
        return not any(old.is_near(finder) for old in self.tried)

    @classmethod
    def likeliest(cls, found: Sequence[QRFinder]) -> List[QRFinder]:
        """The candidates crossed most often, these first."""
        return sorted(found, key=lambda finder: -finder.hits)[:cls.MAX_FINDERS]

    def scan(self, rows: Iterable[int]) -> List[Tuple[int, QRFinder]]:
        """What looks like a finder pattern along these rows, and along the
        column and the row through its center. The rows come with them."""
        found: List[Tuple[int, QRFinder]] = []
        width = self.luma.width
        for y in rows:
            row = self.pixels[y * width:(y + 1) * width]
            starts = [run.start() for run in self.RUNS.finditer(row)]
            starts.append(width)
            for i in range(0 if row[0] else 1, len(starts) - 5, 2):
                # Between pixels, a run is up to a pixel longer or shorter than in
                # whole ones. Most are dropped here, before that is worked out.
                module = (starts[i + 5] - starts[i] + 1) / 7
                if (module < self.least or starts[i + 3] - starts[i + 2] - 1 > 4.2 * module
                        or starts[i + 1] - starts[i] - 1 > 1.6 * module or starts[i + 2] - starts[i + 1] - 1 > 1.6 * module):
                    continue
                edges = [self.edge(x, y) for x in starts[i:i + 6]]
                if self.module_of([edges[j + 1] - edges[j] for j in range(5)]) is None:
                    continue
                x = int((edges[2] + edges[3]) / 2)
                longest = edges[5] - edges[0]
                vertical = self.cross(x, y, 0, 1, longest)
                if vertical is None:
                    continue
                horizontal = self.cross(x, math.floor(vertical[0]), 1, 0, longest)
                if horizontal is None:
                    continue
                found.append((y, QRFinder(horizontal[0], vertical[0], (horizontal[1] + vertical[1]) / 2)))
        return found

    def edge(self, x: int, y: int) -> float:
        """The place of the edge between pixel x of a row and the one before it."""
        if not 0 < x < self.luma.width:
            return float(x)
        i = y * self.luma.width + x
        limit = self.limits[y // self.tile * self.columns + x // self.tile]
        return x - 0.5 + self.crossing(limit, self.luma.data[i - 1], self.luma.data[i])

    @classmethod
    def merge(cls, crossed: Sequence[Tuple[int, QRFinder]]) -> List[QRFinder]:
        """The candidates that these are, crossed at least MIN_HITS times."""
        found: List[QRFinder] = []
        # The candidates that reach into each cell of the image, so that only those nearby are compared.
        cells: Dict[Tuple[int, int], List[QRFinder]] = {}
        for _, new in crossed:
            for old in cells.get((math.floor(new.x) // cls.CELL, math.floor(new.y) // cls.CELL), ()):
                if old.is_near(new):
                    total = old.hits + 1
                    old.x = (old.x * old.hits + new.x) / total
                    old.y = (old.y * old.hits + new.y) / total
                    old.module = (old.module * old.hits + new.module) / total
                    old.hits = total
                    break
            else:
                finder = QRFinder(new.x, new.y, new.module)
                found.append(finder)
                reach = 2 * new.module
                for column in range(math.floor(new.x - reach) // cls.CELL, math.floor(new.x + reach) // cls.CELL + 1):
                    for row in range(math.floor(new.y - reach) // cls.CELL, math.floor(new.y + reach) // cls.CELL + 1):
                        cells.setdefault((column, row), []).append(finder)
        return [finder for finder in found if finder.hits >= cls.MIN_HITS]

    # Symbols

    def locations(self) -> Iterator[QRLocation]:
        """Yields the possible places of QR codes of this polarity with three
        finder patterns, the likelier ones first."""
        for triple in self.triples():
            yield from self.fit_both(*triple)

    def triples(self) -> Iterator[Tuple[QRFinder, QRFinder, QRFinder]]:
        finders = self.finders[:self.GROUP]
        new = [self.is_new(f) for f in finders]
        triples = []
        for i, corner in enumerate(finders):
            for j, a in enumerate(finders):
                for k in range(j + 1, len(finders)):
                    b = finders[k]
                    if i in (j, k) or not (new[i] or new[j] or new[k]):
                        continue
                    score = self.triple_score(corner, a, b)
                    if score is not None:
                        triples.append((score, corner, a, b))
        triples.sort(key=lambda triple: triple[0])
        for _, corner, a, b in triples[:self.MAX_TRIPLES]:
            yield corner, a, b

    def partial_locations(self) -> Iterator[QRLocation]:
        """Yields the possible places of QR codes of this polarity of which
        only two finder patterns are seen, the likelier ones first.

        The third one is searched for where the other two and their timing
        patterns place it, and may be covered entirely.
        """
        for triple in self.partial_triples():
            for choice in self.uncover(list(triple)):
                yield from self.fit_both(*choice)

    def partial_triples(self) -> Iterator[Tuple[QRFinder, QRFinder, QRFinder]]:
        triples = []
        for i, a in enumerate(self.finders[:self.GROUP]):
            for b in self.finders[:i]:
                if self.is_new(a) or self.is_new(b):
                    triples.extend(self.complete(a, b))
        # Stable: of equal scores, the finder patterns crossed more often come first.
        triples.sort(key=lambda triple: -triple[0])
        for _, corner, a, b in triples[:self.MAX_PAIRS]:
            yield corner, a, b

    @classmethod
    def read_symbols(cls, raster: Raster, multiple: bool, views: Sequence[QRView],
                     decode: Callable[[List[List[RGB]], QRLocation], T],
                     restore: Callable[[QRPatch, QRLocation], T]) -> List[T]:
        """Reads the symbols in an image, or one of them unless it is for
        multiple: first in its pixels as they are, and then, for what was not
        found or could not be read there, in views of it.

        decode reads a symbol from the colors of its modules, and restore one
        whose modules have to be taken apart first. Both raise ValueError if
        they cannot, and so does this if there is none, unless it is for
        multiple.
        """
        occupied: List[QRFinder] = []
        readings, problem = cls.read_pixels(raster, multiple, occupied, decode)
        if multiple or not readings:
            readings += cls.read_views(raster, multiple, views, occupied, restore)
        if not readings and not multiple:
            raise ValueError(problem)
        return readings

    @classmethod
    def read_views(cls, raster: Raster, multiple: bool, views: Sequence[QRView], occupied: List[QRFinder],
                   restore: Callable[[QRPatch, QRLocation], T]) -> List[T]:
        """Reads symbols that are seen in these views of the image. Their
        colors are taken from the image itself. Finder patterns in occupied
        belong to symbols that were read, and those of the symbols that are
        read here are added."""
        readings: List[T] = []
        if not views:
            return readings
        looks = QRViews(raster.to_luma())
        known: List[QRLocation] = []
        patched = failures = 0
        for view in views:
            luma = looks.look(view)
            if luma is None:
                continue
            for threshold, inverted in QRView.THRESHOLDS:
                locator = cls(raster, inverted, threshold, luma, view.least_module, view.step)
                locator.finders = [finder for finder in locator.finders
                                   if not any(old.is_near(finder.scaled(view.scale)) for old in occupied)]
                for triple in locator.triples():
                    finders = [finder.scaled(view.scale) for finder in triple]
                    if any(old.is_near(finder) for finder in finders for old in occupied):
                        continue
                    if failures == cls.MAX_FAILED_TRIPLES:
                        return readings
                    last: Optional[Tuple[QRLocation, QRPatch]] = None
                    before = patched
                    for location in locator.fit_both(*triple):
                        location = location.scaled(view.scale)
                        if (sum(location.is_within(other, 1.0) for other in known) >= cls.MAX_RETRIES
                                or any(location.is_near(other) for other in known)):
                            continue
                        known.append(location)
                        patched += location.size ** 2
                        if patched > cls.MAX_PATCHED_MODULES:
                            return readings
                        try:
                            if last is not None and location.mirrors(last[0]):
                                patch = last[1].transposed()
                            else:
                                last = None
                                patch = QRPatch(raster, location)
                                last = location, patch
                            readings.append(restore(patch, location))
                        except ValueError:
                            continue
                        if not multiple:
                            return readings
                        occupied.extend(finders)
                        # What was read does not count.
                        failures, patched = 0, before
                        break
                    failures += patched > before
        return readings

    @classmethod
    def read_pixels(cls, raster: Raster, multiple: bool, occupied: List[QRFinder],
                    decode: Callable[[List[List[RGB]], QRLocation], T]) -> Tuple[List[T], str]:
        """Reads symbols in the pixels as they are, and tells what was wrong
        with the last one that could not be read.

        Once a symbol is read, skip its finders, which are added to occupied,
        in all remaining passes. Equal data elsewhere count separately."""
        readings: List[T] = []
        known: List[QRLocation] = []
        failed_warps = tried = counted = 0
        problem = "No symbol found"
        for locator, partial in cls.passes(raster):
            locator.finders = [f for f in locator.finders if not any(old.is_near(f) for old in occupied)]
            for triple in locator.partial_triples() if partial else locator.triples():
                if any(old.is_near(f) for f in triple for old in occupied):
                    continue
                for location, colors in locator.samples(raster, triple, partial, known):
                    tried += sum(place.size ** 2 for place in known[counted:])
                    counted = len(known)
                    if tried > cls.MAX_TRIED_MODULES:
                        return readings, problem
                    try:
                        reading = decode(colors, location)
                    except ValueError as error:
                        problem = str(error)
                        continue
                    break
                else:
                    if partial or failed_warps >= cls.MAX_FAILED_WARPS:
                        continue
                    try:
                        bent = locator.bent(raster, *triple)
                    except ValueError:
                        # No symbol has finder patterns like these.
                        continue
                    if bent is None:
                        continue
                    location, colors = bent
                    try:
                        try:
                            reading = decode(colors, location)
                        except ValueError:
                            mirror = QRLocation(location.size, location.transform.transposed(), location.inverted)
                            reading = decode([list(column) for column in zip(*colors)], mirror)
                    except ValueError as error:
                        failed_warps += 1
                        problem = str(error)
                        continue
                readings.append(reading)
                if not multiple:
                    return readings, problem
                occupied.extend(triple)
        return readings, problem

    def samples(self, raster: Raster, triple: Tuple[QRFinder, QRFinder, QRFinder], partial: bool,
                known: List[QRLocation]) -> Iterator[Tuple[QRLocation, List[List[RGB]]]]:
        """Sample each distinct projective map once, reusing the mirrored colors."""
        for choice in self.uncover(list(triple)) if partial else [list(triple)]:
            last = None
            for location in self.fit_both(*choice):
                if any(location.is_near(old) for old in known):
                    continue
                known.append(location)
                if last is not None and location.mirrors(last):
                    colors = [list(column) for column in zip(*colors)]
                else:
                    try:
                        colors = self.sample(raster, location)
                    except ValueError:
                        continue
                last = location
                yield location, colors

    def bent(self, raster: Raster, corner: QRFinder, a: QRFinder, b: QRFinder) -> Optional[Tuple[QRLocation, List[List[RGB]]]]:
        """Trace local module boundaries only with convincing finder patterns."""
        turn = (a.x - corner.x) * (b.y - corner.y) - (a.y - corner.y) * (b.x - corner.x)
        right, bottom = (a, b) if turn > 0 else (b, a)
        dimensions = self.dimensions(corner, right, bottom)
        if dimensions is None:
            return None
        version = dimensions[0]
        size = QRCode.size_of(version)
        u, v = [((f.x - corner.x) / (size - 7), (f.y - corner.y) / (size - 7)) for f in (right, bottom)]
        origin = corner.x - 3.5 * (u[0] + v[0]), corner.y - 3.5 * (u[1] + v[1])
        affine = Homography.from_axes(origin, u, v)
        far = size - 3.5
        centers = [(3.5, 3.5), (far, 3.5), (3.5, far)]
        dark = self.darkness(affine)
        if sum(self.matches(dark, x, y, self.FINDER, 0) for x, y in centers) < 3 * 68:
            return None
        expected = (far - 3, far - 3)
        if version > 1:
            found = self.pattern(affine, expected, self.ALIGNMENT, 23, min(10, max(4, size // 8)))
            if found is None:
                return None
            alignment = found[0]
        else:
            if self.timing_score(size, affine) < 0.7:
                return None
            alignment = affine.apply(*expected)
        warp = Warp(size, affine, alignment)
        corners = [(0, 0), (size, 0), (0, size), (size, size)]
        transform = Homography.from_points(corners, [warp.project(x, y) for x, y in corners])
        return QRLocation(size, transform, self.inverted), warp.sample(raster, self.luma, self.inverted)

    def fit_both(self, corner: QRFinder, a: QRFinder, b: QRFinder) -> Iterator[QRLocation]:
        """Yields the symbols with these finder patterns: the corner, and the
        other two in any order. They are followed by the same ones moved to
        where they fit best."""
        turn = (a.x - corner.x) * (b.y - corner.y) - (a.y - corner.y) * (b.x - corner.x)
        fits: List[QRLocation] = []
        for location in self.fit(corner, a, b) if turn > 0 else self.fit(corner, b, a):
            fits.append(location)
            yield from self.both_ways(location)
        # Only computed if the places as they are cannot be read.
        for location in fits:
            yield from self.both_ways(self.refine(location))

    @staticmethod
    def both_ways(location: QRLocation) -> Iterator[QRLocation]:
        """Yields location, and the same for a mirrored symbol, whose rows are
        the columns seen: the patterns are the same there."""
        yield location
        yield QRLocation(location.size, location.transform.transposed(), location.inverted)

    def complete(self, a: QRFinder, b: QRFinder) -> List[Tuple[int, QRFinder, QRFinder, QRFinder]]:
        """The triples (the corner first) that two finder patterns can belong
        to, each after the number of modules of the two that are as they
        should be. The third one is where it should be, whether it is seen
        there or not."""
        least = min(a.module, b.module)
        distance = a.distance(b)
        if distance < 9 * least or max(a.module, b.module) > 1.5 * least:
            return []
        dx, dy = b.x - a.x, b.y - a.y
        modules = self.span(a, b), self.span(b, a)
        module = (modules[0] + modules[1]) / 2
        size = distance / module + 7
        if size > self.MAX_ESTIMATE:
            return []

        def resemblance(x: float, y: float, scale: float) -> int:
            """How well both match a finder pattern whose rows run along this unit vector."""
            matches = 0
            for finder, side in zip((a, b), modules):
                right = x * side * scale, y * side * scale
                matches += self.resemblance(finder, right, (-right[1], right[0]))
            return matches

        out = []
        # Side by side: the third one is beside either of them.
        ux, uy = dx / distance, dy / distance
        score = resemblance(ux, uy, 1.0)
        if score >= 2 * self.FINDER_MATCHES:
            for sign in (1, -1):
                x, y = -dy * sign, dx * sign
                if self.alternates(a, b, QRFinder(a.x + x, a.y + y, module, 0), size):
                    for corner, other in ((a, b), (b, a)):
                        out.append((score, corner, other, QRFinder(corner.x + x, corner.y + y, module, 0)))
        # On the diagonal: the third one is the corner between them. The
        # module size and the distance both look larger by the same factor.
        scale = 1 / math.sqrt(2)
        ux, uy = (ux - uy) * scale, (ux + uy) * scale
        score = resemblance(ux, uy, scale)
        if score >= 2 * self.FINDER_MATCHES:
            for sign in (1, -1):
                corner = QRFinder((a.x + b.x - dy * sign) / 2, (a.y + b.y + dx * sign) / 2, module * scale, 0)
                if self.alternates(corner, a, b, size) and self.alternates(corner, b, a, size):
                    out.append((score, corner, a, b))
        return out

    def uncover(self, triple: List[QRFinder]) -> List[List[QRFinder]]:
        """Finder patterns of which one is not seen, with that one where the
        modules look like one, and as it is given, as what covers it may look
        like one elsewhere."""
        hidden = next((i for i, finder in enumerate(triple) if finder.hits == 0), None)
        if hidden is None:
            return [triple]
        finder = triple[hidden]
        # The one on the same side of the symbol. The pattern looks the same from all four sides.
        neighbor = triple[1 if hidden == 0 else 0]
        distance = finder.distance(neighbor)
        scale = finder.module / distance
        x, y = (neighbor.x - finder.x) * scale, (neighbor.y - finder.y) * scale
        try:
            place = self.pattern(Homography.from_axes((finder.x, finder.y), (x, y), (-y, x)), (0.0, 0.0), self.FINDER,
                                 self.FINDER_MATCHES, int(max((distance / finder.module + 7) / 5, 4)))
        except ValueError:
            place = None
        if place is None:
            return [triple]
        found = list(triple)
        found[hidden] = QRFinder(place[0][0], place[0][1], finder.module, 0)
        return [found] if finder.distance(found[hidden]) < finder.module / 2 else [found, triple]

    def resemblance(self, finder: QRFinder, right: Point, down: Point) -> int:
        """The number of modules, of 81, that are as they should be if finder
        is a finder pattern whose modules have these sides."""
        transform = Homography.from_axes((finder.x, finder.y), right, down)
        return self.matches(self.darkness(transform), 0.0, 0.0, self.FINDER, 0)

    @staticmethod
    def triple_score(corner: QRFinder, a: QRFinder, b: QRFinder) -> Optional[float]:
        """How far three finders are from a right-angled corner; None if too far."""
        ax, ay, bx, by = a.x - corner.x, a.y - corner.y, b.x - corner.x, b.y - corner.y
        lengths = math.hypot(ax, ay), math.hypot(bx, by)
        modules = [corner.module, a.module, b.module]
        # 14 modules at least, which look like 9.9 at 45 degrees.
        if min(lengths) < 9 * min(modules) or max(modules) > 4.5 * min(modules):
            return None
        cosine = abs(ax * bx + ay * by) / (lengths[0] * lengths[1])
        ratio = max(lengths) / min(lengths)
        if cosine > 0.8 or ratio > 3.5:
            return None
        return cosine + (ratio - 1) + (max(modules) / min(modules) - 1) + sum(lengths) / (160 * min(modules))

    def span(self, finder: QRFinder, target: QRFinder) -> float:
        """The module size of finder along the line to target."""
        if finder.hits == 0:
            return finder.module
        length = finder.distance(target)
        ux, uy = (target.x - finder.x) / length, (target.y - finder.y) / length
        ends = []
        for sign in (1, -1):
            distance = 0.0
            for state in (True, False, True):
                while distance < 8 * finder.module and self.dark_at(
                        (finder.x + sign * distance * ux, finder.y + sign * distance * uy)) == state:
                    distance += 0.25
            ends.append(distance)
        module = (ends[0] + ends[1]) / 7
        return module if 0.5 * finder.module < module < 2 * finder.module else finder.module

    def alternates(self, corner: QRFinder, other: QRFinder, side: QRFinder, size: float) -> bool:
        """Whether about as many changes between dark and light lie between
        corner and other, on the side of side, as in a timing pattern of a
        symbol of size modules."""
        near, far, across = self.span(corner, other), self.span(other, corner), self.span(corner, side)
        length = math.hypot(other.x - corner.x, other.y - corner.y)
        ux, uy = (other.x - corner.x) / length, (other.y - corner.y) / length
        length = math.hypot(side.x - corner.x, side.y - corner.y)
        vx, vy = (side.x - corner.x) / length, (side.y - corner.y) / length
        # The timing pattern is three modules from the line between the centers.
        x, y = corner.x + 4 * near * ux + 3 * across * vx, corner.y + 4 * near * uy + 3 * across * vy
        across *= far / near
        dx = other.x - 4 * far * ux + 3 * across * vx - x
        dy = other.y - 4 * far * uy + 3 * across * vy - y
        steps = max(1, math.ceil(4 * size))
        colors = [self.dark_at((x + dx * i / steps, y + dy * i / steps)) for i in range(steps + 1)]
        changes = sum(a != b for a, b in zip(colors, colors[1:]))
        return 0.7 * (size - 15) - 1 <= changes <= 1.3 * (size - 15) + 1

    def genuine(self, corner: QRFinder, right: QRFinder, bottom: QRFinder) -> bool:
        """Whether those of the finder patterns that were seen look like finder
        patterns not only along a line, but in all of their modules."""
        across, down = self.span(corner, right), self.span(corner, bottom)
        # Of the other two, the side that does not lead to the corner is
        # taken to be larger or smaller in the same proportion as the one that does.
        far, low = self.span(right, corner), self.span(bottom, corner)
        width, height = corner.distance(right), corner.distance(bottom)
        ux, uy = (right.x - corner.x) / width, (right.y - corner.y) / width
        vx, vy = (bottom.x - corner.x) / height, (bottom.y - corner.y) / height
        count = matches = 0
        for finder, x, y in ((corner, across, down), (right, far, down * far / across), (bottom, across * low / down, low)):
            if finder.hits > 0:
                count += 1
                matches += self.resemblance(finder, (ux * x, uy * x), (vx * y, vy * y))
        return matches >= count * self.FINDER_MATCHES

    def fit(self, corner: QRFinder, right: QRFinder, bottom: QRFinder) -> Iterator[QRLocation]:
        """Yields the symbols with these finder patterns, by how well their timing patterns match."""
        yield from self.planar(corner, right, bottom)
        if corner.hits and right.hits and bottom.hits:
            try:
                yield from self.perspective(corner, right, bottom)
            except ValueError:
                return

    def dimensions(self, corner: QRFinder, right: QRFinder, bottom: QRFinder) -> Optional[Tuple[int, float, float]]:
        # On a projected line the derivative varies as the inverse square of
        # the denominator. Its geometric mean at the ends is the secant slope.
        def side(other: QRFinder) -> Tuple[float, float]:
            near, far = self.span(corner, other), self.span(other, corner)
            return corner.distance(other) / math.sqrt(near * far), math.sqrt(near / far)

        width, u = side(right)
        height, v = side(bottom)
        estimate = (width + height) / 2
        if estimate + 7 > self.MAX_ESTIMATE or abs(width - height) > 0.25 * estimate:
            return None
        return math.floor((estimate - 10) / 4 + 0.5), u, v

    def perspective(self, corner: QRFinder, right: QRFinder, bottom: QRFinder) -> Iterator[QRLocation]:
        """Use the change in scale between finders to predict the fourth corner."""
        dimensions = self.dimensions(corner, right, bottom)
        if dimensions is None:
            return
        nearest, u, v = dimensions
        for version in (nearest, nearest - 1, nearest + 1):
            if not QRCode.MIN_VERSION <= version <= QRCode.MAX_VERSION:
                continue
            size = QRCode.size_of(version)
            far = size - 3.5
            source = [(3.5, 3.5), (far, 3.5), (3.5, far), (far, far)]
            target = [(f.x, f.y) for f in (corner, right, bottom)]
            # The denominator must stay positive even at the outer corners.
            if u + v < 1.3:
                continue
            for step in range(2):
                x, y = target[0]
                last = (x + (u * (target[1][0] - x) + v * (target[2][0] - x)) / (u + v - 1),
                        y + (u * (target[1][1] - y) + v * (target[2][1] - y)) / (u + v - 1))
                transform = Homography.from_points(source, target + [last])
                dark = self.darkness(transform)
                if step == 0:
                    # The midpoint of a projected finder is biased towards
                    # the camera. Recenter it in module coordinates.
                    target = [transform.apply(a + self.offset(dark, a, b, 1, 0, 3),
                                              b + self.offset(dark, a, b, 0, 1, 3)) for a, b in source[:3]]
            if sum(self.matches(dark, x, y, self.FINDER, 0) for x, y in source[:3]) < 3 * self.FINDER_MATCHES:
                continue
            if self.timing_score(size, transform) < 0.63:
                continue
            if version > 1:
                expected = (size - 6.5, size - 6.5)
                found = self.pattern(transform, expected, self.ALIGNMENT, self.ALIGNMENT_MATCHES, max(3, size // 12))
                if found is not None:
                    transform = Homography.from_points(source[:3] + [expected], target + [found[0]])
            else:
                transform = self.settle(source, target + [last], size)
            if self.timing_score(size, transform) >= 0.7:
                yield QRLocation(size, transform, self.inverted)

    def planar(self, corner: QRFinder, right: QRFinder, bottom: QRFinder) -> Iterator[QRLocation]:
        estimate = 0.0
        for other in (right, bottom):
            module = (self.span(corner, other) + self.span(other, corner)) / 2
            estimate += corner.distance(other) / module / 2
        # Checked before the fourth corner is searched for, which takes far longer.
        if estimate + 7 > self.MAX_ESTIMATE or not (self.alternates(corner, right, bottom, estimate + 7) and self.alternates(corner, bottom, right, estimate + 7)
                and self.genuine(corner, right, bottom)):
            return
        nearest = math.floor((estimate + 7 - 17) / 4 + 0.5)
        fits = []
        # The error of the estimate grows with the size.
        for offset in (0, -1, 1, -2, 2) if nearest >= 10 else (0, -1, 1):
            version = nearest + offset
            if not QRCode.MIN_VERSION <= version <= QRCode.MAX_VERSION:
                continue
            size = QRCode.size_of(version)
            transform = self.transform(size, corner, right, bottom)
            if transform is None:
                continue
            score = self.timing_score(size, transform)
            location = QRLocation(size, transform, self.inverted)
            if score == 1:
                # This one comes first, whatever the others are, so these are only looked at if
                # it cannot be read: the search for the fourth corner takes long.
                yield location
            elif score >= 0.7:
                fits.append((score, location))
        # Stable: of equal scores, the size nearest the estimate comes first.
        fits.sort(key=lambda fit: -fit[0])
        for _, location in fits:
            yield location

    def transform(self, size: int, corner: QRFinder, right: QRFinder, bottom: QRFinder) -> Optional[Homography]:
        """The map from modules to pixels, using the alignment pattern in
        the fourth corner if there is one."""
        far = size - 3.5
        source = [(3.5, 3.5), (far, 3.5), (3.5, far)]
        target = [(corner.x, corner.y), (right.x, right.y), (bottom.x, bottom.y)]
        try:
            affine = Homography.from_points(
                source + [(far, far)], target + [(right.x + bottom.x - corner.x, right.y + bottom.y - corner.y)])
            if size > QRCode.size_of(1):
                expected = size - 6.5, size - 6.5
                # Perspective moves the pattern in proportion to the size.
                found = self.pattern(affine, expected, self.ALIGNMENT, self.ALIGNMENT_MATCHES, max(4, size // 5))
                if found is not None:
                    return Homography.from_points(source + [expected], target + [found[0]])
            return self.settle(source + [(far, far)], target + [affine.apply(far, far)], size)
        except ValueError:
            return None

    def pattern(self, transform: Homography, expected: Point, rings: Sequence[bool], least: int,
                reach: int) -> Optional[Tuple[Point, int]]:
        """The pixel at the center of the pattern of concentric squares
        nearest to the module coordinates expected, and the number of its
        modules that are as they should be; None if fewer than least are
        anywhere.

        rings tells, by distance from the center, which modules are dark.
        Places up to reach modules away are tried.
        """
        dark = self.darkness(transform)
        found: Optional[Point] = None
        best = least - 1
        for i, j in self.steps(2 * reach):
            place = expected[0] + j / 2, expected[1] + i / 2
            score = self.matches(dark, place[0], place[1], rings, best + 1)
            if score > best:
                found, best = place, score
            if score == (2 * len(rings) - 1) ** 2:
                break
        if found is None:
            return None
        x, y = found
        core = tuple(rings).index(False) * 2 - 1
        for _ in range(2):
            x += self.offset(dark, x, y, 1, 0, core)
            y += self.offset(dark, x, y, 0, 1, core)
        return transform.apply(x, y), best

    @staticmethod
    @lru_cache(maxsize=4)
    def steps(reach: int) -> Tuple[Tuple[int, int], ...]:
        """Every (row, column) up to reach steps away, the nearest first, so
        that of the places that match equally well the nearest counts."""
        steps = range(-reach, reach + 1)
        return tuple(sorted(((i, j) for i in steps for j in steps), key=lambda step: step[0] ** 2 + step[1] ** 2))

    @staticmethod
    def matches(dark: Callable[[float, float], bool], x: float, y: float, rings: Sequence[bool], least: int) -> int:
        """The number of modules of a pattern of concentric squares around
        (x, y) that are as they should be; less than least, but not exact,
        if fewer than that are."""
        radius = len(rings) - 1
        score = (2 * radius + 1) ** 2
        for row in range(-radius, radius + 1):
            for column in range(-radius, radius + 1):
                if dark(x + column, y + row) != rings[max(abs(row), abs(column))]:
                    score -= 1
                    if score < least:
                        return score
        return score

    def refine(self, location: QRLocation) -> QRLocation:
        """location with the corners of the symbol moved to where the modules
        with known values differ the most in brightness."""
        size = location.size
        known = [(column + 0.5, row + 0.5, value)
                 for row, line in enumerate(QRCode.function_modules(QRCode.version_of(size)))
                 for column, value in enumerate(line) if value is not None]
        # The nearest modules of the quiet zone are light. Without them, the
        # corners would be drawn towards the middle.
        for i in range(size):
            for beside in (-0.5, size + 0.5):
                known += [(i + 0.5, beside, False), (beside, i + 0.5, False)]
        source = [(0.0, 0.0), (float(size), 0.0), (0.0, float(size)), (float(size), float(size))]
        best = location.transform
        try:
            target = [best.apply(x, y) for x, y in source]
            step = math.hypot(target[1][0] - target[0][0], target[1][1] - target[0][1]) / size / 2
            for _ in range(self.REFINE_ROUNDS):
                # Only modules that are as they should be count; the others may be covered.
                modules = [module for module in known if self.fits(best, module)]
                most = self.contrast(best, modules)
                # How the fourth corner follows each of the others without a change of perspective.
                for corner, follows in ((0, -1), (1, 1), (2, 1), (3, 0)):
                    for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                        moved = list(target)
                        moved[corner] = moved[corner][0] + dx * step, moved[corner][1] + dy * step
                        moved[3] = moved[3][0] + dx * step * follows, moved[3][1] + dy * step * follows
                        try:
                            candidate = Homography.from_points(source, moved)
                            value = self.contrast(candidate, modules)
                        except ValueError:
                            continue
                        if value > most:
                            best, most, target = candidate, value, moved
                step *= 0.7
        except ValueError:
            return location
        return QRLocation(size, best, location.inverted)

    def fits(self, transform: Homography, module: Tuple[float, float, bool]) -> bool:
        """Whether the module (x, y, value) looks as it should."""
        x, y, value = module
        try:
            return self.dark_at(transform.apply(x, y)) == value
        except ValueError:
            return False

    def contrast(self, transform: Homography, modules: Sequence[Tuple[float, float, bool]]) -> float:
        """How much brighter the lighter ones of the modules (x, y, value) are, added up."""
        at, apply = self.luma.at, transform.apply
        total = 0.0
        for x, y, value in modules:
            brightness = at(*apply(x, y))
            total += brightness if value == self.inverted else -brightness
        return total

    @staticmethod
    def offset(dark: Callable[[float, float], bool], x: float, y: float, dx: int, dy: int, width: int) -> float:
        """How far the middle of the dark square at (x, y) is along (dx, dy),
        in modules; 0 if what is there is not about width modules wide."""
        ends = []
        for sign in (1, -1):
            distance = 0.0
            while distance < width / 2 + 1 and dark(x + sign * distance * dx, y + sign * distance * dy):
                distance += 0.0625
            ends.append(distance)
        return (ends[0] - ends[1]) / 2 if width - 0.5 <= ends[0] + ends[1] <= width + 0.75 else 0.0

    def settle(self, source: List[Point], target: List[Point], size: int) -> Homography:
        """The map that takes source to target, with the last target moved to
        where the modules of the fourth quarter are most uniform."""
        module = math.hypot(target[1][0] - target[0][0], target[1][1] - target[0][1]) / (size - 7)
        best = Homography.from_points(source, target)
        score = self.uniformity(best, size, 0)
        place = target[3]
        step = module / 2
        for reach in (min(max(4, size // 5), 8), 1, 1, 1):
            center = place
            for i in range(-reach, reach + 1):
                for j in range(-reach, reach + 1):
                    moved = (center[0] + j * step, center[1] + i * step)
                    try:
                        candidate = Homography.from_points(source, target[:3] + [moved])
                        value = self.uniformity(candidate, size, score + 1)
                    except ValueError:
                        continue
                    if value > score:
                        best, score, place = candidate, value, moved
            step /= 2
        return best

    def uniformity(self, transform: Homography, size: int, least: int) -> int:
        """How many points of the modules in the fourth quarter are as dark as
        the center of their module; less than least, but not exact, if fewer than that are."""
        dark = self.darkness(transform)
        places = range(size // 2, size, max(1, size // 16))
        score = 4 * len(places) ** 2
        # From the last module on: maps differ the most there.
        for row in reversed(places):
            for column in reversed(places):
                center = dark(column + 0.5, row + 0.5)
                for dx, dy in ((0.15, 0.15), (0.85, 0.15), (0.15, 0.85), (0.85, 0.85)):
                    score -= dark(column + dx, row + dy) != center
                if score < least:
                    return score
        return score

    def timing_score(self, size: int, transform: Homography) -> float:
        """The share of the timing pattern modules that are as they should be."""
        matches = sum(self.fits(transform, (x, y, i % 2 == 0))
                      for i in range(8, size - 8) for x, y in ((i + 0.5, 6.5), (6.5, i + 0.5)))
        return matches / (2 * (size - 16))

    # Colors

    @classmethod
    def sample(cls, raster: Raster, location: QRLocation) -> List[List[RGB]]:
        """The color of each module: the mean of nine points around its
        center, or, if modules are only a few pixels large, the colors that
        best explain the pixels they share."""
        if cls.side(location) < cls.MIXED_SIDE:
            return cls.separate(raster, location)
        a, b, c, d, e, f, g, h, i = location.transform.matrix
        infinity = Homography.INFINITY
        right, bottom, width, data = raster.width - 1, raster.height - 1, raster.width, raster.data
        out = []
        for row in range(location.size):
            line = []
            for column in range(location.size):
                red = green = blue = 4
                for y in (row + 0.3, row + 0.5, row + 0.7):
                    for x in (column + 0.3, column + 0.5, column + 0.7):
                        w = g * x + h * y + i
                        if not abs(w) >= infinity:
                            raise ValueError("the point maps to infinity")
                        u, v = (a * x + b * y + c) / w, (d * x + e * y + f) / w
                        # Points outside the image take the color at its border.
                        u = 0 if u < 0 else right if u > right else int(u)
                        v = 0 if v < 0 else bottom if v > bottom else int(v)
                        place = (v * width + u) * 3
                        red += data[place]
                        green += data[place + 1]
                        blue += data[place + 2]
                line.append((red // 9, green // 9, blue // 9))
            out.append(line)
        return out

    @staticmethod
    def side(location: QRLocation) -> float:
        """The length in pixels of the shortest side of the modules in the four corners."""
        last = location.size - 1.0
        apply = location.transform.apply
        least = math.inf
        for x, y in ((0.0, 0.0), (last, 0.0), (0.0, last), (last, last)):
            start = apply(x, y)
            for end in (apply(x + 1, y), apply(x, y + 1)):
                least = min(least, math.hypot(end[0] - start[0], end[1] - start[1]))
        return least

    @classmethod
    def separate(cls, raster: Raster, location: QRLocation) -> List[List[RGB]]:
        """The color of each module such that every pixel is about the mean of
        the modules it covers, found by simultaneous iterative reconstruction."""
        # One module more on each side, as the pixels at the border show both.
        across = location.size + 2
        offsets = [(i + 0.5) / cls.MIXED_POINTS - 1 for i in range(cls.MIXED_POINTS)]
        # The pixels are numbered in the order they are met.
        numbers: Dict[Tuple[int, int], int] = {}
        counts: List[int] = []
        # The pixels under each point of each module, module by module.
        points: List[List[int]] = []
        for module in range(across * across):
            row, column = divmod(module, across)
            places = []
            for dy in offsets:
                for dx in offsets:
                    try:
                        x, y = location.transform.apply(column + dx, row + dy)
                    except ValueError:
                        continue
                    if 0 <= x < raster.width and 0 <= y < raster.height:
                        number = numbers.setdefault((int(x), int(y)), len(numbers))
                        if number == len(counts):
                            counts.append(0)
                        counts[number] += 1
                        places.append(number)
            points.append(places)
        colors = [raster.pixel(x, y) for x, y in numbers]
        channels = [cls.reconstruct([color[i] for color in colors], counts, points) for i in range(3)]
        return [[(channels[0][i], channels[1][i], channels[2][i])
                 for i in range(row * across + 1, row * across + 1 + location.size)]
                for row in range(1, location.size + 1)]

    @classmethod
    def reconstruct(cls, seen: List[int], counts: List[int], points: List[List[int]]) -> List[int]:
        """The value of each module, given the value of each pixel, how many
        points are in it, and which pixels the points of each module are in."""
        values = [0.0] * len(points)
        # What the pixels show beyond the values found so far.
        rest: List[float] = [float(value) for value in seen]
        for _ in range(cls.MIXED_ROUNDS):
            for i, places in enumerate(points):
                if places:
                    value = values[i] + sum([rest[pixel] for pixel in places]) / len(places)
                    values[i] = min(max(value, 0.0), 255.0)
            rest = [float(value) for value in seen]
            for value, places in zip(values, points):
                for pixel in places:
                    rest[pixel] -= value / counts[pixel]
        return [math.floor(value + 0.5) for value in values]
