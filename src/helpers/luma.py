import math
from typing import Tuple

class Luma:
    """The brightness of an image: one value of 0 to 255 per pixel, row by row
    from the top left. Made by Raster.to_luma."""

    __slots__ = ("width", "height", "data")

    def __init__(self, width: int, height: int, data: bytes) -> None:
        if width < 1 or height < 1 or len(data) != width * height:
            raise ValueError("image data does not match its size")
        self.width: int = width
        self.height: int = height
        self.data: bytes = bytes(data)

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
