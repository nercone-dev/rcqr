from __future__ import annotations

from typing import ClassVar, List, Optional, Tuple

from .light import Light
from .raster import Raster

class Burst:
    """Images of the same scene, one after another, that are added up, as
    cameras do it in the dark. Begins with one; raises ValueError if it is too
    small to tell how the next ones moved.

    The noise of each is another one, so less of it is left the more there
    are. Between them the camera moves a little: each image is moved to where
    it fits the first one best, by whole pixels. shift tells how much further
    the last image shows what the first one shows, in pixels to the right and
    down.
    """

    # Further images would be counted wrong in Rust.
    MAX_COUNT: ClassVar[int] = 255
    # The image is made half as large so often, and as often is the shift made more exact.
    LEVELS: ClassVar[int] = 5
    # How far an image may have moved since the last one, in pixels of the smallest level.
    REACH: ClassVar[int] = 2
    # The smallest side of a level. In a smaller one there is too little to compare.
    MIN_SIDE: ClassVar[int] = 32
    # The image is made so much brighter at most.
    MAX_GAIN: ClassVar[int] = 16
    __slots__ = ("width", "height", "levels", "table", "sums", "counts", "count", "shift")

    def __init__(self, raster: Raster) -> None:
        self.width: int = raster.width
        self.height: int = raster.height
        # The first image made half as large once, twice, ..., in which the others are looked for.
        self.levels: List[Light] = self.levels_of(raster)
        self.table: List[int] = [int(Light.of_srgb(value) * Light.MAX + 0.5) for value in range(256)]
        # For each row of the first image, the light of all images in each channel of its pixels.
        self.sums: List[List[int]] = [[0] * (self.width * 3) for _ in range(self.height)]
        # The number of images that have each pixel.
        self.counts: List[List[int]] = [[0] * self.width for _ in range(self.height)]
        self.count: int = 0
        self.shift: Tuple[int, int] = (0, 0)
        self._put(raster)

    @classmethod
    def levels_of(cls, raster: Raster) -> List[Light]:
        if min(raster.width, raster.height) // 2 < cls.MIN_SIDE:
            raise ValueError("the image is too small")
        levels = [Light.from_luma(raster.to_luma()).halved()]
        while len(levels) < cls.LEVELS and min(levels[-1].width, levels[-1].height) >= 2 * cls.MIN_SIDE:
            levels.append(levels[-1].halved())
        return levels

    def add(self, raster: Raster) -> bool:
        """Adds the next image, and tells whether it could be: not if it has
        another size, if it shows less than half of what the first one shows,
        or if there are MAX_COUNT."""
        if (raster.width, raster.height) != (self.width, self.height) or self.count >= self.MAX_COUNT:
            return False
        levels = self.levels_of(raster)
        x, y = self.shift
        for number in range(len(levels) - 1, -1, -1):
            scale = 2 << number
            # Rounded to the nearest.
            middle = (x + scale // 2) // scale, (y + scale // 2) // scale
            found = self.nearest(self.levels[number], levels[number], middle, self.REACH if number == len(levels) - 1 else 1)
            if found is None:
                return False
            x, y = found[0] * scale, found[1] * scale
        self.shift = (x, y)
        self._put(raster)
        return True

    @staticmethod
    def nearest(first: Light, next_: Light, middle: Tuple[int, int], reach: int) -> Optional[Tuple[int, int]]:
        """Of the shifts up to reach pixels from middle, that with which the
        images differ the least; None if they would have less than half in
        common."""
        steps = [(x, y) for y in range(-reach, reach + 1) for x in range(-reach, reach + 1)]
        # Of equal ones the nearest counts. Where there is nothing to see, all are equal.
        steps.sort(key=lambda step: step[0] ** 2 + step[1] ** 2)
        shifts = [(middle[0] + x, middle[1] + y) for x, y in steps]
        margin = max(max(abs(x), abs(y)) for x, y in shifts)
        if margin * 4 > min(first.width, first.height):
            return None
        differences = first.differences(next_, margin, shifts)
        return shifts[differences.index(min(differences))]

    def _put(self, raster: Raster) -> None:
        (right, down), width, table = self.shift, self.width, self.table
        first, end = max(-right, 0), width - max(right, 0)
        for y in range(max(-down, 0), self.height - max(down, 0)):
            start = ((y + down) * width + right) * 3
            seen = raster.data[start + first * 3:start + end * 3]
            line, count = self.sums[y], self.counts[y]
            line[first * 3:end * 3] = [total + table[value] for total, value in zip(line[first * 3:end * 3], seen)]
            count[first:end] = [number + 1 for number in count[first:end]]
        self.count += 1

    def image(self) -> Raster:
        """The mean of the images, where the first one has its pixels. It is
        made brighter if it is dark, as the 256 values of an image would show
        too little of it otherwise."""
        # By the smallest level, in which single bright pixels do not count.
        brightest = max(self.levels[-1].data)
        gain = min(max(256 * 52000 // max(brightest, 1), 256), 256 * self.MAX_GAIN)
        table = [int(Light.to_srgb((light + 0.5) * 16 / Light.MAX) + 0.5) for light in range(4096)]
        most = Light.MAX
        data = bytearray()
        for line, count in zip(self.sums, self.counts):
            times = [number or 1 for number in count for _ in range(3)]
            data += bytes([table[min(total // number * gain // 256, most) // 16] for total, number in zip(line, times)])
        return Raster(self.width, self.height, bytes(data))
