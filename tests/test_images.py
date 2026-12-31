"""Images with multiple codes, perspective and local changes of scale."""

import math

from rcqr import RCQR, RCQR1Palette, Raster

def test_copies_in_rows_and_both_polarities() -> None:
    # Twelve symbols have more finders than the old limit for one pass.
    names = ["copy" if i % 2 else str(i) for i in range(12)]
    codes = [RCQR.from_text(name, RCQR1Palette.LIGHT if i % 3 else RCQR1Palette.DARK).to_raster(5, 4)
             for i, name in enumerate(names)]
    side = codes[0].width
    data = b"".join(code.data[row * side * 3:(row + 1) * side * 3]
                    for start in (0, 4, 8) for row in range(side) for code in codes[start:start + 4])
    image = Raster(4 * side, 3 * side, data)
    readings = RCQR.read_all(image)
    assert [reading.text for reading in readings] == names
    for i, reading in enumerate(readings):
        assert reading.layered and reading.location is not None
        x, y = reading.location.corners()[0]
        assert abs(x - (i % 4 * side + 20)) < 1 and abs(y - (i // 4 * side + 20)) < 1
    assert RCQR.read(image).text in names
    assert RCQR.read_all(Raster(100, 100, bytes(30000))) == []

def test_perspective_with_and_without_alignment() -> None:
    # The near edge is twice as wide as the far one.
    for version in (1, 4):
        symbol = RCQR.from_text("tilt", RCQR1Palette.LIGHT, version=version)
        colors = symbol.colors()
        n = symbol.code.size
        data = bytearray()
        for y in range(400):
            t = (y + 0.5 - 45) / 310
            v = n * 2 * t / (1 + t)
            for x in range(400):
                u = n * (0.5 + (x + 0.5 - 200) / (156 * (1 + t)))
                data.extend(colors[int(v)][int(u)] if 0 <= u < n and 0 <= v < n else (255, 255, 255))
        reading = RCQR.read(Raster(400, 400, bytes(data)))
        assert reading.layered and reading.code == symbol.code and reading.location is not None
        for (x, y), (u, v) in zip(reading.location.corners(), [(122, 45), (278, 45), (44, 355), (356, 355)]):
            assert math.hypot(x - u, y - v) < 3

def test_ordinary_qr_and_rcqr_on_a_bent_sheet() -> None:
    # The outer edges stay put. In the middle the rows shift by about
    # one module, by a different amount on each side of the sheet.
    data = bytearray()
    for i in (0, 1):
        symbol = RCQR.from_text("warp " + str(i), RCQR1Palette.DARK, version=4)
        colors = symbol.colors()
        for y in range(328):
            for x in range(328):
                u, v = (x + 0.5) / 8 - 4, (y + 0.5) / 8 - 4
                if i == 0:
                    v -= 1.1 * max(0, math.sin((v - 6) / 21 * math.pi)) * (1 - 0.4 * u / 33)
                else:
                    u -= 1.15 * max(0, math.sin((u - 6) / 21 * math.pi)) * (0.6 + 0.4 * v / 33)
                if not (0 <= u < 33 and 0 <= v < 33):
                    data.extend(symbol.palette.background if i else (255, 255, 255))
                elif i:
                    data.extend(colors[int(v)][int(u)])
                else:
                    data.extend((0, 0, 0) if symbol.code.modules[int(v)][int(u)] else (255, 255, 255))
    readings = RCQR.read_all(Raster(328, 656, bytes(data)))
    assert [(reading.text, reading.layered) for reading in readings] == [("warp 0", False), ("warp 1", True)]
