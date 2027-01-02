"""Images as a camera takes them: blurred by the lens, with little light, noise and small modules.

What an image shows follows from optics alone: light adds up, the values in the image are on the
curve of sRGB (IEC 61966-2-1), and the noise of light grows with its square root.
"""

import math
import random
from typing import List, NamedTuple, Sequence, Tuple

import pytest

from rcqr import RCQR, RCQR1Palette, RCQR1Reading, RCQRTracker, Raster
from rcqr.helpers import Burst, EqualizerCases, Light, Luma, QRCode, QRErrorCorrection, QRView, QRViews
from rcqr.helpers.raster import RGB

TEXT = "https://example.com/far"
ANGLE = 0.3

class Print(NamedTuple):
    """What the camera looks at."""
    code: QRCode
    colors: List[List[RGB]]
    background: RGB

def plain() -> Print:
    """An ordinary QR code, in black on white."""
    code = RCQR.from_text(TEXT).code
    return Print(code, [[(0, 0, 0) if dark else (255, 255, 255) for dark in row] for row in code.modules], (255, 255, 255))

def layered(palette: RCQR1Palette) -> Print:
    symbol = RCQR.from_text(TEXT, palette)
    return Print(symbol.code, symbol.colors(), palette.background)

PRINTS = {"plain": plain(), "dark": layered(RCQR1Palette.DARK), "light": layered(RCQR1Palette.LIGHT)}

class Camera(NamedTuple):
    """How a picture is taken. Lengths are in pixels."""
    module: float = 4.0
    blur: float = 0.5
    # The light that reaches the camera from something white, where 1 is the most that an image can show.
    light: float = 0.8
    # What is left of it on the other side of the symbol.
    far_light: float = 1.0
    # The noise of full light.
    noise: float = 0.002
    # Whether a lamp shines into the camera.
    lamp: bool = False
    # How far the symbol is from the middle.
    shift: float = 0.0
    # Another number gives other noise.
    frame: int = 1

    def side(self) -> int:
        return math.ceil(35 * self.module * (math.cos(ANGLE) + math.sin(ANGLE))) + 24

    def take(self, show: Print) -> Raster:
        """The picture of a print, slightly turned, on a card in the color of
        its background, and that on something gray."""
        side, size = self.side(), show.code.size
        parts = 2 if self.module >= 4 else 4
        colors = [[tuple(Light.of_srgb(value) for value in color) for color in row] for row in show.colors]
        card, gray = tuple(Light.of_srgb(value) for value in show.background), (0.2, 0.2, 0.2)
        sin, cos = math.sin(ANGLE) / self.module, math.cos(ANGLE) / self.module
        planes: List[List[List[float]]] = [[], [], []]
        for row in range(side):
            line = []
            for column in range(side):
                seen = []
                for part in range(parts * parts):
                    x = column + (part % parts + 0.5) / parts - side / 2 - self.shift
                    y = row + (part // parts + 0.5) / parts - side / 2
                    u, v = cos * x + sin * y + size / 2, cos * y - sin * x + size / 2
                    color = (colors[int(v)][int(u)] if 0 <= u < size and 0 <= v < size
                             else card if -4 <= u < size + 4 and -4 <= v < size + 4 else gray)
                    way = min(max(x / (size * self.module) + 0.5, 0.0), 1.0)
                    strength = self.light * (1 + (self.far_light - 1) * way) / parts ** 2
                    seen.append([value * strength for value in color])
                lit = self.lamp and column < 16 and row < 16
                line.append([1.0, 1.0, 1.0] if lit else [sum(values) for values in zip(*seen)])
            for plane, values in zip(planes, zip(*line)):
                plane.append(list(values))
        rnd = random.Random(self.frame)
        channels = []
        for plane in planes:
            # Along rows, and then along columns.
            for _ in range(2):
                plane = [list(values) for values in zip(*(self.blurred(values) for values in plane))]
            channels.append([value for values in plane for value in values])
        data = bytearray()
        for pixel in zip(*channels):
            for value in pixel:
                value += rnd.gauss(0, self.noise * math.sqrt(value + 0.01))
                data.append(int(Light.to_srgb(value) + 0.5))
        return Raster(side, side, bytes(data))

    def blurred(self, values: Sequence[float]) -> List[float]:
        reach = math.ceil(self.blur * 3)
        weights = [math.exp(-i * i / (2 * self.blur ** 2)) for i in range(-reach, reach + 1)]
        total = sum(weights)
        # Outside the image, its border goes on.
        line = [values[0]] * reach + list(values) + [values[-1]] * reach
        return [sum(a * b for a, b in zip(weights, line[i:])) / total for i in range(len(values))]

    def corners(self, size: int) -> List[Tuple[float, float]]:
        half, sin, cos = size * self.module / 2, math.sin(ANGLE), math.cos(ANGLE)
        return [(self.side() / 2 + self.shift + cos * u - sin * v, self.side() / 2 + sin * u + cos * v)
                for u, v in ((-half, -half), (half, -half), (-half, half), (half, half))]

def check(camera: Camera, show: Print, reading: RCQR1Reading) -> None:
    """Whether the symbol is the right one and in its place."""
    assert reading.code.modules == show.code.modules and reading.text == TEXT
    assert reading.location is not None
    for (x, y), (u, v) in zip(reading.location.corners(), camera.corners(show.code.size)):
        assert math.hypot(x - u, y - v) < camera.module

CONDITIONS = {
    "small": Camera(module=2.0, blur=0.9),
    "smaller": Camera(module=1.7, blur=0.8),
    "blurred": Camera(module=3.0, blur=1.5),
    "dark": Camera(module=6.0, light=0.012, noise=0.045),
    "uneven": Camera(far_light=0.15, blur=1.7),
    "lamp": Camera(light=0.01, noise=0.03, lamp=True),
}

@pytest.mark.parametrize("show", PRINTS)
@pytest.mark.parametrize("condition", CONDITIONS)
def test_bad_pictures_are_read(condition: str, show: str) -> None:
    camera = CONDITIONS[condition]
    reading = RCQR.read(camera.take(PRINTS[show]))
    check(camera, PRINTS[show], reading)
    if show != "plain" and condition in ("small", "blurred", "dark"):
        assert reading.layered

def test_views_can_be_chosen() -> None:
    camera, show = CONDITIONS["smaller"], PRINTS["plain"]
    image = camera.take(show)
    with pytest.raises(ValueError):
        RCQR.read_in(image, [])
    assert RCQR.read_all_in(image, []) == []
    check(camera, show, RCQR.read_in(image, [QRView(0, True)]))
    # Each symbol appears once, in however many views it is seen.
    readings = RCQR.read_all(image)
    assert len(readings) == 1
    check(camera, show, readings[0])

def test_nothing_is_read_where_nothing_is() -> None:
    rnd = random.Random(7)
    for light in (0.005, 0.05, 0.5):
        data = bytes(int(Light.to_srgb(light * rnd.gauss(1, 0.5)) + 0.5) for _ in range(120 * 120 * 3))
        assert RCQR.read_all(Raster(120, 120, data)) == []
    # Images in which no symbol has room are no failure.
    for width, height in ((1, 1), (1, 300), (20, 20), (21, 21), (43, 43), (300, 21)):
        assert RCQR.read_all(Raster(width, height, bytes([90]) * (width * height * 3))) == []

def test_black_areas_are_no_failure() -> None:
    # Where something black lies on a symbol there is no light at all. What is gone may be too much.
    symbol = RCQR.from_text("x" * 140, error_correction=QRErrorCorrection.L, version=7)
    black = range(13, 33)
    colors = [[(0, 0, 0) if row in black and column in black else color for column, color in enumerate(line)]
              for row, line in enumerate(symbol.colors())]
    margin = bytes(symbol.palette.background)
    side = (symbol.size + 8) * 3
    rows = b"".join((margin * 12 + b"".join(bytes(color) * 3 for color in line) + margin * 12) * 3 for line in colors)
    image = Raster(side, side, margin * (side * 12) + rows + margin * (side * 12))
    assert all(reading.code.modules == symbol.code.modules for reading in RCQR.read_all(image))

def test_a_copy_does_not_take_the_place_of_one_that_is_hard_to_see() -> None:
    # Two codes say the same. The one that is easy to see comes later, and elsewhere.
    small, large = Camera(module=1.7, blur=0.8), Camera(module=4.0)
    near, far = small.take(PRINTS["plain"]), large.take(PRINTS["plain"])
    height = max(near.height, far.height)

    def beside(other: bytes) -> Raster:
        rows = []
        for y in range(height):
            row = near.data[y * near.width * 3:(y + 1) * near.width * 3] or bytes([124]) * (near.width * 3)
            rows.append(row + other[y * far.width * 3:(y + 1) * far.width * 3])
        return Raster(near.width + far.width, height, b"".join(rows))

    alone, both = beside(bytes([124]) * len(far.data)), beside(far.data)
    tracker = RCQRTracker(RCQR)
    for _ in range(len(QRView.ALL)):
        sights = tracker.update(alone)
    assert [sight.id for sight in sights] == [0]
    for _ in range(2 * tracker.interval):
        sights = tracker.update(both)
        place = {sight.id: sight.reading.location.corners()[0][0] for sight in sights if sight.reading.location is not None}
        assert place[0] < near.width
    assert len(place) == 2 and place[1] > near.width

def test_symbols_that_are_hard_to_see_are_followed() -> None:
    # Each image is searched in another view. It is found once all had their turn, and stays from then on.
    tracker = RCQRTracker(RCQR)
    cameras = [Camera(module=1.7, blur=0.8, shift=i / 2) for i in range(4)]
    images = [camera.take(PRINTS["plain"]) for camera in cameras]
    seen = []
    for step in range(len(QRView.ALL) + 8):
        sights = tracker.update(images[step % 4])
        for sight in sights:
            assert sight.id == 0
            check(cameras[step % 4], PRINTS["plain"], sight.reading)
        seen.append(len(sights))
    first = seen.index(1)
    assert first < len(QRView.ALL) and set(seen[first:]) == {1}

def test_frames_in_the_dark_are_added_up() -> None:
    # Each of them is too dark, and a hand shakes.
    show = PRINTS["plain"]
    cameras = [Camera(module=5.0, light=0.01, noise=0.11, shift=shift, frame=frame)
               for frame, shift in enumerate((0, 5, 9, 4, -2, -6, -9, -4), 1)]
    images = [camera.take(show) for camera in cameras]
    burst = Burst(images[0])
    for camera, image in zip(cameras[1:], images[1:]):
        assert burst.add(image)
        assert abs(burst.shift[0] - camera.shift) <= 2 and abs(burst.shift[1]) <= 2
    tracker = RCQRTracker(RCQR)
    sights = [(camera, sight) for camera, image in zip(cameras, images) for sight in tracker.update(image)]
    assert sights
    for camera, sight in sights:
        assert sight.id == 0
        check(camera, show, sight.reading)

def test_bursts_of_the_same_image_are_that_image() -> None:
    image = Camera(module=2.0).take(PRINTS["dark"])
    burst = Burst(image)
    assert burst.add(image) and burst.shift == (0, 0) and burst.count == 2
    assert all(abs(a - b) <= 4 for a, b in zip(burst.image().data, image.data))
    # One of another size is none of these, and too small a one shows no movement.
    assert not burst.add(Raster(80, 90, bytes(80 * 90 * 3)))
    with pytest.raises(ValueError):
        Burst(Raster(63, 400, bytes(63 * 400 * 3)))

def test_light_follows_the_curve_of_srgb() -> None:
    # IEC 61966-2-1: linear up to 0.04045, then a power of 2.4.
    assert Light.of_srgb(10) == pytest.approx(10 / 255 / 12.92)
    assert Light.of_srgb(188) == pytest.approx(0.502886, abs=1e-6)
    assert (Light.of_srgb(0), Light.of_srgb(255)) == (0, 1)
    assert all(round(Light.to_srgb(Light.of_srgb(value))) == value for value in range(256))
    assert (Light.to_srgb(-1), round(Light.to_srgb(2))) == (0, 255)

def test_light_adds_up_when_an_image_is_made_smaller() -> None:
    # Black and white in turn give half of the light, and not half of the sRGB value. The last column is left out.
    half = Light.from_luma(Luma(7, 5, bytes(255 if i % 7 % 2 == 0 else 0 for i in range(35)))).halved()
    assert (half.width, half.height) == (3, 2)
    assert all(abs(light - 32768) <= 1 for light in half.data)
    with pytest.raises(ValueError):
        Light.from_luma(Luma(1, 9, bytes(9))).halved()

@pytest.mark.parametrize("width, height", [(1, 1), (2, 3), (16, 17), (33, 40)])
def test_even_areas_stay_even(width: int, height: int) -> None:
    luma = Luma(width, height, bytes([100]) * (width * height))
    light = Light.from_luma(luma)
    assert light.softened().data == light.data
    assert light.sharpened(light.softened()).data == light.data
    assert set(light.evened(light).data) == {0}
    large = luma.doubled()
    assert (large.width, large.height, set(large.data)) == (width * 2, height * 2, {100})

def test_contrast_becomes_the_same_everywhere() -> None:
    # Stripes of 4 pixels, a hundred times as bright on one side as on the other.
    row = bytes(round(Light.to_srgb(0.9 * 100 ** (-x / 199) * (0.2 if x // 4 % 2 else 1))) for x in range(200))
    image = Light.from_luma(Luma(200, 40, row * 40))
    even = image.evened(image)
    assert all((even.data[20 * 200 + x] > 128) == (x // 4 % 2 == 0) for x in range(200))

def test_doubled_images_lie_on_the_curve() -> None:
    # Any way of interpolating that is worth its name keeps a slope.
    large = Luma(30, 20, bytes(x * 4 + y * 3 for y in range(20) for x in range(30))).doubled()
    for y in range(6, 34):
        for x in range(6, 54):
            assert abs(large.data[y * 60 + x] - ((x / 2 - 0.25) * 4 + (y / 2 - 0.25) * 3)) <= 1

def test_views_have_the_size_that_they_say() -> None:
    views = QRViews(Luma(100, 90, bytes(i % 251 for i in range(9000))))
    for view in QRView.ALL:
        look = views.look(view)
        assert look is not None
        assert abs(look.width * view.scale - 100) < 4 and abs(look.height * view.scale - 90) < 4
    assert views.look(QRView(3, False)) is None
    # There is a view for modules of any size, and fewer for larger ones.
    counts = [sum(view.suits(module) for view in QRView.ALL) for module in (1, 3, 8, 20, 1000)]
    assert counts[0] == len(QRView.ALL) and counts == sorted(counts, reverse=True) and counts[-1] > 0
    with pytest.raises(ValueError):
        QRView(-1, False)

def test_equalizers_undo_a_mixture() -> None:
    # Each input is what two neighbors make together; the first source is 1.5 a - 0.5 b.
    rnd = random.Random(3)
    cases = EqualizerCases(3)
    for _ in range(50):
        x, y = rnd.random(), rnd.random()
        cases.add([0.75 * x + 0.25 * y, 0.25 * x + 0.75 * y, 1.0], x + 2)
    equalizer = cases.solve(0.0)
    assert equalizer is not None
    assert equalizer.weights == pytest.approx([1.5, -0.5, 2.0])
    assert equalizer.apply([0.75, 0.25, 1.0]) == pytest.approx(3.0)
    # A case that counts nothing changes nothing, and one that counts twice is the same as two.
    once, twice = EqualizerCases(1), EqualizerCases(1)
    once.add([2.0], 6.0, 2.0)
    once.add([1.0], 9.0, 0.0)
    twice.add([2.0], 6.0)
    twice.add([2.0], 6.0)
    assert (once.squares, once.results) == (twice.squares, twice.results)
    # Without enough cases there is no answer, unless the smallest weights are asked for.
    few = EqualizerCases(2)
    few.add([1.0, 1.0], 1.0)
    assert few.solve(0.0) is None
    smallest = few.solve(1e-6)
    assert smallest is not None and smallest.weights == pytest.approx([0.5, 0.5], abs=1e-3)
