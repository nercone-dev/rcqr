from __future__ import annotations

from enum import Enum
from functools import lru_cache
from typing import ClassVar, Dict, Iterator, List, Optional, Sequence, Tuple

from .bch import BCH
from .bits import BitWriter
from .qrsegment import QRSegment
from .reedsolomon import ReedSolomon

class QRErrorCorrection(Enum):
    """Error correction levels; the value is the indicator in the format information."""

    L = 0b01
    M = 0b00
    Q = 0b11
    H = 0b10

class QRCode:
    """A QR Code Model 2 symbol, as defined by ISO/IEC 18004.

    modules holds one row of booleans per row of the symbol, True for a dark
    module. "Dark" is the role in the standard: a symbol may be drawn with
    its dark modules lighter than the rest.
    """

    MIN_VERSION: ClassVar[int] = 1
    MAX_VERSION: ClassVar[int] = 40
    # The size of a symbol of the smallest version.
    MIN_SIZE: ClassVar[int] = 21
    MASKS: ClassVar[int] = 8
    FORMAT: ClassVar[BCH] = BCH(0x537, 5, 0x5412)
    VERSION_INFORMATION: ClassVar[BCH] = BCH(0x1F25, 6)
    REED_SOLOMON: ClassVar[ReedSolomon] = ReedSolomon(0x11D, 0)
    MAX_CONFIDENCE: ClassVar[int] = 255
    # Check symbols kept for detection when erasures are used (.docs/design.md).
    ERASURE_RESERVE: ClassVar[int] = 2
    # Error correction codewords per block, by version from 1.
    CHECKS: ClassVar[Dict[QRErrorCorrection, Tuple[int, ...]]] = {
        QRErrorCorrection.L: (7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28,
                              28, 28, 30, 30, 26, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30),
        QRErrorCorrection.M: (10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26,
                              26, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28),
        QRErrorCorrection.Q: (13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30,
                              28, 30, 30, 30, 30, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30),
        QRErrorCorrection.H: (17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28,
                              30, 24, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30),
    }
    # Error correction blocks, by version from 1.
    BLOCKS: ClassVar[Dict[QRErrorCorrection, Tuple[int, ...]]] = {
        QRErrorCorrection.L: (1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8,
                              8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18, 19, 19, 20, 21, 22, 24, 25),
        QRErrorCorrection.M: (1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16,
                              17, 17, 18, 20, 21, 23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49),
        QRErrorCorrection.Q: (1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20,
                              23, 23, 25, 27, 29, 34, 34, 35, 38, 40, 43, 45, 48, 51, 53, 56, 59, 62, 65, 68),
        QRErrorCorrection.H: (1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25,
                              25, 34, 30, 32, 35, 37, 40, 42, 45, 48, 51, 54, 57, 60, 63, 66, 70, 74, 77, 81),
    }
    # Codewords that only protect against misdecoding (p in ISO/IEC 18004).
    MISDECODE_PROTECTION: ClassVar[Dict[Tuple[int, QRErrorCorrection], int]] = {
        (1, QRErrorCorrection.L): 3, (1, QRErrorCorrection.M): 2, (1, QRErrorCorrection.Q): 1,
        (1, QRErrorCorrection.H): 1, (2, QRErrorCorrection.L): 2, (3, QRErrorCorrection.L): 1,
    }

    __slots__ = ("version", "error_correction", "mask", "modules", "segments")

    def __init__(self, version: int, error_correction: QRErrorCorrection, mask: int,
                 modules: Sequence[Sequence[bool]], segments: Sequence[QRSegment]) -> None:
        size = self.size_of(version)
        if not 0 <= mask < self.MASKS:
            raise ValueError("Mask must be 0 to 7")
        if len(modules) != size or any(len(row) != size for row in modules):
            raise ValueError("Invalid symbol size")
        self.version: int = version
        self.error_correction: QRErrorCorrection = error_correction
        self.mask: int = mask
        self.modules: Tuple[Tuple[bool, ...], ...] = tuple(tuple(bool(m) for m in row) for row in modules)
        self.segments: Tuple[QRSegment, ...] = tuple(segments)

    @property
    def size(self) -> int:
        return len(self.modules)

    @property
    def text(self) -> str:
        """The text of the segments; raises ValueError if they hold none (see QRSegment.text_of)."""
        return QRSegment.text_of(list(self.segments))

    @property
    def data(self) -> bytes:
        """The bytes of the segments, one after another."""
        return b"".join(segment.data for segment in self.segments)

    # Structure

    @classmethod
    def size_of(cls, version: int) -> int:
        if not cls.MIN_VERSION <= version <= cls.MAX_VERSION:
            raise ValueError("QR code version must be 1 to 40")
        return version * 4 + 17

    @classmethod
    def version_of(cls, size: int) -> int:
        version = (size - 17) // 4
        if not cls.MIN_VERSION <= version <= cls.MAX_VERSION or cls.size_of(version) != size:
            raise ValueError("Invalid symbol size")
        return version

    @classmethod
    def alignment_centers(cls, version: int) -> List[int]:
        """The rows (and columns) on which alignment patterns are centered."""
        size = cls.size_of(version)
        if version == 1:
            return []
        count = version // 7 + 2
        step = 26 if version == 32 else (version * 4 + count * 2 + 1) // (count * 2 - 2) * 2
        return [6] + [size - 7 - i * step for i in range(count - 2, -1, -1)]

    @classmethod
    def format_positions(cls, version: int) -> Tuple[List[Tuple[int, int]], List[Tuple[int, int]]]:
        """The (row, column) of each bit of both copies of the format
        information, least significant bit first."""
        size = cls.size_of(version)
        first = [(i, 8) for i in range(6)] + [(7, 8), (8, 8), (8, 7)] + [(8, 14 - i) for i in range(9, 15)]
        second = [(8, size - 1 - i) for i in range(8)] + [(size - 15 + i, 8) for i in range(8, 15)]
        return first, second

    @classmethod
    def version_positions(cls, version: int) -> Tuple[List[Tuple[int, int]], List[Tuple[int, int]]]:
        """The (row, column) of each bit of both copies of the version
        information, least significant bit first; empty below version 7."""
        size = cls.size_of(version)
        if version < 7:
            return [], []
        first = [(i // 3, size - 11 + i % 3) for i in range(18)]
        return first, [(column, row) for row, column in first]

    @classmethod
    @lru_cache(maxsize=8)
    def function_modules(cls, version: int) -> Tuple[Tuple[Optional[bool], ...], ...]:
        """The modules that are the same in every symbol of version; None for the others.

        The format information is not among them, as it depends on the symbol.
        """
        size = cls.size_of(version)
        out: List[List[Optional[bool]]] = [[None] * size for _ in range(size)]
        for i in range(size):
            out[6][i] = out[i][6] = i % 2 == 0
        for top, left in ((0, 0), (0, size - 7), (size - 7, 0)):
            for row in range(max(0, top - 1), min(size, top + 8)):
                for column in range(max(0, left - 1), min(size, left + 8)):
                    out[row][column] = max(abs(row - top - 3), abs(column - left - 3)) in (0, 1, 3)
        centers = cls.alignment_centers(version)
        for y in centers:
            for x in centers:
                if (y, x) in ((6, 6), (6, size - 7), (size - 7, 6)):
                    continue
                for row in range(y - 2, y + 3):
                    for column in range(x - 2, x + 3):
                        out[row][column] = max(abs(row - y), abs(column - x)) != 1
        out[size - 8][8] = True
        if version >= 7:
            bits = cls.VERSION_INFORMATION.encode(version)
            for positions in cls.version_positions(version):
                for i, (row, column) in enumerate(positions):
                    out[row][column] = bits >> i & 1 == 1
        return tuple(map(tuple, out))

    @classmethod
    @lru_cache(maxsize=8)
    def data_positions(cls, version: int) -> Tuple[Tuple[int, int], ...]:
        """The (row, column) of every module that holds data, in the order of the bits."""
        size = cls.size_of(version)
        function = cls.function_modules(version)
        reserved = {position for copy in cls.format_positions(version) for position in copy}
        out = []
        upward = True
        for right in list(range(size - 1, 6, -2)) + [5, 3, 1]:
            for row in range(size - 1, -1, -1) if upward else range(size):
                for column in (right, right - 1):
                    if function[row][column] is None and (row, column) not in reserved:
                        out.append((row, column))
            upward = not upward
        return tuple(out)

    @staticmethod
    def mask_bit(mask: int, row: int, column: int) -> bool:
        """Whether mask inverts the module."""
        if mask == 0:
            return (row + column) % 2 == 0
        if mask == 1:
            return row % 2 == 0
        if mask == 2:
            return column % 3 == 0
        if mask == 3:
            return (row + column) % 3 == 0
        if mask == 4:
            return (row // 2 + column // 3) % 2 == 0
        if mask == 5:
            return row * column % 2 + row * column % 3 == 0
        if mask == 6:
            return (row * column % 2 + row * column % 3) % 2 == 0
        if mask == 7:
            return ((row + column) % 2 + row * column % 3) % 2 == 0
        raise ValueError("Mask must be 0 to 7")

    @classmethod
    def total_codewords(cls, version: int) -> int:
        size = cls.size_of(version)
        modules = size * size - 3 * 64 - 31 - 2 * (size - 16)
        if version >= 2:
            count = version // 7 + 2
            modules -= (count * count - 3) * 25 - (count - 2) * 2 * 5
        if version >= 7:
            modules -= 36
        return modules // 8

    @classmethod
    def block_sizes(cls, version: int, error_correction: QRErrorCorrection) -> Tuple[List[int], int]:
        """The number of data codewords of each block, and of check codewords per block."""
        total = cls.total_codewords(version)
        blocks = cls.BLOCKS[error_correction][version - 1]
        checks = cls.CHECKS[error_correction][version - 1]
        short, longer = divmod(total, blocks)
        return [short - checks + (1 if i >= blocks - longer else 0) for i in range(blocks)], checks

    @classmethod
    def data_codewords(cls, version: int, error_correction: QRErrorCorrection) -> int:
        return sum(cls.block_sizes(version, error_correction)[0])

    @classmethod
    def interleaving(cls, version: int, error_correction: QRErrorCorrection) -> List[List[int]]:
        """For each block, the places of its codewords in the symbol's codeword sequence."""
        sizes, checks = cls.block_sizes(version, error_correction)
        out: List[List[int]] = [[] for _ in sizes]
        place = 0
        for i in range(max(sizes)):
            for block, size in enumerate(sizes):
                if i < size:
                    out[block].append(place)
                    place += 1
        for i in range(checks):
            for block in range(len(sizes)):
                out[block].append(place)
                place += 1
        return out

    # Encoding

    @classmethod
    def candidates(cls, segments: Sequence[QRSegment], error_correction: QRErrorCorrection = QRErrorCorrection.M,
                   version: Optional[int] = None, mask: Optional[int] = None) -> Iterator[QRCode]:
        """Yields every symbol that holds segments, the preferred one first.

        Without version, the smallest version that fits comes first, then
        the larger ones; within a version, the masks come in the order of
        their penalty. Raises ValueError if nothing fits.
        """
        if mask is not None and not 0 <= mask < cls.MASKS:
            raise ValueError("Mask must be 0 to 7")
        if version is not None:
            cls.size_of(version)
        fits = False
        for number in range(cls.MIN_VERSION, cls.MAX_VERSION + 1) if version is None else (version,):
            try:
                codewords = cls.encode_codewords(segments, number, error_correction)
            except ValueError:
                continue
            fits = True
            masks = range(cls.MASKS) if mask is None else (mask,)
            symbols = [cls(number, error_correction, m, cls.draw(number, error_correction, m, codewords), segments)
                       for m in masks]
            if len(symbols) > 1:
                symbols.sort(key=lambda symbol: cls.penalty(symbol.modules))
            yield from symbols
        if not fits:
            raise ValueError("Data does not fit in the symbol")

    @classmethod
    def encode(cls, segments: Sequence[QRSegment], error_correction: QRErrorCorrection = QRErrorCorrection.M,
               version: Optional[int] = None, mask: Optional[int] = None) -> QRCode:
        """The symbol that holds segments, in the smallest version and with
        the mask of the lowest penalty unless they are given."""
        return next(cls.candidates(segments, error_correction, version, mask))

    @classmethod
    def encode_codewords(cls, segments: Sequence[QRSegment], version: int, error_correction: QRErrorCorrection) -> bytes:
        """The codewords of the symbol in the order they are placed."""
        capacity = cls.data_codewords(version, error_correction)
        writer = BitWriter()
        for segment in segments:
            # A character takes 10/3 bits at least, so this one is far too long.
            if segment.count > capacity * 3:
                raise ValueError("Data does not fit in the symbol")
            segment.write(writer, version)
            if len(writer) > capacity * 8:
                raise ValueError("Data does not fit in the symbol")
        writer.write(0, min(4, capacity * 8 - len(writer)))
        data = bytearray(writer.to_bytes())
        for i in range(capacity - len(data)):
            data.append(0xEC if i % 2 == 0 else 0x11)
        sizes, checks = cls.block_sizes(version, error_correction)
        out = bytearray(cls.total_codewords(version))
        start = 0
        for size, places in zip(sizes, cls.interleaving(version, error_correction)):
            block = bytes(data[start:start + size])
            start += size
            for place, codeword in zip(places, block + cls.REED_SOLOMON.encode(block, checks)):
                out[place] = codeword
        return bytes(out)

    @classmethod
    def draw(cls, version: int, error_correction: QRErrorCorrection, mask: int, codewords: bytes) -> List[List[bool]]:
        """The modules of a symbol with these codewords."""
        out = [[module is True for module in row] for row in cls.function_modules(version)]
        for i, (row, column) in enumerate(cls.data_positions(version)):
            # The remainder bits after the last codeword are 0.
            bit = i < len(codewords) * 8 and codewords[i // 8] >> (7 - i % 8) & 1 == 1
            out[row][column] = bit != cls.mask_bit(mask, row, column)
        bits = cls.FORMAT.encode(error_correction.value << 3 | mask)
        for positions in cls.format_positions(version):
            for i, (row, column) in enumerate(positions):
                out[row][column] = bits >> i & 1 == 1
        return out

    @staticmethod
    def penalty(modules: Sequence[Sequence[bool]]) -> int:
        """The penalty score of ISO/IEC 18004 by which masks are compared."""
        size = len(modules)
        rows = ["".join("1" if m else "0" for m in row) for row in modules]
        columns = ["".join(column) for column in zip(*rows)]
        score = 0
        for line in rows + columns:
            run = 1
            for i in range(1, size + 1):
                if i < size and line[i] == line[i - 1]:
                    run += 1
                    continue
                if run >= 5:
                    score += run - 2
                run = 1
            # The light modules beside the pattern may lie in the quiet zone.
            wide = "0000" + line + "0000"
            for i in range(len(wide) - 10):
                if wide.startswith("10111010000", i) or wide.startswith("00001011101", i):
                    score += 40
        for upper, lower in zip(rows, rows[1:]):
            for i in range(size - 1):
                if upper[i] == upper[i + 1] == lower[i] == lower[i + 1]:
                    score += 3
        dark = sum(row.count("1") for row in rows)
        return score + abs(dark * 20 - size * size * 10) // (size * size) * 10

    # Decoding

    @classmethod
    def decode(cls, modules: Sequence[Sequence[bool]], confidence: Optional[Sequence[Sequence[int]]] = None) -> QRCode:
        """Reads a symbol from its modules, correcting errors.

        confidence tells how certain each module is, from 0 (unknown) to
        MAX_CONFIDENCE (the default). Codewords with uncertain modules are
        tried as erasures, the least certain first, which corrects up to
        twice as many of them. The result has the corrected modules. Raises
        ValueError if the symbol cannot be read.
        """
        size = len(modules)
        cls.version_of(size)
        if any(len(row) != size for row in modules):
            raise ValueError("Invalid symbol size")
        if confidence is None:
            confidence = [[cls.MAX_CONFIDENCE] * size for _ in range(size)]
        elif len(confidence) != size or any(len(row) != size for row in confidence):
            raise ValueError("Invalid symbol size")
        problem: Optional[ValueError] = None
        for error_correction, mask in cls.decode_formats(modules, confidence):
            try:
                return cls.decode_as(modules, confidence, error_correction, mask)
            except ValueError as e:
                # The first one is the likeliest.
                problem = problem or e
        raise problem or ValueError("Format information cannot be read")

    @classmethod
    def decode_as(cls, modules: Sequence[Sequence[bool]], confidence: Sequence[Sequence[int]],
                  error_correction: QRErrorCorrection, mask: int) -> QRCode:
        """Reads a symbol as decode does, but with a known format."""
        version = cls.version_of(len(modules))
        total = cls.total_codewords(version)
        codewords = bytearray(total)
        certainty = [cls.MAX_CONFIDENCE] * total
        for i, (row, column) in enumerate(cls.data_positions(version)[:total * 8]):
            if bool(modules[row][column]) != cls.mask_bit(mask, row, column):
                codewords[i // 8] |= 0x80 >> i % 8
            certainty[i // 8] = min(certainty[i // 8], confidence[row][column])

        sizes, checks = cls.block_sizes(version, error_correction)
        protection = cls.MISDECODE_PROTECTION.get((version, error_correction), 0)
        data = bytearray()
        doubtful = False
        for count, places in zip(sizes, cls.interleaving(version, error_correction)):
            block = cls.correct([codewords[p] for p in places], [certainty[p] for p in places], checks, protection)
            changes = 0
            for place, codeword in zip(places, block):
                changes += codewords[place] != codeword
                codewords[place] = codeword
            doubtful = doubtful or changes > (checks - protection) // 2
            data += block[:count]
        segments = QRSegment.read_all(bytes(data), version)
        # Blocks of zeros are valid, so an area in one pattern can look like a symbol without
        # segments, and with erasures, few check symbols are left to tell that a block is wrong.
        # A real symbol is filled up with padding.
        if (not segments or doubtful) and not cls.is_filled(bytes(data), segments, version):
            raise ValueError("Too many errors to correct")
        return cls(version, error_correction, mask, cls.draw(version, error_correction, mask, bytes(codewords)), segments)

    @staticmethod
    def is_filled(data: bytes, segments: Sequence[QRSegment], version: int) -> bool:
        """Whether the data codewords are these segments, and the rest is filled as the standard
        says: with a terminator, zeros up to the next codeword, and then EC and 11 in turn. Some
        encoders put a codeword of zeros before these."""
        writer = BitWriter()
        for segment in segments:
            segment.write(writer, version)
        writer.write(0, max(0, min(4, len(data) * 8 - len(writer))))
        start = writer.to_bytes()
        rest = data[len(start):]
        padding = b"\xec\x11" * len(data)
        return data.startswith(start) and (rest == padding[:len(rest)] or rest == (b"\0" + padding)[:len(rest)])

    @classmethod
    def decode_format(cls, modules: Sequence[Sequence[bool]], confidence: Sequence[Sequence[int]]) -> Tuple[QRErrorCorrection, int]:
        """The likeliest error correction level and mask by the format information."""
        for found in cls.decode_formats(modules, confidence):
            return found
        raise ValueError("Format information cannot be read")

    @classmethod
    def decode_formats(cls, modules: Sequence[Sequence[bool]],
                       confidence: Sequence[Sequence[int]]) -> List[Tuple[QRErrorCorrection, int]]:
        """The error correction levels and masks that the format information can mean, the likeliest first.

        Damage can turn one copy into that of another format, so only the
        rest of the symbol tells which of them is right.
        """
        size = len(modules)
        if len(confidence) != size or any(len(row) != size for grid in (modules, confidence) for row in grid):
            raise ValueError("Invalid symbol size")
        copies = []
        for positions in cls.format_positions(cls.version_of(size)):
            word = erased = 0
            for i, (row, column) in enumerate(positions):
                word |= int(bool(modules[row][column])) << i
                erased |= int(confidence[row][column] == 0) << i
            copies.append((word, erased))
        found = [cls.FORMAT.decode(attempt) for attempt in (copies, copies[:1], copies[1:])]

        def damage(data: int) -> int:
            expected = cls.FORMAT.encode(data)
            return min(2 * bin((word ^ expected) & ~erased).count("1") + bin(erased).count("1") for word, erased in copies)

        # Those that one of the copies shows with the least damage first. Of
        # equal ones, both copies together are more certain than either alone.
        likely = sorted((data for data in dict.fromkeys(found) if data is not None), key=damage)
        return [(QRErrorCorrection(data >> 3), data & 7) for data in likely]

    @classmethod
    def correct(cls, block: Sequence[int], certainty: Sequence[int], checks: int, protection: int) -> bytes:
        """Corrects one block by generalized minimum distance decoding.

        The least certain codewords are erased, two more on each attempt.
        Among the results, the one that contradicts the least certainty wins.
        """
        uncertain = sorted((i for i in range(len(block)) if certainty[i] < cls.MAX_CONFIDENCE), key=lambda i: certainty[i])
        best: Optional[bytes] = None
        best_cost = 0
        limit = max(0, min(len(uncertain), checks - max(protection, cls.ERASURE_RESERVE)))
        for erased in range(0, limit + 1, 2):
            reserve = max(protection, cls.ERASURE_RESERVE) if erased else protection
            try:
                corrected, changed = cls.REED_SOLOMON.decode(block, checks, uncertain[:erased], reserve)
            except ValueError:
                continue
            if not changed:
                return corrected
            cost = sum(certainty[i] for i in changed)
            if best is None or cost < best_cost:
                best, best_cost = corrected, cost
        if best is None:
            raise ValueError("Too many errors to correct")
        return best

    def __eq__(self, other: object) -> bool:
        if not isinstance(other, QRCode):
            return NotImplemented
        return self.modules == other.modules

    def __hash__(self) -> int:
        return hash(self.modules)

    def __repr__(self) -> str:
        return f"QRCode(version={self.version}, error_correction={self.error_correction.name}, mask={self.mask})"
