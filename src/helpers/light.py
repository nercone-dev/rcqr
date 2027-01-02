from __future__ import annotations

from array import array
from typing import ClassVar, Iterable, List, Sequence, Tuple

from .luma import Luma

class Light:
    """An image with one number per pixel in proportion to the light there, 0
    to 65535, row by row from the top left.

    Lenses blur light, and sensors add noise to it. So both can be undone
    here, while the values in the files of images are on a curve. Made from
    a Luma, and turned into one again. It is computed with whole numbers
    alone, so that every implementation gives the same results.
    """

    MAX: ClassVar[int] = 65535
    # Where the light differs by less than this, evened does not show it any larger.
    MIN_RANGE: ClassVar[int] = 131
    # The pixels on each side of a tile, for which evened knows the range.
    TILE: ClassVar[int] = 16
    # The fraction bits of the factors there.
    FRACTION: ClassVar[int] = 12
    # How much of the differences between an image, the same softened, and softened again
    # sharpened adds: first the finest details, then those twice as large.
    FINE: ClassVar[int] = 4
    COARSE: ClassVar[int] = 12
    __slots__ = ("width", "height", "data")

    def __init__(self, width: int, height: int, data: Iterable[int]) -> None:
        # A list would take a whole object for each pixel.
        data = array("H", data)
        if width < 1 or height < 1 or len(data) != width * height:
            raise ValueError("image data does not match its size")
        self.width: int = width
        self.height: int = height
        self.data: array[int] = data

    @staticmethod
    def of_srgb(value: float) -> float:
        """The share of the full light that an sRGB value of 0 to 255 stands for."""
        value /= 255
        return value / 12.92 if value <= 0.04045 else ((value + 0.055) / 1.055) ** 2.4

    @staticmethod
    def to_srgb(light: float) -> float:
        """The sRGB value that stands for a share of the full light."""
        light = min(max(light, 0.0), 1.0)
        return 255 * (light * 12.92 if light <= 0.0031308 else 1.055 * light ** (1 / 2.4) - 0.055)

    @classmethod
    def from_luma(cls, luma: Luma) -> Light:
        table = [int(cls.of_srgb(value) * cls.MAX + 0.5) for value in range(256)]
        return cls(luma.width, luma.height, (table[value] for value in luma.data))

    def row(self, y: int) -> List[int]:
        return self.data[y * self.width:(y + 1) * self.width].tolist()

    def differences(self, other: Light, margin: int, shifts: Sequence[Tuple[int, int]]) -> List[int]:
        """For each shift (right and down, in pixels), how much this image
        differs from another one that shows the same that much further:
        the sum of the mean differences in every second row. Nothing is
        compared within margin pixels of the border, which no shift may
        exceed."""
        width, height = self.width, self.height
        if ((other.width, other.height) != (width, height) or margin * 2 >= width or margin * 2 + 1 >= height
                or any(max(abs(x), abs(y)) > margin for x, y in shifts)):
            raise ValueError("the images cannot be compared that way")
        out = [0] * len(shifts)
        for y in range(margin, margin + (height - 2 * margin) // 2 * 2, 2):
            here = self.data[y * width + margin:(y + 1) * width - margin]
            for i, (right, down) in enumerate(shifts):
                start = (y + down) * width + right
                there = other.data[start + margin:start + width - margin]
                out[i] += sum([abs(a - b) for a, b in zip(here, there)]) // (width - 2 * margin)
        return out

    def halved(self) -> Light:
        """Half as large, with the mean of each four pixels. Raises
        ValueError if nothing would be left."""
        width, height = self.width // 2, self.height // 2
        data = array("H")
        for y in range(height):
            above, below = self.row(y * 2)[:width * 2], self.row(y * 2 + 1)[:width * 2]
            data.extend([(a + b + c + d + 2) // 4 for a, b, c, d in zip(above[::2], above[1::2], below[::2], below[1::2])])
        return Light(width, height, data)

    def softened(self) -> Light:
        """A little blurred, which takes away most of the noise: each pixel
        counts four times, those beside it twice, and the diagonal ones once.
        Outside the image, its border goes on."""
        data = array("H")
        above, here = self.row(0), self.row(0)
        for y in range(self.height):
            below = self.row(min(y + 1, self.height - 1))
            line = [a + 2 * b + c for a, b, c in zip(above, here, below)]
            data.extend([(a + 2 * b + c + 8) // 16 for a, b, c in zip([line[0], *line], line, [*line[1:], line[-1]])])
            above, here = here, below
        return Light(self.width, self.height, data)

    def sharpened(self, soft: Light) -> Light:
        """With details of a few pixels made stronger, which undoes blur.
        soft is this image softened."""
        if (soft.width, soft.height) != (self.width, self.height):
            raise ValueError("the images differ in size")
        fine, middle, coarse, most = self.FINE, 1 - self.FINE + self.COARSE, self.COARSE, self.MAX
        values = (fine * a + middle * b - coarse * c for a, b, c in zip(self.data, soft.data, soft.softened().data))
        return Light(self.width, self.height, (0 if value < 0 else most if value > most else value for value in values))

    def evened(self, base: Light) -> Luma:
        """The image with the same contrast everywhere: from the darkest to
        the brightest place around, each pixel has a brightness of 0 to 255.
        These places are looked for in base, which may be this image or one
        with less noise."""
        if (base.width, base.height) != (self.width, self.height):
            raise ValueError("the images differ in size")
        tile, whole, width, fraction = self.TILE, self.TILE * 2, self.width, self.FRACTION
        columns, rows = (width + tile - 1) // tile, (self.height + tile - 1) // tile
        low: List[List[int]] = []
        high: List[List[int]] = []
        for top in range(0, self.height, tile):
            lines = [base.row(y) for y in range(top, min(top + tile, self.height))]
            # By column first, which leaves one line for the tiles.
            darkest, brightest = list(map(min, *lines)) if len(lines) > 1 else lines[0], list(map(max, *lines)) if len(lines) > 1 else lines[0]
            low.append([min(darkest[x:x + tile]) for x in range(0, width, tile)])
            high.append([max(brightest[x:x + tile]) for x in range(0, width, tile)])
        least: List[List[int]] = []
        factors: List[List[int]] = []
        for row in range(rows):
            near = range(max(row, 1) - 1, min(row + 2, rows))
            least.append([min(min(low[r][max(c, 1) - 1:c + 2]) for r in near) for c in range(columns)])
            most = [max(max(high[r][max(c, 1) - 1:c + 2]) for r in near) for c in range(columns)]
            factors.append([(255 << fraction) // max(b - a, self.MIN_RANGE) for a, b in zip(least[row], most)])
        # Between the centers of tiles, both are interpolated. For each pixel of a row, the
        # tiles before and after it, and how far it is on the way.
        ways = []
        for part in range(columns + 1):
            first, second = max(part, 1) - 1, min(part, columns - 1)
            for x in range(max(part * tile, tile // 2) - tile // 2, min(part * tile + tile // 2, width)):
                way = x * 2 + 1 + tile - part * whole
                ways.append((first, second, whole - way, way))
        out = bytearray()
        for y in range(self.height):
            down = max(y * 2 + 1, tile) - tile
            above, way = divmod(down, whole)
            below = min(above + 1, rows - 1)
            lows = [(a * (whole - way) + b * way) // whole for a, b in zip(least[above], least[below])]
            scales = [(a * (whole - way) + b * way) // whole for a, b in zip(factors[above], factors[below])]
            values = [(light - (lows[a] * p + lows[b] * q) // whole) * ((scales[a] * p + scales[b] * q) // whole) >> fraction
                      for light, (a, b, p, q) in zip(self.row(y), ways)]
            out += bytes([0 if value < 0 else 255 if value > 255 else value for value in values])
        return Luma(width, self.height, bytes(out))
