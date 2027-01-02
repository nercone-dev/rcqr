import struct
import zlib
from itertools import accumulate
from typing import Callable, ClassVar, Dict, Iterator, List, Optional, Sequence, Tuple

from .luma import Luma

RGB = Tuple[int, int, int]

class Raster:
    """An image of 8-bit RGB pixels, row by row from the top left."""

    PNG_SIGNATURE: ClassVar[bytes] = b"\x89PNG\r\n\x1a\n"
    # Channels of each PNG color type and the bit depths it allows.
    PNG_CHANNELS: ClassVar[Dict[int, int]] = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}
    PNG_DEPTHS: ClassVar[Dict[int, Tuple[int, ...]]] = {
        0: (1, 2, 4, 8, 16), 2: (8, 16), 3: (1, 2, 4, 8), 4: (8, 16), 6: (8, 16),
    }
    # (first x, first y, step x, step y) of each Adam7 pass.
    PNG_ADAM7: ClassVar[Tuple[Tuple[int, int, int, int], ...]] = (
        (0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2),
    )
    MAX_PIXELS: ClassVar[int] = 1 << 26

    __slots__ = ("width", "height", "data")

    def __init__(self, width: int, height: int, data: bytes) -> None:
        if width < 1 or height < 1 or len(data) != width * height * 3:
            raise ValueError("image data does not match its size")
        self.width: int = width
        self.height: int = height
        self.data: bytes = bytes(data)

    def pixel(self, x: int, y: int) -> RGB:
        if not (0 <= x < self.width and 0 <= y < self.height):
            raise IndexError("pixel is outside the image")
        i = (y * self.width + x) * 3
        return self.data[i], self.data[i + 1], self.data[i + 2]

    def part(self, x: int, y: int, width: int, height: int) -> "Raster":
        """The part of the image with this size whose top left pixel is at
        (x, y). Raises ValueError if it is empty or not inside the image."""
        if not (0 <= x and 0 <= y and 1 <= width <= self.width - x and 1 <= height <= self.height - y):
            raise ValueError("image data does not match its size")
        rows = ((row * self.width + x) * 3 for row in range(y, y + height))
        return Raster(width, height, b"".join([self.data[first:first + width * 3] for first in rows]))

    @staticmethod
    def luma(color: RGB) -> int:
        """Rec. 601 luma of a color, 0 to 255."""
        return (299 * color[0] + 587 * color[1] + 114 * color[2] + 500) // 1000

    def to_luma(self) -> Luma:
        """The luma of every pixel."""
        red, green, blue = ([weight * value for value in range(256)] for weight in (299, 587, 114))
        data = self.data
        return Luma(self.width, self.height, bytes([
            (red[r] + green[g] + blue[b] + 500) // 1000 for r, g, b in zip(data[::3], data[1::3], data[2::3])]))

    def to_png(self) -> bytes:
        stride = self.width * 3
        rows = b"".join(b"\0" + self.data[y * stride:(y + 1) * stride] for y in range(self.height))
        header = struct.pack(">IIBBBBB", self.width, self.height, 8, 2, 0, 0, 0)
        return (self.PNG_SIGNATURE + self.png_chunk(b"IHDR", header)
                + self.png_chunk(b"IDAT", zlib.compress(rows, 9)) + self.png_chunk(b"IEND", b""))

    @staticmethod
    def png_chunk(name: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + name + data + struct.pack(">I", zlib.crc32(name + data))

    @classmethod
    def from_png(cls, png: bytes, max_pixels: int = MAX_PIXELS) -> "Raster":
        """Reads a PNG image of any color type, bit depth and interlacing.

        Transparent pixels are blended with white, and 16-bit samples keep
        their upper 8 bits. An image of more than max_pixels pixels is
        refused before its pixels are decompressed.
        """
        png = bytes(png)
        if png[:8] != cls.PNG_SIGNATURE:
            raise ValueError("not a PNG image")
        chunks = cls.png_chunks(png)
        name, header = next(chunks)
        if name != b"IHDR" or len(header) != 13:
            raise ValueError("invalid PNG image")
        width, height, depth, kind, compression, filtering, interlace = struct.unpack(">IIBBBBB", header)
        if (width < 1 or height < 1 or depth not in cls.PNG_DEPTHS.get(kind, ())
                or compression != 0 or filtering != 0 or interlace not in (0, 1)):
            raise ValueError("invalid PNG image")
        if width * height > max_pixels:
            raise ValueError("image is too large")
        palette: List[RGB] = []
        transparency: Optional[bytes] = None
        compressed = bytearray()
        seen = {b"IHDR"}
        previous_name = b"IHDR"
        for name, data in chunks:
            repeated = name in (b"IHDR", b"PLTE", b"tRNS") and name in seen
            late = name in (b"PLTE", b"tRNS") and b"IDAT" in seen
            split = name == b"IDAT" and name in seen and previous_name != name
            if repeated or late or split:
                raise ValueError("invalid PNG image")
            seen.add(name)
            previous_name = name
            if name == b"PLTE":
                if len(data) % 3 != 0 or not 3 <= len(data) <= 768:
                    raise ValueError("invalid PNG image")
                palette = [(data[i], data[i + 1], data[i + 2]) for i in range(0, len(data), 3)]
            elif name == b"tRNS":
                if kind in (4, 6) or len(data) > (len(palette) if kind == 3 else cls.PNG_CHANNELS[kind] * 2):
                    raise ValueError("invalid PNG image")
                transparency = data
            elif name == b"IDAT":
                compressed += data
            elif name == b"IEND":
                if data:
                    raise ValueError("invalid PNG image")
            elif name[0:1].isupper():
                raise ValueError("invalid PNG image")
        if kind == 3 and not palette:
            raise ValueError("invalid PNG image")

        channels = cls.PNG_CHANNELS[kind]
        passes = cls.PNG_ADAM7 if interlace else ((0, 0, 1, 1),)
        layout = []
        size = 0
        for x0, y0, dx, dy in passes:
            columns = (width - x0 + dx - 1) // dx if width > x0 else 0
            lines = (height - y0 + dy - 1) // dy if height > y0 else 0
            if columns and lines:
                stride = (columns * channels * depth + 7) // 8
                layout.append((x0, y0, dx, dy, columns, lines, stride))
                size += lines * (stride + 1)
        try:
            raw = zlib.decompressobj().decompress(bytes(compressed), size)
        except zlib.error:
            raise ValueError("invalid PNG image") from None
        if len(raw) != size:
            raise ValueError("invalid PNG image")

        planes = cls.png_planes(kind, depth, palette, transparency)
        out = bytearray(width * height * 3)
        unit = max(1, channels * depth // 8)
        position = 0
        for x0, y0, dx, dy, columns, lines, stride in layout:
            previous = bytes(stride)
            for line in range(lines):
                row = cls.png_unfilter(raw[position], bytearray(raw[position + 1:position + 1 + stride]), previous, unit)
                position += stride + 1
                previous = row
                start = ((y0 + line * dy) * width + x0) * 3
                if kind == 2 and depth == 8 and dx == 1 and transparency is None:
                    out[start:start + width * 3] = row
                    continue
                for channel, values in enumerate(planes(row, columns)):
                    out[start + channel:start + (columns - 1) * dx * 3 + 3:dx * 3] = values
        return cls(width, height, bytes(out))

    @classmethod
    def png_chunks(cls, png: bytes) -> Iterator[Tuple[bytes, bytes]]:
        """The name and the data of each chunk up to IEND. Not all at once, as a
        file can have millions of them that mean nothing. Raises ValueError as
        soon as one is damaged."""
        position = 8
        while True:
            if position + 12 > len(png):
                raise ValueError("invalid PNG image")
            length = struct.unpack_from(">I", png, position)[0]
            end = position + 12 + length
            if end > len(png):
                raise ValueError("invalid PNG image")
            name = png[position + 4:position + 8]
            data = png[position + 8:end - 4]
            if struct.unpack_from(">I", png, end - 4)[0] != zlib.crc32(name + data):
                raise ValueError("invalid PNG image")
            yield name, data
            position = end
            if name == b"IEND":
                return

    @staticmethod
    def png_unfilter(kind: int, row: bytearray, previous: bytes, unit: int) -> bytes:
        if kind == 0:
            return bytes(row)
        if kind == 1:
            for i in range(min(unit, len(row))):
                row[i::unit] = bytes([value & 255 for value in accumulate(row[i::unit])])
            return bytes(row)
        if kind == 2:
            return bytes([(value + up) & 255 for value, up in zip(row, previous)])
        if kind not in (3, 4):
            raise ValueError("invalid PNG image")
        for i in range(min(unit, len(row))):
            left = corner = 0
            values = []
            for value, up in zip(row[i::unit], previous[i::unit]):
                if kind == 3:
                    left = (value + (left + up) // 2) & 255
                else:
                    a, b = up - corner, left - corner
                    c = abs(a + b)
                    a, b = abs(a), abs(b)
                    left = (value + (left if a <= b and a <= c else up if b <= c else corner)) & 255
                    corner = up
                values.append(left)
            row[i::unit] = bytes(values)
        return bytes(row)

    @classmethod
    def png_planes(cls, kind: int, depth: int, palette: Sequence[RGB],
                   transparency: Optional[bytes]) -> Callable[[bytes, int], Sequence[bytes]]:
        """A function that turns an unfiltered row and its number of pixels
        into the red, the green and the blue values of the row."""
        channels = cls.PNG_CHANNELS[kind]
        key: Tuple[int, ...] = ()
        if kind in (0, 2) and transparency is not None:
            if len(transparency) != channels * 2:
                raise ValueError("invalid PNG image")
            # Only the bits of the depth count.
            key = tuple(value & (1 << depth) - 1 for value in struct.unpack(f">{channels}H", transparency))
        if depth < 8:
            # The samples in each value of a byte.
            shifts = range(8 - depth, -1, -depth)
            unpacked = [bytes(byte >> shift & (1 << depth) - 1 for shift in shifts) for byte in range(256)]

        if kind == 3:
            alphas = [255] * len(palette)
            alphas[:len(transparency or b"")] = transparency or b""
            blended = [[cls.png_blend(value, alpha) for value in color] for color, alpha in zip(palette, alphas)]
            tables = [bytes(color[i] for color in blended).ljust(256, b"\0") for i in range(3)]
        elif channels == 1 and depth <= 8:
            # A transparent sample shows the white behind it.
            grays = bytes(255 if key == (value,) else value * 255 // ((1 << depth) - 1) for value in range(1 << depth))
            tables = [grays.ljust(256, b"\0")] * 3
        else:
            tables = []

        def planes(row: bytes, columns: int) -> Sequence[bytes]:
            if depth < 8:
                row = b"".join([unpacked[byte] for byte in row])[:columns]
            if tables:
                if kind == 3 and max(row) >= len(palette):
                    raise ValueError("invalid PNG image")
                return [row.translate(table) for table in tables]
            clear: Sequence[int] = ()
            if key:
                samples = struct.unpack(f">{len(row) // 2}H", row) if depth == 16 else tuple(row)
                clear = [i for i, pixel in enumerate(zip(*[iter(samples)] * channels)) if pixel == key]
            if depth == 16:
                row = row[::2]
            colors = [row[i::channels] for i in range(channels)]
            if kind in (4, 6):
                alphas = colors.pop()
                if alphas.count(255) != columns:
                    colors = [bytes([(value * alpha + 255 * (255 - alpha) + 127) // 255
                                     for value, alpha in zip(color, alphas)]) for color in colors]
            if clear:
                changed = [bytearray(color) for color in colors]
                for color in changed:
                    for i in clear:
                        color[i] = 255
                colors = [bytes(color) for color in changed]
            return colors * 3 if len(colors) == 1 else colors

        return planes

    @staticmethod
    def png_blend(value: int, alpha: int) -> int:
        """A value on white."""
        return (value * alpha + 255 * (255 - alpha) + 127) // 255
