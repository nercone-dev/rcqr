"""The QR code implementation and the codecs under it, against ISO/IEC 18004."""

import random
from typing import List

import pytest

from rcqr import QRCode, QRErrorCorrection, QRSegment, Raster
from rcqr.helpers import BCH, BitReader, BitWriter, Homography, Luma, QRMode, ReedSolomon

def bits(*fields: str) -> bytes:
    text = "".join(fields).replace(" ", "")
    text += "0" * (-len(text) % 8)
    return bytes(int(text[i:i + 8], 2) for i in range(0, len(text), 8))

def written(segment: QRSegment, version: int = 1) -> bytes:
    writer = BitWriter()
    segment.write(writer, version)
    return writer.to_bytes()

# The examples of ISO/IEC 18004 for the numeric and alphanumeric modes.
def test_segment_bit_streams() -> None:
    assert written(QRSegment.numeric("01234567")) == bits("0001", "0000001000", "0000001100", "0101011001", "1000011")
    assert written(QRSegment.alphanumeric("AC-42")) == bits("0010", "000000101", "00111001110", "11100111001", "000010")
    # Two characters from the two ranges of Shift JIS: 935F and E4AA.
    assert written(QRSegment(QRMode.KANJI, b"\x93\x5f\xe4\xaa")) == bits("1000", "00000010", "0110110011111", "1101010101010")
    assert written(QRSegment.eci(9)) == bits("0111", "00001001")
    assert written(QRSegment.eci(999)) == bits("0111", "10 00001111100111")
    assert written(QRSegment.eci(999999)) == bits("0111", "110 011110100001000111111")

@pytest.mark.parametrize("version", [1, 9, 10, 26, 27, 40])
def test_segments_round_trip(version: int) -> None:
    segments = [QRSegment.eci(26), QRSegment.numeric("0012345"), QRSegment.alphanumeric("A+B:"), QRSegment.byte(b"\x00\xff"),
                QRSegment.kanji("点茗"), QRSegment(QRMode.FNC1_SECOND, number=99), QRSegment(QRMode.STRUCTURED_APPEND, number=0x1234)]
    writer = BitWriter()
    for segment in segments:
        segment.write(writer, version)
    assert QRSegment.read_all(writer.to_bytes() + b"\0", version) == segments

def test_invalid_segments_are_rejected() -> None:
    for make in (lambda: QRSegment.numeric("12a"), lambda: QRSegment.alphanumeric("abc"), lambda: QRSegment.kanji("abc"),
                 lambda: QRSegment.kanji("é"), lambda: QRSegment.kanji("¢"), lambda: QRSegment.eci(1000000), lambda: QRSegment(QRMode.ECI, b"x")):
        with pytest.raises(ValueError):
            make()
    for data in (bits("0001", "0000000011", "1111111111"), bits("0010", "000000010", "11111111111"), bits("0110"),
                 bits("0100", "00000011", "00000000"), bits("0111", "111 00000")):
        with pytest.raises(ValueError):
            QRSegment.read_all(data, 1)

def test_text_uses_the_announced_character_set() -> None:
    assert QRSegment.text_of(QRSegment.for_text("日本語 é")) == "日本語 é"
    assert [s.mode for s in QRSegment.for_text("日本")] == [QRMode.ECI, QRMode.BYTE]
    assert [s.mode for s in QRSegment.for_text("0123")] == [QRMode.NUMERIC]
    assert [s.mode for s in QRSegment.for_text("AB 1")] == [QRMode.ALPHANUMERIC]
    assert [s.mode for s in QRSegment.for_text("")] == [QRMode.BYTE]
    assert QRSegment.text_of([QRSegment.byte("é".encode("utf-8"))]) == "é"
    assert QRSegment.text_of([QRSegment.byte(b"\xe9")]) == "é"
    assert QRSegment.text_of([QRSegment.eci(3), QRSegment.byte("é".encode("utf-8"))]) == "Ã©"
    assert QRSegment.text_of([QRSegment.eci(20), QRSegment.byte("漢字".encode("shift_jis"))]) == "漢字"
    # A character may span two segments.
    assert QRSegment.text_of([QRSegment.eci(26), QRSegment.byte(b"\xe6\x97"), QRSegment.byte(b"\xa5")]) == "日"
    fnc1 = [QRSegment(QRMode.FNC1_FIRST), QRSegment.alphanumeric("10A%21B%%C")]
    assert QRSegment.text_of(fnc1) == "10A\x1d21B%C"
    for segments in ([QRSegment.eci(26), QRSegment.byte(b"\xff")], [QRSegment.eci(899), QRSegment.byte(b"a")],
                     [QRSegment.eci(20), QRSegment.byte(b"\xfd")]):
        with pytest.raises(ValueError):
            QRSegment.text_of(segments)

# The worked example of ISO/IEC 18004: "01234567" in a version 1-M symbol.
def test_reed_solomon_example() -> None:
    data = bytes([0x10, 0x20, 0x0C, 0x56, 0x61, 0x80] + [0xEC, 0x11] * 5)
    checks = bytes([0xA5, 0x24, 0xD4, 0xC1, 0xED, 0x36, 0xC7, 0x87, 0x2C, 0x55])
    assert ReedSolomon().encode(data, 10) == checks
    assert QRCode.encode_codewords([QRSegment.numeric("01234567")], 1, QRErrorCorrection.M) == data + checks

@pytest.mark.parametrize("first_root", [0, 1, 112])
def test_reed_solomon_corrects_up_to_its_capacity(first_root: int) -> None:
    code = ReedSolomon(0x11D, first_root)
    rnd = random.Random(first_root)
    for _ in range(150):
        checks = rnd.randrange(1, 31)
        data = bytes(rnd.randrange(256) for _ in range(rnd.randrange(1, 60)))
        block = data + code.encode(data, checks)
        erased = rnd.randrange(checks + 1)
        errors = (checks - erased) // 2
        places = rnd.sample(range(len(block)), min(len(block), erased + errors))
        damaged = bytearray(block)
        for place in places:
            damaged[place] ^= rnd.randrange(1, 256)
        corrected, changed = code.decode(damaged, checks, places[:erased])
        assert corrected == block and sorted(changed) == sorted(places)

def test_reed_solomon_keeps_the_reserve() -> None:
    code = ReedSolomon()
    block = bytearray(b"abcdef" + code.encode(b"abcdef", 6))
    for i in range(3):
        block[i] ^= 1
    assert code.decode(block, 6)[0][:6] == b"abcdef"
    for arguments in ((block, 6, (), 1), (block, 6, (0, 1, 2, 3, 4), 2)):
        with pytest.raises(ValueError):
            code.decode(*arguments)

def test_format_and_version_information() -> None:
    # Values from the tables of ISO/IEC 18004.
    assert QRCode.FORMAT.encode(0b00101) == 0b100000011001110
    assert QRCode.FORMAT.encode(0b01000) == 0b111011111000100
    assert QRCode.VERSION_INFORMATION.encode(7) == 0x07C94
    assert QRCode.VERSION_INFORMATION.encode(40) == 0x28C69
    code = BCH(0x537, 5, 0x5412)
    word = code.encode(19)
    assert code.decode([(word ^ 0b111, 0)]) == 19
    assert code.decode([(word ^ 0b111111, 0b111111)]) == 19
    assert code.decode([(0, 0x7FFF)]) is None

def test_bits_refuse_what_does_not_fit() -> None:
    writer = BitWriter()
    for value, width in ((2, 1), (-1, 4)):
        with pytest.raises(ValueError):
            writer.write(value, width)
    with pytest.raises(ValueError):
        BitReader(b"\0").read(9)

def test_structure_of_every_version() -> None:
    # Data capacities from the tables of ISO/IEC 18004.
    capacities = {(1, "L"): 19, (1, "H"): 9, (5, "Q"): 62, (7, "M"): 124, (14, "L"): 461, (21, "Q"): 512, (32, "H"): 845,
                  (40, "L"): 2956, (40, "M"): 2334, (40, "Q"): 1666, (40, "H"): 1276}
    for (version, level), capacity in capacities.items():
        assert QRCode.data_codewords(version, QRErrorCorrection[level]) == capacity
    assert QRCode.alignment_centers(1) == []
    assert QRCode.alignment_centers(7) == [6, 22, 38]
    assert QRCode.alignment_centers(32) == [6, 34, 60, 86, 112, 138]
    assert QRCode.alignment_centers(40) == [6, 30, 58, 86, 114, 142, 170]
    remainders = {1: 0, 2: 7, 7: 0, 14: 3, 21: 4, 28: 3, 35: 0, 40: 0}
    for version, remainder in remainders.items():
        assert len(QRCode.data_positions(version)) == QRCode.total_codewords(version) * 8 + remainder
    for version in (0, 41):
        with pytest.raises(ValueError):
            QRCode.size_of(version)
    for size in (0, 17, 22, 181):
        with pytest.raises(ValueError):
            QRCode.version_of(size)

@pytest.mark.parametrize("level", list(QRErrorCorrection))
def test_decode_corrects_damage(level: QRErrorCorrection) -> None:
    text = "https://example.com/"
    code = QRCode.encode([QRSegment.byte(text.encode())], level, 4)
    modules = [list(row) for row in code.modules]
    # One wrong codeword per two check codewords of a block is always correctable.
    checks = QRCode.block_sizes(4, level)[1]
    for i in range(checks // 2):
        row, column = QRCode.data_positions(4)[i * 8]
        modules[row][column] = not modules[row][column]
    decoded = QRCode.decode(modules)
    assert (decoded.text, decoded.error_correction, decoded.mask, decoded.modules) == (text, level, code.mask, code.modules)

def test_capacity_is_exact() -> None:
    full = [QRSegment.byte(b"a" * 14)]
    assert QRCode.encode(full, QRErrorCorrection.M).version == 1
    assert QRCode.encode([QRSegment.byte(b"a" * 15)], QRErrorCorrection.M).version == 2
    assert QRCode.encode([QRSegment.byte(b"a" * 2953)], QRErrorCorrection.L, mask=0).version == 40
    for segments, version in (([QRSegment.byte(b"a" * 2954)], None), ([QRSegment.byte(b"a" * 18)], 1)):
        with pytest.raises(ValueError):
            QRCode.encode(segments, QRErrorCorrection.L, version)

def test_homography_maps_its_points() -> None:
    source = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
    target = [(10.0, 10.0), (30.0, 12.0), (8.0, 40.0), (50.0, 60.0)]
    transform = Homography.from_points(source, target)
    for point, expected in zip(source, target):
        assert transform.apply(*point) == pytest.approx(expected)
    with pytest.raises(ValueError):
        Homography.from_points([(0.0, 0.0), (1.0, 1.0), (2.0, 2.0), (3.0, 3.0)], target)

def test_png_round_trip_and_damage() -> None:
    raster = Raster(3, 2, bytes(range(18)))
    png = raster.to_png()
    again = Raster.from_png(png)
    assert (again.width, again.height, again.data) == (3, 2, raster.data)
    broken: List[bytes] = [b"", png[:20], png[:-1], png[:40] + bytes([png[40] ^ 1]) + png[41:], b"GIF89a"]
    for data in broken:
        with pytest.raises(ValueError):
            Raster.from_png(data)
    with pytest.raises(ValueError):
        Raster.from_png(png, max_pixels=5)

# ISO/IEC 18004: the format information is there twice, so that one copy may be lost.
def test_one_copy_of_the_format_information_may_be_lost() -> None:
    rnd = random.Random(11)
    code = QRCode.encode([QRSegment.byte(b"format")], QRErrorCorrection.Q)
    for positions in QRCode.format_positions(code.version):
        for _ in range(100):
            modules = [list(row) for row in code.modules]
            for row, column in positions:
                modules[row][column] = rnd.random() < 0.5
            read = QRCode.decode(modules)
            assert (read, read.error_correction, read.mask) == (code, code.error_correction, code.mask)

def test_luma_between_pixels() -> None:
    luma = Luma(2, 2, bytes([0, 100, 200, 100]))
    for (x, y), value in (((0.5, 0.5), 0), ((1.5, 0.5), 100), ((1.0, 0.5), 50), ((0.5, 1.0), 100), ((1.0, 1.0), 100),
                          ((-9.0, 9.0), 200)):
        assert luma.at(x, y) == value

# ISO/IEC 18004: unused capacity is filled with padding codewords.
@pytest.mark.parametrize("version", [1, 2, 7])
def test_blocks_of_zeros_are_no_symbol(version: int) -> None:
    for level in QRErrorCorrection:
        modules = QRCode.draw(version, level, 0, bytes(QRCode.total_codewords(version)))
        with pytest.raises(ValueError):
            QRCode.decode(modules)
        empty = QRCode.encode([], level, version)
        assert QRCode.decode(empty.modules) == empty

def test_confidence_has_the_size_of_the_symbol() -> None:
    modules = QRCode.encode([QRSegment.byte(b"a")]).modules
    for confidence in ([], [[255] * 21] * 20, [[255] * 20] * 21):
        for read in (QRCode.decode, QRCode.decode_format, QRCode.decode_formats):
            with pytest.raises(ValueError):
                read(modules, confidence)

def test_what_was_restored_with_erasures_has_its_padding() -> None:
    """ISO/IEC 18004 7.4.9 and 7.4.10: a terminator, zeros up to the next codeword, then EC and
    11 in turn. Where more was restored than errors at unknown places could be, little else
    tells that the content is right."""
    version, level = 1, QRErrorCorrection.M
    writer = BitWriter()
    QRSegment.byte(b"abc").write(writer, version)
    writer.write(0, 4)
    start = writer.to_bytes()
    rest = QRCode.data_codewords(version, level) - len(start)
    standard = b"\xec\x11" * rest
    for padding, readable in ((standard, True), (b"\0" + standard, True), (b"\x5a" * rest, False)):
        data = start + padding[:rest]
        clean = QRCode.draw(version, level, 0, data + QRCode.REED_SOLOMON.encode(data, 10))
        assert QRCode.decode(clean).data == b"abc"
        # Six codewords: with two check symbols for protection, four errors can be corrected.
        damaged = [list(row) for row in clean]
        confidence = [[QRCode.MAX_CONFIDENCE] * len(clean) for _ in clean]
        for row, column in QRCode.data_positions(version)[:6 * 8]:
            damaged[row][column] = not damaged[row][column]
            confidence[row][column] = 0
        if readable:
            assert QRCode.decode(damaged, confidence).data == b"abc"
        else:
            with pytest.raises(ValueError):
                QRCode.decode(damaged, confidence)

def test_versions_that_do_not_exist_have_no_segments() -> None:
    for version in (0, 41):
        with pytest.raises(ValueError, match="version must be 1 to 40"):
            QRSegment.byte(b"a").write(BitWriter(), version)
        with pytest.raises(ValueError, match="version must be 1 to 40"):
            QRSegment.read_all(b"\0", version)
    assert [QRSegment.count_bits(QRMode.NUMERIC, version) for version in (1, 9, 10, 26, 27, 40)] == [10, 10, 12, 12, 14, 14]
