"""Local sampling for codes on a bent surface."""

from __future__ import annotations

import math
from typing import List, Optional, Sequence

from .homography import Homography, Point
from .luma import Luma
from .raster import RGB, Raster

class Warp:
    """A bilinear map through the finder and alignment patterns, with
    corrections for the edges seen in overlapping strips of the image."""

    def __init__(self, size: int, affine: Homography, alignment: Point) -> None:
        self.size = size
        self.affine = affine
        self.align = size - 6.5
        x, y = affine.apply(self.align, self.align)
        self.dx = (alignment[0] - x) / (self.align - 3.5) ** 2
        self.dy = (alignment[1] - y) / (self.align - 3.5) ** 2

    def project(self, x: float, y: float) -> Point:
        u, v = self.affine.apply(x, y)
        weight = (x - 3.5) * (y - 3.5)
        return u + self.dx * weight, v + self.dy * weight

    def trace(self, luma: Luma, inverted: bool, vertical: bool, mid: int, prior: Optional[List[int]]) -> List[int]:
        """The best path of module boundaries along a strip. Positions are
        offsets in eighths of a module. A step may change by up to 3 eighths."""
        def value(x: float, y: float) -> float:
            point = self.project(y, x) if vertical else self.project(x, y)
            return luma.at(*point)

        rows = range(max(0, mid - 2), min(mid + 3, self.size))
        profiles = [[value(i / 8, j + 0.5) for i in range(-16, self.size * 8 + 17)] for j in rows]
        scores = [0.0 if k == 0 else -math.inf for k in range(-12, 13)]
        steps = []
        for n in range(self.size + 1):
            # Near a known pattern, its position is a stronger constraint.
            anchor = ((n < 8 and (mid <= 7 or mid >= self.size - 8)) or (mid <= 7 and n > self.size - 8)
                      or (self.size > 21 and max(abs(n - self.align), abs(mid - self.align)) <= 2.5))
            best = []
            previous = []
            for k in range(-12, 13):
                i = 16 + n * 8 + k
                edge = sum(min(120.0, abs(p[i + 2] - p[i - 2])) for p in profiles) / len(rows)
                # The timing pattern tells which way the brightness changes.
                if 6 in rows and 8 <= n <= self.size - 8:
                    p = profiles[6 - rows.start]
                    change = (p[i - 3] - p[i + 3]) * (1 if (n % 2 == 0) != inverted else -1)
                    edge += 0.3 * max(-120.0, min(120.0, change))
                edge -= (2 if anchor else 0.035) * k * k
                if prior is not None:
                    edge -= 0.6 * (k - prior[n]) ** 2
                # Prefer even spacing, but allow a crease to compress a row.
                score, j = max((scores[j + 12] - 4 * (k - j) ** 2, j)
                               for j in range(max(-12, k - 3), min(12, k + 3) + 1))
                best.append(score + edge)
                previous.append(j)
            steps.append(previous)
            scores = best
        k = scores.index(max(scores)) - 12
        path = []
        for previous in reversed(steps):
            path.append(k)
            k = previous[k + 12]
        return path[::-1]

    def offsets(self, luma: Luma, inverted: bool, vertical: bool) -> List[List[float]]:
        # Start on the timing pattern. Each strip guides its neighbors.
        paths = [self.trace(luma, inverted, vertical, 6, None)]
        for mid in range(10, self.size, 4):
            paths.append(self.trace(luma, inverted, vertical, mid, paths[-1]))
        paths.insert(0, self.trace(luma, inverted, vertical, 2, paths[0]))
        return [[(a + b) / 16 for a, b in zip(path, path[1:])] for path in paths]

    @staticmethod
    def offset(offsets: Sequence[Sequence[float]], x: int, y: int) -> float:
        strip = min(max((y - 2) / 4, 0), len(offsets) - 1)
        a, b = offsets[math.floor(strip)][x], offsets[math.ceil(strip)][x]
        return a + (b - a) * (strip - math.floor(strip))

    def sample(self, raster: Raster, luma: Luma, inverted: bool) -> List[List[RGB]]:
        across, down = (self.offsets(luma, inverted, vertical) for vertical in (False, True))

        def pixel(x: int, y: int) -> RGB:
            u, v = self.project(x + 0.5 + self.offset(across, x, y), y + 0.5 + self.offset(down, y, x))
            return raster.pixel(min(max(int(u), 0), raster.width - 1), min(max(int(v), 0), raster.height - 1))

        return [[pixel(x, y) for x in range(self.size)] for y in range(self.size)]
