import math
from typing import ClassVar, List, Sequence, Tuple

class Luma:
    """The brightness of an image: one value of 0 to 255 per pixel, row by row
    from the top left. Made by Raster.to_luma."""

    # What the four pixels around a place a quarter of the way from the second to the third
    # count there, in 128ths, if a smooth curve goes through all of them (Catmull-Rom).
    CURVE: ClassVar[Tuple[int, int, int, int]] = (-9, 111, 29, -3)
    __slots__ = ("width", "height", "data")

    def __init__(self, width: int, height: int, data: bytes) -> None:
        if width < 1 or height < 1 or len(data) != width * height:
            raise ValueError("image data does not match its size")
        self.width: int = width
        self.height: int = height
        self.data: bytes = bytes(data)

    def doubled(self) -> "Luma":
        """The same image with twice as many pixels in each direction, on
        smooth curves through those here."""
        width = self.width
        rows: List[bytes] = []
        for y in range(self.height):
            row = self.data[y * width:(y + 1) * width]
            # Outside the image, its border goes on.
            line = [row[0], row[0], *row, row[-1], row[-1]]
            wide = [0] * (width * 2)
            wide[::2] = self.curve(line[3:], line[2:], line[1:], line, width)
            wide[1::2] = self.curve(line[1:], line[2:], line[3:], line[4:], width)
            rows.append(bytes(wide))
        rows = [rows[0], rows[0], *rows, rows[-1], rows[-1]]
        out = bytearray()
        for y in range(2, self.height + 2):
            out += bytes(self.curve(rows[y + 1], rows[y], rows[y - 1], rows[y - 2], width * 2))
            out += bytes(self.curve(rows[y - 1], rows[y], rows[y + 1], rows[y + 2], width * 2))
        return Luma(width * 2, self.height * 2, bytes(out))

    @classmethod
    def curve(cls, far: Sequence[int], near: Sequence[int], after: Sequence[int], last: Sequence[int], count: int) -> List[int]:
        """The brightness a quarter of the way from near to after, of which far and last are the neighbors."""
        p, q, r, s = cls.CURVE
        values = [(a * p + b * q + c * r + d * s + 64) // 128 for a, b, c, d, _ in zip(far, near, after, last, range(count))]
        return [0 if value < 0 else 255 if value > 255 else value for value in values]

    def at(self, x: float, y: float) -> float:
        """The value between the centers of the pixels around a point, in
        proportion to how near they are. Pixel (0, 0) covers the points from
        (0, 0) to (1, 1); outside the image, its border goes on."""
        left, right, dx = self.split(x, self.width)
        top, bottom, dy = self.split(y, self.height)
        data = self.data
        top *= self.width
        bottom *= self.width
        a = data[top + left] + (data[top + right] - data[top + left]) * dx
        b = data[bottom + left] + (data[bottom + right] - data[bottom + left]) * dx
        return a + (b - a) * dy

    @staticmethod
    def split(value: float, size: int) -> Tuple[int, int, float]:
        """The two pixels whose centers are around a coordinate, and how far
        it is on the way from the first to the second."""
        value = min(max(value - 0.5, 0.0), size - 1.0)
        whole = math.floor(value)
        return whole, min(whole + 1, size - 1), value - whole
