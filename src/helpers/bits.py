from typing import List, Sequence

class BitWriter:
    """Collects unsigned integers of any width, most significant bit first."""

    def __init__(self) -> None:
        self.bits: List[int] = []

    def __len__(self) -> int:
        return len(self.bits)

    def write(self, value: int, width: int) -> None:
        if width < 0 or not 0 <= value < 1 << width:
            raise ValueError("value does not fit in the bit width")
        self.bits.extend(value >> i & 1 for i in range(width - 1, -1, -1))

    def to_bytes(self) -> bytes:
        """The bits as bytes; the last byte is filled with zeros."""
        out = bytearray((len(self.bits) + 7) // 8)
        for i, bit in enumerate(self.bits):
            out[i // 8] |= bit << (7 - i % 8)
        return bytes(out)

class BitReader:
    """Reads unsigned integers of any width, most significant bit first."""

    def __init__(self, data: Sequence[int]) -> None:
        self.data: bytes = bytes(data)
        self.position: int = 0

    @property
    def remaining(self) -> int:
        return len(self.data) * 8 - self.position

    def read(self, width: int) -> int:
        if width < 0 or width > self.remaining:
            raise ValueError("unexpected end of data")
        value = 0
        for i in range(self.position, self.position + width):
            value = value << 1 | (self.data[i // 8] >> (7 - i % 8) & 1)
        self.position += width
        return value
