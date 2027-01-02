from __future__ import annotations

from enum import Enum
from typing import ClassVar, Dict, List, Tuple

from .bits import BitReader, BitWriter

class QRMode(Enum):
    """The kind of a segment; the value is its mode indicator."""

    NUMERIC = 0b0001
    ALPHANUMERIC = 0b0010
    STRUCTURED_APPEND = 0b0011
    BYTE = 0b0100
    FNC1_FIRST = 0b0101
    ECI = 0b0111
    KANJI = 0b1000
    FNC1_SECOND = 0b1001

class QRSegment:
    """One segment of the data in a QR code.

    data is what the segment carries: ASCII digits (NUMERIC), ASCII
    characters (ALPHANUMERIC), any bytes (BYTE) or Shift JIS pairs (KANJI).
    number is the value of a segment that carries no data: the ECI
    designator (ECI), the application indicator (FNC1_SECOND), or the
    position, count and parity as one 16-bit number (STRUCTURED_APPEND).
    """

    ALPHANUMERIC: ClassVar[str] = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:"
    # Bits of the character count in versions 1-9, 10-26 and 27-40.
    COUNT_BITS: ClassVar[Dict[QRMode, Tuple[int, int, int]]] = {
        QRMode.NUMERIC: (10, 12, 14),
        QRMode.ALPHANUMERIC: (9, 11, 13),
        QRMode.BYTE: (8, 16, 16),
        QRMode.KANJI: (8, 10, 12),
    }
    ECI_LATIN1: ClassVar[Tuple[int, ...]] = (1, 3)
    ECI_SHIFT_JIS: ClassVar[int] = 20
    ECI_UTF8: ClassVar[int] = 26
    ECI_ASCII: ClassVar[int] = 27

    __slots__ = ("mode", "data", "number")

    def __init__(self, mode: QRMode, data: bytes = b"", number: int = 0) -> None:
        self.mode: QRMode = mode
        self.data: bytes = bytes(data)
        self.number: int = number
        self.check()

    def check(self) -> None:
        """Raises ValueError unless the segment can be written."""
        limits = {QRMode.ECI: 1000000, QRMode.FNC1_SECOND: 256, QRMode.STRUCTURED_APPEND: 65536}
        if not 0 <= self.number < limits.get(self.mode, 1) or (self.data and self.mode not in self.COUNT_BITS):
            raise ValueError("Invalid segment")
        if self.mode == QRMode.NUMERIC and not all(0x30 <= b <= 0x39 for b in self.data):
            raise ValueError("Invalid numeric character")
        if self.mode == QRMode.ALPHANUMERIC and not all(chr(b) in self.ALPHANUMERIC for b in self.data):
            raise ValueError("Invalid alphanumeric character")
        if self.mode == QRMode.KANJI:
            if len(self.data) % 2 != 0:
                raise ValueError("Invalid Kanji character")
            for i in range(0, len(self.data), 2):
                self.kanji_value(self.data[i], self.data[i + 1])

    @staticmethod
    def kanji_value(high: int, low: int) -> int:
        """The 13-bit value of a Shift JIS pair."""
        pair = high << 8 | low
        if not (0x40 <= low <= 0xFC and low != 0x7F and (0x8140 <= pair <= 0x9FFC or 0xE040 <= pair <= 0xEBBF)):
            raise ValueError("Invalid Kanji character")
        pair -= 0x8140 if pair <= 0x9FFC else 0xC140
        return (pair >> 8) * 0xC0 + (pair & 0xFF)

    @classmethod
    def numeric(cls, text: str) -> QRSegment:
        return cls(QRMode.NUMERIC, text.encode("ascii", "replace"))

    @classmethod
    def alphanumeric(cls, text: str) -> QRSegment:
        return cls(QRMode.ALPHANUMERIC, text.encode("ascii", "backslashreplace"))

    @classmethod
    def byte(cls, data: bytes) -> QRSegment:
        return cls(QRMode.BYTE, data)

    @classmethod
    def kanji(cls, text: str) -> QRSegment:
        # As in the WHATWG Encoding Standard, the minus sign is written as the
        # full-width one, and no other character as one that only resembles it.
        text = text.replace("\u2212", "\uff0d")
        try:
            data = text.encode("cp932")
        except UnicodeEncodeError:
            raise ValueError("Invalid Kanji character") from None
        if data.decode("cp932") != text:
            raise ValueError("Invalid Kanji character")
        return cls(QRMode.KANJI, data)

    @classmethod
    def eci(cls, designator: int) -> QRSegment:
        return cls(QRMode.ECI, number=designator)

    @classmethod
    def for_text(cls, text: str) -> List[QRSegment]:
        """The segments for text: one in the most compact of the numeric,
        alphanumeric and byte modes. Text beyond ASCII is UTF-8, announced
        by an ECI segment."""
        if text and all(c in "0123456789" for c in text):
            return [cls.numeric(text)]
        if text and all(c in cls.ALPHANUMERIC for c in text):
            return [cls.alphanumeric(text)]
        try:
            data = text.encode("utf-8")
        except UnicodeEncodeError:
            raise ValueError("Invalid text") from None
        return [cls.byte(data)] if text.isascii() else [cls.eci(cls.ECI_UTF8), cls.byte(data)]

    @staticmethod
    def count_bits(mode: QRMode, version: int) -> int:
        QRSegment.check_version(version)
        return QRSegment.COUNT_BITS[mode][0 if version <= 9 else 1 if version <= 26 else 2]

    @staticmethod
    def check_version(version: int) -> None:
        if not 1 <= version <= 40:
            raise ValueError("QR code version must be 1 to 40")

    @property
    def count(self) -> int:
        """The number of characters."""
        return len(self.data) // 2 if self.mode == QRMode.KANJI else len(self.data)

    def write(self, out: BitWriter, version: int) -> None:
        """Appends the segment in the form it has in a symbol of version."""
        self.check_version(version)
        out.write(self.mode.value, 4)
        if self.mode in self.COUNT_BITS:
            width = self.count_bits(self.mode, version)
            if self.count >> width:
                raise ValueError("Data does not fit in the symbol")
            out.write(self.count, width)
        if self.mode == QRMode.NUMERIC:
            for i in range(0, len(self.data), 3):
                group = self.data[i:i + 3]
                out.write(int(group), len(group) * 3 + 1)
        elif self.mode == QRMode.ALPHANUMERIC:
            values = [self.ALPHANUMERIC.index(chr(b)) for b in self.data]
            for i in range(0, len(values) - 1, 2):
                out.write(values[i] * 45 + values[i + 1], 11)
            if len(values) % 2:
                out.write(values[-1], 6)
        elif self.mode == QRMode.BYTE:
            for b in self.data:
                out.write(b, 8)
        elif self.mode == QRMode.KANJI:
            for i in range(0, len(self.data), 2):
                out.write(self.kanji_value(self.data[i], self.data[i + 1]), 13)
        elif self.mode == QRMode.ECI:
            if self.number < 1 << 7:
                out.write(self.number, 8)
            elif self.number < 1 << 14:
                out.write(0b10 << 14 | self.number, 16)
            else:
                out.write(0b110 << 21 | self.number, 24)
        elif self.mode == QRMode.STRUCTURED_APPEND:
            out.write(self.number, 16)
        elif self.mode == QRMode.FNC1_SECOND:
            out.write(self.number, 8)

    @classmethod
    def read_all(cls, data: bytes, version: int) -> List[QRSegment]:
        """Reads the segments in the data codewords of a symbol of version."""
        cls.check_version(version)
        reader = BitReader(data)
        segments = []
        while reader.remaining >= 4:
            indicator = reader.read(4)
            if indicator == 0:
                break
            try:
                mode = QRMode(indicator)
            except ValueError:
                raise ValueError("Unknown mode indicator") from None
            segments.append(cls.read(reader, mode, version))
        return segments

    @classmethod
    def read(cls, reader: BitReader, mode: QRMode, version: int) -> QRSegment:
        """Reads one segment whose mode indicator has been read."""
        cls.check_version(version)
        count = reader.read(cls.count_bits(mode, version)) if mode in cls.COUNT_BITS else 0
        out = bytearray()
        number = 0
        if mode == QRMode.NUMERIC:
            while count > 0:
                digits = min(count, 3)
                value = reader.read(digits * 3 + 1)
                if value >= 10 ** digits:
                    raise ValueError("Invalid numeric character")
                out += b"%0*d" % (digits, value)
                count -= digits
        elif mode == QRMode.ALPHANUMERIC:
            while count > 0:
                characters = min(count, 2)
                value = reader.read(11 if characters == 2 else 6)
                if value >= 45 ** characters:
                    raise ValueError("Invalid alphanumeric character")
                if characters == 2:
                    out.append(ord(cls.ALPHANUMERIC[value // 45]))
                out.append(ord(cls.ALPHANUMERIC[value % 45]))
                count -= characters
        elif mode == QRMode.BYTE:
            for _ in range(count):
                out.append(reader.read(8))
        elif mode == QRMode.KANJI:
            for _ in range(count):
                value = reader.read(13)
                pair = value // 0xC0 << 8 | value % 0xC0
                pair += 0x8140 if pair < 0x1F00 else 0xC140
                out += bytes((pair >> 8, pair & 0xFF))
        elif mode == QRMode.ECI:
            number = reader.read(8)
            if number & 0x80 == 0:
                pass
            elif number & 0x40 == 0:
                number = (number & 0x3F) << 8 | reader.read(8)
            elif number & 0x20 == 0:
                number = (number & 0x1F) << 16 | reader.read(16)
            else:
                raise ValueError("Invalid segment")
        elif mode == QRMode.STRUCTURED_APPEND:
            number = reader.read(16)
        elif mode == QRMode.FNC1_SECOND:
            number = reader.read(8)
        return cls(mode, bytes(out), number)

    @classmethod
    def text_of(cls, segments: List[QRSegment]) -> str:
        """The text of segments.

        Bytes are read in the character set of the last ECI segment before
        them. Without one they are UTF-8 if valid as such and ISO 8859-1
        otherwise. Raises ValueError for bytes that are invalid in the
        announced character set, or if that set is not supported.
        """
        # Bytes of consecutive segments are joined, as a character may span them.
        runs: List[Tuple[int, bytearray]] = []
        charset = -1
        fnc1 = False
        for segment in segments:
            if segment.mode == QRMode.ECI:
                charset = segment.number
            elif segment.mode in (QRMode.FNC1_FIRST, QRMode.FNC1_SECOND):
                fnc1 = True
            elif segment.mode in cls.COUNT_BITS:
                kanji = segment.mode == QRMode.KANJI
                data = segment.data
                if fnc1 and segment.mode == QRMode.ALPHANUMERIC:
                    data = data.replace(b"%%", b"\0").replace(b"%", b"\x1d").replace(b"\0", b"%")
                key = cls.ECI_SHIFT_JIS if kanji else charset
                if not runs or runs[-1][0] != key:
                    runs.append((key, bytearray()))
                runs[-1][1].extend(data)
        return "".join(cls.decode_bytes(bytes(data), key) for key, data in runs)

    @classmethod
    def decode_bytes(cls, data: bytes, charset: int) -> str:
        """The text of data in the character set of an ECI designator (-1: none given)."""
        try:
            if charset == -1:
                try:
                    return data.decode("utf-8")
                except UnicodeDecodeError:
                    return data.decode("latin-1")
            if charset in cls.ECI_LATIN1:
                return data.decode("latin-1")
            if charset == cls.ECI_SHIFT_JIS:
                text = data.decode("cp932")
                # cp932 gives the bytes A0 and FD to FF, which Shift JIS does not use, private characters.
                if any("\uf8f0" <= c <= "\uf8f3" for c in text):
                    raise ValueError("Invalid text")
                return text
            if charset == cls.ECI_UTF8:
                return data.decode("utf-8")
            if charset == cls.ECI_ASCII:
                return data.decode("ascii")
        except UnicodeDecodeError:
            raise ValueError("Invalid text") from None
        raise ValueError(f"Unsupported character set: ECI {charset}")

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, QRSegment):
            return NotImplemented
        return (self.mode, self.data, self.number) == (other.mode, other.data, other.number)

    def __hash__(self) -> int:
        return hash((self.mode, self.data, self.number))

    def __repr__(self) -> str:
        return f"QRSegment({self.mode}, {self.data!r}, {self.number})"
