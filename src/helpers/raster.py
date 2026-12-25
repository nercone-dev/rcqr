import struct
import zlib
from typing import ClassVar, Dict, List, Optional, Tuple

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

    @staticmethod
    def luma(color: RGB) -> int:
        """Rec. 601 luma of a color, 0 to 255."""
        return (299 * color[0] + 587 * color[1] + 114 * color[2] + 500) // 1000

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
        if not chunks or chunks[0][0] != b"IHDR" or len(chunks[0][1]) != 13:
            raise ValueError("invalid PNG image")
        width, height, depth, kind, compression, filtering, interlace = struct.unpack(">IIBBBBB", chunks[0][1])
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
        for name, data in chunks[1:]:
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
            elif name[0:1].isupper() and name not in (b"IHDR", b"IEND"):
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

        out = bytearray(width * height * 3)
        unit = max(1, channels * depth // 8)
        position = 0
        for x0, y0, dx, dy, columns, lines, stride in layout:
            previous = bytes(stride)
            for line in range(lines):
                row = cls.png_unfilter(raw[position], bytearray(raw[position + 1:position + 1 + stride]), previous, unit)
                position += stride + 1
                previous = row
                start = (y0 + line * dy) * width
                if kind == 2 and depth == 8 and dx == 1 and transparency is None:
                    out[start * 3:(start + width) * 3] = row
                    continue
                samples = cls.png_samples(row, columns * channels, depth)
                for column in range(columns):
                    pixel = samples[column * channels:(column + 1) * channels]
                    i = (start + x0 + column * dx) * 3
                    out[i:i + 3] = bytes(cls.png_color(pixel, kind, depth, palette, transparency))
        return cls(width, height, bytes(out))

    @classmethod
    def png_chunks(cls, png: bytes) -> List[Tuple[bytes, bytes]]:
        chunks = []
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
            chunks.append((name, data))
            position = end
            if name == b"IEND":
                return chunks

    @staticmethod
    def png_unfilter(kind: int, row: bytearray, previous: bytes, unit: int) -> bytes:
        if kind == 0:
            pass
        elif kind == 1:
            for i in range(unit, len(row)):
                row[i] = (row[i] + row[i - unit]) & 255
        elif kind == 2:
            for i in range(len(row)):
                row[i] = (row[i] + previous[i]) & 255
        elif kind == 3:
            for i in range(len(row)):
                left = row[i - unit] if i >= unit else 0
                row[i] = (row[i] + (left + previous[i]) // 2) & 255
        elif kind == 4:
            for i in range(len(row)):
                left, corner = (row[i - unit], previous[i - unit]) if i >= unit else (0, 0)
                up = previous[i]
                estimate = left + up - corner
                a, b, c = abs(estimate - left), abs(estimate - up), abs(estimate - corner)
                row[i] = (row[i] + (left if a <= b and a <= c else up if b <= c else corner)) & 255
        else:
            raise ValueError("invalid PNG image")
        return bytes(row)

    @staticmethod
    def png_samples(row: bytes, count: int, depth: int) -> List[int]:
        if depth == 8:
            return list(row)
        if depth == 16:
            return [row[i * 2] << 8 | row[i * 2 + 1] for i in range(count)]
        mask = (1 << depth) - 1
        return [row[i * depth // 8] >> (8 - depth - i * depth % 8) & mask for i in range(count)]

    @staticmethod
    def png_color(pixel: List[int], kind: int, depth: int, palette: List[RGB], transparency: Optional[bytes]) -> RGB:
        alpha = 255
        if kind == 3:
            if pixel[0] >= len(palette):
                raise ValueError("invalid PNG image")
            color = palette[pixel[0]]
            if transparency is not None and pixel[0] < len(transparency):
                alpha = transparency[pixel[0]]
        else:
            if kind in (0, 2) and transparency is not None:
                if len(transparency) != len(pixel) * 2:
                    raise ValueError("invalid PNG image")
                mask = (1 << depth) - 1
                if [value & mask for value in struct.unpack(f">{len(pixel)}H", transparency)] == pixel:
                    alpha = 0
            scaled = [s >> 8 if depth == 16 else s * 255 // ((1 << depth) - 1) for s in pixel]
            if kind in (4, 6):
                alpha = scaled.pop()
            color = (scaled[0], scaled[0], scaled[0]) if len(scaled) == 1 else (scaled[0], scaled[1], scaled[2])
        if alpha == 255:
            return color
        r, g, b = ((c * alpha + 255 * (255 - alpha) + 127) // 255 for c in color)
        return r, g, b
