from __future__ import annotations

import math
from typing import ClassVar, Dict, Iterator, List, Optional, Tuple

from .homography import Homography, Point
from .qrcode import QRCode
from .raster import RGB, Raster

class QRLocation:
    """Where a QR code is in an image: its size in modules, the map from
    module coordinates (x right, y down, from the outer corner of the top
    left module) to pixels, and whether its dark modules are the lighter ones."""

    __slots__ = ("size", "transform", "inverted")

    def __init__(self, size: int, transform: Homography, inverted: bool) -> None:
        self.size: int = size
        self.transform: Homography = transform
        self.inverted: bool = inverted

class QRFinder:
    """A finder pattern candidate: its center in pixels, the module size
    estimated there, and the number of scan lines that crossed it."""

    __slots__ = ("x", "y", "module", "hits")

    def __init__(self, x: float, y: float, module: float, hits: int = 1) -> None:
        self.x: float = x
        self.y: float = y
        self.module: float = module
        self.hits: int = hits

class QRLocator:
    """Finds QR codes in an image, in both polarities and any orientation.

    A pixel counts as dark (in the sense of the standard) if it lies further
    than threshold on the way from the background to the darkest value
    around it, so values in between, such as the layers of an RCQR, count
    as light.
    """

    # Beyond the middle: composites of layers may reach it (spec/v1.md section 4).
    THRESHOLDS: ClassVar[Tuple[float, ...]] = (0.6, 0.75, 0.45)
    TILES: ClassVar[int] = 16
    MIN_CONTRAST: ClassVar[int] = 24
    # A finder pattern is three modules high at its center, so a real one is crossed more than once.
    MIN_HITS: ClassVar[int] = 2
    # Side of the cells, in pixels, by which candidates are looked up.
    CELL: ClassVar[int] = 32
    MAX_FINDERS: ClassVar[int] = 12
    MAX_TRIPLES: ClassVar[int] = 10
    SCAN_LINES: ClassVar[int] = 400

    def __init__(self, raster: Raster, inverted: bool, threshold: float = 0.6) -> None:
        if not 0 < threshold < 1:
            raise ValueError("threshold must be between 0 and 1")
        self.raster: Raster = raster
        self.inverted: bool = inverted
        self.threshold: float = threshold
        self.tile: int = max(8, (max(raster.width, raster.height) + self.TILES - 1) // self.TILES)
        self.columns: int = (raster.width + self.tile - 1) // self.tile
        self.limits: List[int] = self.tile_limits()

    @classmethod
    def locate(cls, raster: Raster) -> Iterator[QRLocation]:
        """Yields the possible places of QR codes, the likelier ones first."""
        for threshold in cls.THRESHOLDS:
            for inverted in (False, True):
                yield from cls(raster, inverted, threshold).locations()

    def tile_limits(self) -> List[int]:
        """For each tile, the luma from which (inverted) or up to which a pixel is dark."""
        raster, tile, columns = self.raster, self.tile, self.columns
        rows = (raster.height + tile - 1) // tile
        step = max(1, tile // 24)
        low = [255] * (rows * columns)
        high = [0] * (rows * columns)
        for y in range(0, raster.height, step):
            for x in range(0, raster.width, step):
                value = self.luma(x, y)
                i = y // tile * columns + x // tile
                if value < low[i]:
                    low[i] = value
                if value > high[i]:
                    high[i] = value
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

    def luma(self, x: int, y: int) -> int:
        data = self.raster.data
        i = (y * self.raster.width + x) * 3
        return (299 * data[i] + 587 * data[i + 1] + 114 * data[i + 2] + 500) // 1000

    def dark(self, x: int, y: int) -> bool:
        """Whether the pixel is dark; pixels outside the image are not."""
        if not (0 <= x < self.raster.width and 0 <= y < self.raster.height):
            return False
        limit = self.limits[y // self.tile * self.columns + x // self.tile]
        value = self.luma(x, y)
        return value >= limit if self.inverted else value <= limit

    def dark_at(self, point: Point) -> bool:
        return self.dark(math.floor(point[0]), math.floor(point[1]))

    # Finder patterns

    @staticmethod
    def module_of(runs: List[int]) -> Optional[float]:
        """The module size if five runs have the proportions 1:1:3:1:1 of a finder pattern."""
        total = sum(runs)
        if total < 7 or 0 in runs:
            return None
        module = total / 7
        slack = module * 0.6
        if (all(abs(runs[i] - module) < slack for i in (0, 1, 3, 4)) and abs(runs[2] - 3 * module) < 2 * slack):
            return module
        return None

    def cross(self, x: int, y: int, dx: int, dy: int, longest: int) -> Optional[Tuple[float, float]]:
        """The (center, module size) of a finder pattern on the line through
        (x, y) in direction (dx, dy), measured along that direction."""
        if not self.dark(x, y):
            return None
        runs = [0, 0, 1, 0, 0]
        ends = []
        for sign, order in ((-1, (2, 1, 0)), (1, (2, 3, 4))):
            distance = 1
            for state, run in enumerate(order):
                while runs[run] <= longest and self.dark(x + sign * distance * dx, y + sign * distance * dy) == (state != 1):
                    # The light surroundings go on forever outside the image.
                    runs[run] += 1
                    distance += 1
            ends.append(distance)
        module = self.module_of(runs)
        if module is None:
            return None
        return (x * dx + y * dy) + (ends[1] - ends[0] + 1) / 2, module

    def finders(self) -> List[QRFinder]:
        """The finder pattern candidates, those crossed most often first."""
        step = max(1, self.raster.height // self.SCAN_LINES)
        found = self.scan(step)
        if len(found) < 3 and step > 1:
            found = self.scan(1)
        return sorted(found, key=lambda finder: -finder.hits)[:self.MAX_FINDERS]

    def scan(self, step: int) -> List[QRFinder]:
        """The candidates crossed by at least MIN_HITS of the lines step pixels apart."""
        found: List[QRFinder] = []
        cells: Dict[Tuple[int, int], List[QRFinder]] = {}
        width = self.raster.width
        for y in range(step // 2, self.raster.height, step):
            starts = [0]
            colors = [self.dark(0, y)]
            for x in range(1, width):
                color = self.dark(x, y)
                if color != colors[-1]:
                    starts.append(x)
                    colors.append(color)
            starts.append(width)
            for i in range(0 if colors[0] else 1, len(colors) - 4, 2):
                runs = [starts[j + 1] - starts[j] for j in range(i, i + 5)]
                module = self.module_of(runs)
                if module is None:
                    continue
                x = (starts[i + 2] + starts[i + 3]) // 2
                longest = sum(runs)
                vertical = self.cross(x, y, 0, 1, longest)
                if vertical is None:
                    continue
                horizontal = self.cross(x, math.floor(vertical[0]), 1, 0, longest)
                if horizontal is None:
                    continue
                self.merge(found, cells, QRFinder(horizontal[0], vertical[0], (horizontal[1] + vertical[1]) / 2))
        return [finder for finder in found if finder.hits >= self.MIN_HITS]

    @classmethod
    def merge(cls, found: List[QRFinder], cells: Dict[Tuple[int, int], List[QRFinder]], new: QRFinder) -> None:
        """Adds new to the candidate at its place, or to found if there is none.

        cells holds the candidates that reach into each cell of the image, so
        that only those nearby are compared.
        """
        for old in cells.get((math.floor(new.x) // cls.CELL, math.floor(new.y) // cls.CELL), ()):
            if max(abs(old.x - new.x), abs(old.y - new.y)) < 2 * old.module:
                total = old.hits + 1
                old.x = (old.x * old.hits + new.x) / total
                old.y = (old.y * old.hits + new.y) / total
                old.module = (old.module * old.hits + new.module) / total
                old.hits = total
                return
        found.append(new)
        reach = 2 * new.module
        for column in range(math.floor(new.x - reach) // cls.CELL, math.floor(new.x + reach) // cls.CELL + 1):
            for row in range(math.floor(new.y - reach) // cls.CELL, math.floor(new.y + reach) // cls.CELL + 1):
                cells.setdefault((column, row), []).append(new)

    # Symbols

    def locations(self) -> Iterator[QRLocation]:
        """Yields the possible places of QR codes of this polarity, the likelier ones first."""
        finders = self.finders()
        triples = []
        for i, corner in enumerate(finders):
            for j, a in enumerate(finders):
                for k in range(j + 1, len(finders)):
                    if i in (j, k):
                        continue
                    b = finders[k]
                    score = self.triple_score(corner, a, b)
                    if score is not None:
                        triples.append((score, corner, a, b))
        triples.sort(key=lambda triple: triple[0])
        for _, corner, a, b in triples[:self.MAX_TRIPLES]:
            turn = (a.x - corner.x) * (b.y - corner.y) - (a.y - corner.y) * (b.x - corner.x)
            right, bottom = (a, b) if turn > 0 else (b, a)
            # The second order reads a mirrored symbol.
            for right, bottom in ((right, bottom), (bottom, right)):
                yield from self.fit(corner, right, bottom)

    @staticmethod
    def triple_score(corner: QRFinder, a: QRFinder, b: QRFinder) -> Optional[float]:
        """How far three finders are from a right-angled corner; None if too far."""
        ax, ay, bx, by = a.x - corner.x, a.y - corner.y, b.x - corner.x, b.y - corner.y
        lengths = math.hypot(ax, ay), math.hypot(bx, by)
        modules = [corner.module, a.module, b.module]
        # 14 modules at least, which look like 9.9 at 45 degrees.
        if min(lengths) < 9 * min(modules) or max(modules) > 2 * min(modules):
            return None
        cosine = abs(ax * bx + ay * by) / (lengths[0] * lengths[1])
        ratio = max(lengths) / min(lengths)
        if cosine > 0.4 or ratio > 1.8:
            return None
        return cosine + (ratio - 1) + (max(modules) / min(modules) - 1)

    def span(self, finder: QRFinder, target: QRFinder) -> float:
        """The module size of finder along the line to target."""
        length = math.hypot(target.x - finder.x, target.y - finder.y)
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

    def fit(self, corner: QRFinder, right: QRFinder, bottom: QRFinder) -> Iterator[QRLocation]:
        """Yields the symbols with these finder patterns, by how well their timing patterns match."""
        estimate = 0.0
        for other in (right, bottom):
            module = (self.span(corner, other) + self.span(other, corner)) / 2
            estimate += math.hypot(other.x - corner.x, other.y - corner.y) / module / 2
        # Checked before the fourth corner is searched for, which takes far longer.
        if not (self.alternates(corner, right, bottom, estimate + 7) and self.alternates(corner, bottom, right, estimate + 7)):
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
            if score >= 0.7:
                fits.append((-score, abs(offset), QRLocation(size, transform, self.inverted)))
        fits.sort(key=lambda fit: fit[:2])
        for _, _, location in fits:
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
            place = self.alignment(affine, size) if size > QRCode.size_of(1) else None
            if place is not None:
                return Homography.from_points(source + [(size - 6.5, size - 6.5)], target + [place])
            return self.settle(source + [(far, far)], target + [affine.apply(far, far)], size)
        except ValueError:
            return None

    def alignment(self, transform: Homography, size: int) -> Optional[Point]:
        """The pixel at the center of the alignment pattern nearest the fourth corner."""
        # Half module steps. Perspective moves the pattern in proportion to the size.
        reach = 2 * max(4, size // 5)
        best = 0
        places: List[Tuple[float, float]] = []
        for i in range(-reach, reach + 1):
            for j in range(-reach, reach + 1):
                x, y = size - 6.5 + j / 2, size - 6.5 + i / 2
                score = 0
                for row in range(-2, 3):
                    for column in range(-2, 3):
                        dark = self.dark_at(transform.apply(x + column, y + row))
                        score += dark == (max(abs(row), abs(column)) != 1)
                    if score + (2 - row) * 5 < max(best, 22):
                        break
                if score < max(best, 22):
                    continue
                if score > best:
                    best, places = score, []
                places.append((x, y))
        if not places:
            return None
        # Of the places that match equally well, the nearest to the estimate.
        x, y = min(places, key=lambda p: (p[0] - size + 6.5) ** 2 + (p[1] - size + 6.5) ** 2)
        for _ in range(2):
            x += self.offset(transform, x, y, 1, 0)
            y += self.offset(transform, x, y, 0, 1)
        return transform.apply(x, y)

    def offset(self, transform: Homography, x: float, y: float, dx: int, dy: int) -> float:
        """How far the middle of the dark module at (x, y) is along (dx, dy),
        in modules; 0 if what is there does not have the width of a module."""
        ends = []
        for sign in (1, -1):
            distance = 0.0
            while distance < 1.5 and self.dark_at(transform.apply(x + sign * distance * dx, y + sign * distance * dy)):
                distance += 0.0625
            ends.append(distance)
        return (ends[0] - ends[1]) / 2 if 0.5 <= ends[0] + ends[1] <= 1.75 else 0.0

    def settle(self, source: List[Point], target: List[Point], size: int) -> Homography:
        """The map that takes source to target, with the last target moved to
        where the modules of the fourth quarter are most uniform."""
        module = math.hypot(target[1][0] - target[0][0], target[1][1] - target[0][1]) / (size - 7)
        best = Homography.from_points(source, target)
        score = self.uniformity(best, size)
        place = target[3]
        step = module / 2
        for reach in (min(max(4, size // 5), 8), 1, 1, 1):
            center = place
            for i in range(-reach, reach + 1):
                for j in range(-reach, reach + 1):
                    moved = (center[0] + j * step, center[1] + i * step)
                    try:
                        candidate = Homography.from_points(source, target[:3] + [moved])
                        value = self.uniformity(candidate, size)
                    except ValueError:
                        continue
                    if value > score:
                        best, score, place = candidate, value, moved
            step /= 2
        return best

    def uniformity(self, transform: Homography, size: int) -> int:
        """How many points of the modules in the fourth quarter are as dark as the center of their module."""
        score = 0
        step = max(1, size // 16)
        for row in range(size // 2, size, step):
            for column in range(size // 2, size, step):
                center = self.dark_at(transform.apply(column + 0.5, row + 0.5))
                for dx, dy in ((0.15, 0.15), (0.85, 0.15), (0.15, 0.85), (0.85, 0.85)):
                    score += self.dark_at(transform.apply(column + dx, row + dy)) == center
        return score

    def timing_score(self, size: int, transform: Homography) -> float:
        """The share of the timing pattern modules that are as they should be."""
        matches = 0
        for i in range(8, size - 8):
            for x, y in ((i + 0.5, 6.5), (6.5, i + 0.5)):
                try:
                    matches += self.dark_at(transform.apply(x, y)) == (i % 2 == 0)
                except ValueError:
                    pass
        return matches / (2 * (size - 16))

    @staticmethod
    def sample(raster: Raster, location: QRLocation) -> List[List[RGB]]:
        """The color of each module: the mean of nine points around its center."""
        out = []
        for row in range(location.size):
            line = []
            for column in range(location.size):
                total = [0, 0, 0]
                for dy in (0.3, 0.5, 0.7):
                    for dx in (0.3, 0.5, 0.7):
                        x, y = location.transform.apply(column + dx, row + dy)
                        color = raster.pixel(min(max(math.floor(x), 0), raster.width - 1),
                                             min(max(math.floor(y), 0), raster.height - 1))
                        for i in range(3):
                            total[i] += color[i]
                line.append(((total[0] + 4) // 9, (total[1] + 4) // 9, (total[2] + 4) // 9))
            out.append(line)
        return out
