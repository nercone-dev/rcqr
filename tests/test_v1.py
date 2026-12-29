"""RCQR version 1, against spec/v1.md."""

import math
import random
import re
import time
import xml.etree.ElementTree as ElementTree
from pathlib import Path
from typing import Dict, Iterator, List, Set, Tuple

import pytest

from rcqr import RCQR, RCQR1, QRCode, QRErrorCorrection, QRSegment, Raster, RCQR1Palette, RCQRBase
from rcqr.helpers import QRLocator

RGB = Tuple[int, int, int]
TESTDATA = Path(__file__).parent.parent / "testdata"
PALETTES = [RCQR1Palette.DARK, RCQR1Palette.LIGHT, RCQR1Palette.VIVID]
FOREIGN: RGB = (150, 110, 60)

def rows(name: str) -> Iterator[Tuple[str, int, QRErrorCorrection, int, List[str]]]:
    for line in (TESTDATA / name).read_text(encoding="utf-8").splitlines():
        if line and not line.startswith("#"):
            text, version, level, mask, modules = line.split("\t")
            size = int(version) * 4 + 17
            yield text, int(version), QRErrorCorrection[level], int(mask), [modules[i * size:(i + 1) * size] for i in range(size)]

def painted(modules: List[str], palette: RCQR1Palette) -> List[List[RGB]]:
    return [[palette.front if m == "F" else FOREIGN if m == "X" else palette.color(int(m)) for m in row] for row in modules]

@pytest.mark.parametrize("row", list(rows("vectors.tsv")), ids=lambda row: f"{row[1]}-{row[2].name}-{row[3]}")
def test_vectors(row: Tuple[str, int, QRErrorCorrection, int, List[str]]) -> None:
    text, version, level, mask, modules = row
    symbol = RCQR1.from_text(text, None, level, version, mask)
    shown = [["F" if symbol.layers(r, c) is None else str(symbol.layers(r, c)) for c in range(symbol.size)] for r in range(symbol.size)]
    assert shown == [list(line) for line in modules]
    for palette in PALETTES:
        reading = RCQR1.read_colors(painted(modules, palette))
        assert (reading.text, reading.layered) == (text, True)
        assert (reading.code.version, reading.code.error_correction, reading.code.mask) == (version, level, mask)

@pytest.mark.parametrize("row", list(rows("damaged.tsv")), ids=lambda row: f"{row[1]}-{row[2].name}-{row[3]}")
def test_damaged_symbols_are_restored(row: Tuple[str, int, QRErrorCorrection, int, List[str]]) -> None:
    text, version, _, _, modules = row
    with pytest.raises(ValueError):
        QRCode.decode([[m == "F" for m in line] for line in modules])
    reading = RCQR1.read_colors(painted(modules, RCQR1Palette.DARK))
    assert (reading.text, reading.layered) == (text, True)
    assert reading.restored > 0

# Section 4: composites in the order red, green, blue at half opacity, and their contrast.
def test_palettes() -> None:
    for palette in PALETTES:
        for layers in range(8):
            color = [float(v) for v in palette.background]
            for i in range(3):
                if layers >> i & 1:
                    color = [(c + v) / 2 for c, v in zip(color, palette.layers[i])]
            assert all(abs(a - b) <= 0.5 for a, b in zip(palette.color(layers), color))
        ratios = palette.ratios()
        assert ratios[0] == 0 and all(0 < ratio <= 2 / 3 for ratio in ratios[1:])
    assert [round(max(p.ratios()), 3) for p in PALETTES] == [0.325, 0.316, 0.518]
    assert [p.compatible for p in PALETTES] == [True, True, False]
    assert RCQR1.from_text("a").palette == RCQR1Palette.DARK

def test_invalid_palettes_are_rejected() -> None:
    white, black, red = (255, 255, 255), (0, 0, 0), (200, 0, 0)
    for front, background, layers in (
            (white, white, [red, red, red]), (white, black, [red, (0, 200, 0)]), (white, black, [black, red, red]),
            ((128, 128, 128), (200, 200, 200), [white, white, white]), ((256, 0, 0), black, [red, red, red]),
            (white, black, [(1, 0, 0), (2, 0, 0), (4, 0, 0)]), (white, black, [(250, 250, 250), (250, 250, 200), (250, 200, 250)])):
        with pytest.raises(ValueError):
            RCQR1Palette(front, background, layers)

# Section 3.1: in the corners, only one layer is ever visible.
def test_calibration_modules_show_one_layer() -> None:
    assert len(RCQR1.calibration_modules(21)) == 31
    for text in ("a", "https://nercone.dev/", "x" * 200):
        symbol = RCQR1.from_text(text)
        last = symbol.size - 1
        for r, c in RCQR1.calibration_modules(symbol.size):
            assert symbol.layers(r, c) in (0, 2)
            assert symbol.layers(r, last - c) in (0, 4)
            assert symbol.layers(last - r, c) in (0, 1)

def test_calibration_modules_always_suffice_from_version_2() -> None:
    for version in range(2, 41):
        size = QRCode.size_of(version)
        function = QRCode.function_modules(version)
        seen = [function[size - 1 - r][size - 1 - c] for r, c in RCQR1.calibration_modules(size)]
        assert (seen.count(True), seen.count(False)) == (4, 6)

def test_symbols_without_calibration_are_rejected() -> None:
    code = QRCode.encode([QRSegment.byte(b"a")], QRErrorCorrection.L, 1)
    for value in (True, False):
        modules = [[value if r > 12 and c > 12 else m for c, m in enumerate(row)] for r, row in enumerate(code.modules)]
        with pytest.raises(ValueError):
            RCQR1(QRCode(1, QRErrorCorrection.L, 0, modules, code.segments))

def test_every_alias_and_interface() -> None:
    assert RCQR is RCQR1 and issubclass(RCQR1, RCQRBase) and RCQR1.VERSION == 1

# Section 2: the front above the layers, each at half opacity, in the order red, green, blue.
def test_svg_structure() -> None:
    symbol = RCQR1.from_text("https://nercone.dev/")
    root = ElementTree.fromstring(symbol.to_svg(quiet_zone=2))
    namespace = "{http://www.w3.org/2000/svg}"
    assert root.get("viewBox") == "-2 -2 29 29"
    paths = root.findall(namespace + "path")
    assert [p.get("fill") for p in paths] == ["#d23337", "#4b8f5c", "#4c71ae", "#ffffff"]
    assert [p.get("fill-opacity") for p in paths] == ["0.5", "0.5", "0.5", None]
    rect = root.find(namespace + "rect")
    assert rect is not None and rect.get("fill") == "#181818"

def outlines(data: str) -> List[List[Tuple[int, int]]]:
    """The corners of each subpath of path data made of M, h, v and z."""
    out: List[List[Tuple[int, int]]] = []
    for subpath in data.split("z")[:-1]:
        start = re.fullmatch(r"M(\d+) (\d+)((?:[hv]-?\d+)+)", subpath)
        assert start is not None
        x, y = int(start[1]), int(start[2])
        out.append([(x, y)])
        for command, length in re.findall(r"([hv])(-?\d+)", start[3]):
            x, y = (x + int(length), y) if command == "h" else (x, y + int(length))
            out[-1].append((x, y))
    return out

def groups(cells: List[List[bool]]) -> int:
    """The number of groups of covered modules that share edges."""
    left = {(r, c) for r, row in enumerate(cells) for c, cell in enumerate(row) if cell}
    count = 0
    while left:
        count += 1
        reached = [left.pop()]
        while reached:
            r, c = reached.pop()
            for place in ((r - 1, c), (r + 1, c), (r, c - 1), (r, c + 1)):
                if place in left:
                    left.remove(place)
                    reached.append(place)
    return count

# Section 2: each layer covers its modules, and modules that share edges form one shape.
@pytest.mark.parametrize("version", (2, 7, 40))
def test_svg_shapes(version: int) -> None:
    symbol = RCQR1.from_text("https://nercone.dev/", version=version)
    size = symbol.size
    modules = symbol.code.modules
    last = size - 1
    expected = [
        [[modules[r][last - c] for c in range(size)] for r in range(size)],
        [[modules[last - r][last - c] for c in range(size)] for r in range(size)],
        [[modules[last - r][c] for c in range(size)] for r in range(size)],
        [list(row) for row in modules],
    ]
    paths = ElementTree.fromstring(symbol.to_svg()).findall("{http://www.w3.org/2000/svg}path")
    assert len(paths) == len(expected)
    for path, cells in zip(paths, expected):
        # The upright unit edges, with the direction in which they are drawn.
        upright: Dict[Tuple[int, int], int] = {}
        level: Set[Tuple[int, int]] = set()
        shapes = 0
        for corners in outlines(path.get("d", "")):
            sides = list(zip(corners, corners[1:] + corners[:1]))
            # Holes run the other way around, so their area is negative.
            shapes += sum(x0 * y1 - x1 * y0 for (x0, y0), (x1, y1) in sides) > 0
            for i, ((x0, y0), (x1, y1)) in enumerate(sides):
                assert (x0 == x1) != (y0 == y1)
                # Sides alternate, so none is split in two.
                assert (x0 == x1) != (sides[i - 1][0][0] == x0)
                for y in range(min(y0, y1), max(y0, y1)):
                    assert (x0, y) not in upright
                    upright[x0, y] = 1 if y1 > y0 else -1
                for x in range(min(x0, x1), max(x0, x1)):
                    assert (x, y0) not in level
                    level.add((x, y0))
        # Modules that only touch at a corner are separate shapes.
        assert shapes == groups(cells)
        # The winding number is 1 or -1 inside and 0 outside, so both fill rules agree.
        for r in range(size):
            winding = 0
            for c in range(size):
                winding += upright.get((c, r), 0)
                assert abs(winding) == cells[r][c]
        # Edges lie only between a module that is covered and one that is not.
        assert level == {(c, r) for r in range(size + 1) for c in range(size)
                         if (r > 0 and cells[r - 1][c]) != (r < size and cells[r][c])}
        assert set(upright) == {(c, r) for r in range(size) for c in range(size + 1)
                                if (c > 0 and cells[r][c - 1]) != (c < size and cells[r][c])}

@pytest.mark.parametrize("palette", PALETTES)
def test_raster_and_read(palette: RCQR1Palette) -> None:
    for text in ("", "12345", "こんにちは", "https://nercone.dev/" * 8):
        symbol = RCQR1.from_text(text, palette)
        raster = symbol.to_raster(4)
        assert raster.width == raster.height == (symbol.size + 8) * 4
        assert raster.pixel(0, 0) == palette.background and raster.pixel(16, 16) == palette.front
        reading = RCQR1.read(Raster.from_png(raster.to_png()))
        assert (reading.text, reading.layered, reading.code) == (text, True, symbol.code)

def turned(raster: Raster) -> Raster:
    pixels = [raster.pixel(x, raster.height - 1 - y) for x in range(raster.width) for y in range(raster.height)]
    return Raster(raster.height, raster.width, b"".join(map(bytes, pixels)))

def mirrored(raster: Raster) -> Raster:
    pixels = [raster.pixel(raster.width - 1 - x, y) for y in range(raster.height) for x in range(raster.width)]
    return Raster(raster.width, raster.height, b"".join(map(bytes, pixels)))

# The module size looks largest at 45 degrees.
def test_read_version_1_at_45_degrees() -> None:
    symbol = RCQR1.from_text("45", RCQR1Palette.LIGHT, version=1)
    source = symbol.to_raster(6)
    side = source.width * 3 // 2
    pixels = bytearray()
    for y in range(side):
        for x in range(side):
            dx, dy = (x + 0.5 - side / 2) * 0.5 ** 0.5, (y + 0.5 - side / 2) * 0.5 ** 0.5
            u, v = int(dx + dy + source.width / 2), int(dy - dx + source.width / 2)
            inside = 0 <= u < source.width and 0 <= v < source.height
            pixels += bytes(source.pixel(u, v) if inside else (255, 255, 255))
    reading = RCQR1.read(Raster(side, side, bytes(pixels)))
    assert (reading.text, reading.layered) == ("45", True)

def test_read_in_any_orientation() -> None:
    raster = RCQR1.from_text("orientation").to_raster(3)
    for _ in range(4):
        raster = turned(raster)
        for image in (raster, mirrored(raster)):
            reading = RCQR1.read(image)
            assert (reading.text, reading.layered) == ("orientation", True)

# Section 7: ordinary QR codes, of both polarities, are read as such.
def test_read_ordinary_qr_codes() -> None:
    code = QRCode.encode([QRSegment.byte(b"ordinary")], QRErrorCorrection.M)
    for front, background in (((0, 0, 0), (255, 255, 255)), ((255, 255, 255), (0, 0, 0))):
        side = code.size + 8
        pixels = bytearray()
        for y in range(side * 3):
            for x in range(side * 3):
                r, c = y // 3 - 4, x // 3 - 4
                pixels += bytes(front if 0 <= r < code.size and 0 <= c < code.size and code.modules[r][c] else background)
        reading = RCQR1.read(Raster(side * 3, side * 3, bytes(pixels)))
        assert (reading.text, reading.layered, reading.restored) == ("ordinary", False, 0)

# Section 5: the colors are measured, so scaled and shifted channels do not matter.
def test_read_under_colored_light() -> None:
    symbol = RCQR1.from_text("https://nercone.dev/")
    colors = [[(40 + r * 7 // 10, 20 + g * 9 // 10, 10 + b // 2) for r, g, b in row] for row in symbol.colors()]
    reading = RCQR1.read_colors(colors)
    assert (reading.text, reading.layered, reading.restored) == ("https://nercone.dev/", True, 0)

# Section 6: a damaged module is restored if an undamaged module of its group is light.
def test_isolated_damage_is_restored_by_the_group() -> None:
    symbol = RCQR1.from_text("https://nercone.dev/", None, QRErrorCorrection.L)
    size = symbol.size
    colors = symbol.colors()
    references = RCQR1.read_colors(colors).references
    assert references is not None
    function = QRCode.function_modules(symbol.code.version)
    own = symbol.code.modules
    for row, column in random.Random(1).sample([(r, c) for r in range(size) for c in range(size)], 60):
        damaged = [list(line) for line in colors]
        damaged[row][column] = FOREIGN
        modules, confidence = RCQR1.reconcile(damaged, references, function, own)
        partners = set(RCQR1.partners(size, row, column)) - {(row, column)}
        if function[row][column] is not None or any(not own[r][c] for r, c in partners):
            assert modules[row][column] == own[row][column] and confidence[row][column] > 0
        else:
            assert confidence[row][column] == 0

# Section 7: what cannot be corrected is not returned.
def test_noise_is_not_read() -> None:
    rnd = random.Random(7)
    for size in (21, 25, 45):
        for _ in range(4):
            with pytest.raises(ValueError):
                RCQR1.read_colors([[rnd.choice([(255, 255, 255), (24, 24, 24), (117, 38, 40), (50, 84, 58)])
                                    for _ in range(size)] for _ in range(size)])
    for raster in (Raster(1, 1, b"\0\0\0"), Raster(90, 70, bytes(rnd.randrange(256) for _ in range(18900)))):
        with pytest.raises(ValueError):
            RCQR1.read(raster)

def test_invalid_arguments_are_rejected() -> None:
    symbol = RCQR1.from_text("a")
    for call in (lambda: symbol.to_svg(-1), lambda: symbol.to_raster(0), lambda: symbol.to_raster(8, -1),
                 lambda: symbol.to_raster(1000), lambda: RCQR1.from_text("a", mask=8), lambda: RCQR1.from_text("a", version=41),
                 lambda: RCQR1.read_colors([]), lambda: RCQR1.read_colors([[(0, 0, 256)] * 21] * 21), lambda: RCQR1.read_colors([[(0, 0)] * 21] * 21), lambda: RCQR1.read_colors([[(0, 0, 0)] * 20] * 21),
                 lambda: QRLocator(symbol.to_raster(1), False, 1.0)):
        with pytest.raises(ValueError):
            call()

def shrunk(raster: Raster, side: int) -> Raster:
    """raster shrunk to side pixels, each the mean of the area it covers."""
    scale = raster.width / side
    shares = []
    for place in range(side):
        start, end = place * scale, (place + 1) * scale
        pixels = range(int(start), min(raster.width, math.ceil(end)))
        shares.append([(pixel, (min(pixel + 1, end) - max(pixel, start)) / scale) for pixel in pixels])
    # First every row, then every column.
    rows = [[[sum(raster.pixel(x, y)[i] * share for x, share in shares[place]) for i in range(3)] for place in range(side)]
            for y in range(raster.height)]
    return Raster(side, side, bytes(int(sum(rows[y][x][i] * share for y, share in shares[place]) + 0.5)
                                    for place in range(side) for x in range(side) for i in range(3)))

def covered(raster: Raster, module: int, row: int, column: int, width: int) -> Raster:
    """raster with 7 rows of width modules in one color, counted from the top left of the symbol."""
    data = bytearray(raster.data)
    for y in range((row + 4) * module, (row + 11) * module):
        start = (y * raster.width + (column + 4) * module) * 3
        data[start:start + width * module * 3] = bytes((40, 45, 42)) * (width * module)
    return Raster(raster.width, raster.height, bytes(data))

@pytest.mark.parametrize("palette", [RCQR1Palette.DARK, RCQR1Palette.LIGHT])
@pytest.mark.parametrize("text", ["small", "https://nercone.dev/"])
def test_small_modules_are_read(palette: RCQR1Palette, text: str) -> None:
    symbol = RCQR1.from_text(text, palette)
    for module in (1.5, 1.8, 2.3):
        side = round((symbol.code.size + 8) * module)
        assert RCQR1.read(shrunk(symbol.to_raster(4), side)).text == text

@pytest.mark.parametrize("palette", [RCQR1Palette.DARK, RCQR1Palette.LIGHT])
@pytest.mark.parametrize("text", ["covered", "https://nercone.dev/", "https://nercone.dev/" * 6])
def test_one_finder_pattern_may_be_covered(palette: RCQR1Palette, text: str) -> None:
    symbol = RCQR1.from_text(text, palette)
    far = symbol.code.size - 7
    for row, column in ((0, 0), (0, far), (far, 0)):
        for width in (2, 7):
            reading = RCQR1.read(covered(symbol.to_raster(6), 6, row, column, width))
            assert reading.text == text and reading.code == symbol.code

def test_small_and_covered() -> None:
    symbol = RCQR1.from_text("https://nercone.dev/")
    image = covered(symbol.to_raster(8), 8, symbol.code.size - 7, 0, 2)
    assert RCQR1.read(shrunk(image, round((symbol.code.size + 8) * 1.6))).text == "https://nercone.dev/"

def test_images_that_show_no_symbol_are_refused_soon() -> None:
    start = time.perf_counter()
    with pytest.raises(ValueError):
        RCQR1.read(Raster(1, 1 << 23, b"\xff" * (3 << 23)))
    # Two finder patterns far apart, with a timing pattern between them.
    width = 2001
    finder = [[max(abs(x - 3), abs(y - 3)) in (0, 1, 3) for x in range(8)] for y in range(7)]
    rows = [[False] * width for _ in range(40)]
    for y, row in enumerate(finder):
        rows[y + 8][:8] = row
        rows[y + 8][-8:] = row[::-1]
    rows[14][8:-8] = [x % 2 == 0 for x in range(8, width - 8)]
    with pytest.raises(ValueError):
        RCQR1.read(Raster(width, 40, b"".join(b"\0\0\0" if dark else b"\xff\xff\xff" for row in rows for dark in row)))
    # It took minutes when the search grew with the distance.
    assert time.perf_counter() - start < 20

def test_small_symbols_are_found_in_large_images() -> None:
    # At first, not every row of such an image is searched.
    symbol = RCQR1.from_text("https://nercone.dev/").to_raster(2, 4)
    width, height, x, y = 901, 1301, 700, 1111
    rows = [bytearray(symbol.data[:3] * width) for _ in range(height)]
    for i in range(symbol.height):
        start = i * symbol.width * 3
        rows[y + i][x * 3:(x + symbol.width) * 3] = symbol.data[start:start + symbol.width * 3]
    reading = RCQR1.read(Raster(width, height, b"".join(rows)))
    assert reading.text == "https://nercone.dev/" and reading.layered
    assert reading.location is not None
    corner = reading.location.corners()[0]
    assert math.hypot(corner[0] - x - 8, corner[1] - y - 8) < 1

def test_what_looks_like_finder_patterns_hides_no_symbol() -> None:
    # Enough of them are seen in the rows that are searched first, and none of the symbol's.
    symbol = RCQR1.from_text("https://nercone.dev/").to_raster(2, 4)
    width, height = 901, 2101
    rows = [bytearray(symbol.data[:3] * width) for _ in range(height)]
    for i in range(symbol.height):
        start = i * symbol.width * 3
        rows[1777 + i][2103:2103 + symbol.width * 3] = symbol.data[start:start + symbol.width * 3]
    for x, y in ((40, 60), (600, 330), (90, 1200)):
        for r in range(70):
            for c in range(70):
                if max(abs(r // 10 - 3), abs(c // 10 - 3)) != 2:
                    rows[y + r][(x + c) * 3:(x + c) * 3 + 3] = b"\xff\xff\xff"
    reading = RCQR1.read(Raster(width, height, b"".join(rows)))
    assert reading.text == "https://nercone.dev/" and reading.layered

def test_readings_tell_where_the_symbol_is() -> None:
    symbol = RCQR1.from_text("https://nercone.dev/")
    location = RCQR1.read(symbol.to_raster(8, 4)).location
    assert location is not None
    near, far = 32, 32 + 8 * symbol.code.size
    for (x, y), (ex, ey) in zip(location.corners(), ((near, near), (far, near), (near, far), (far, far))):
        assert math.hypot(x - ex, y - ey) < 1
    assert RCQR1.read_colors(symbol.colors()).location is None
