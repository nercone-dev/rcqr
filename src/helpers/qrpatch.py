from __future__ import annotations

import math
from typing import TYPE_CHECKING, ClassVar, List, Optional, Sequence, Tuple

from .equalizer import Equalizer, EqualizerCases
from .light import Light
from .qrcode import QRCode
from .raster import RGB, Raster

if TYPE_CHECKING:
    from .qrlocator import QRLocation

# A color in proportion to light.
LinearRGB = Tuple[float, float, float]

class QRPatch:
    """The part of an image in which a QR code is, with the means to take its
    modules apart. Raises ValueError if there is no QR code at this place.

    Blur, shake and small pixels mix the light of neighboring modules. How
    they do that is learned from the symbol itself: many of its modules are
    known, such as those of the finder patterns, and an Equalizer is made
    that gives their values from the light in and around each of them.
    Applied to the others, it gives theirs.
    """

    # How far from the center of a module light is taken into account, in half modules.
    REACH: ClassVar[int] = 3
    SIDE: ClassVar[int] = 2 * REACH + 1
    # The points for a module, and a constant.
    INPUTS: ClassVar[int] = SIDE ** 2 + 1
    MARGIN: ClassVar[int] = REACH + 1
    # The weight of the squares of the equalizer's weights.
    RIDGE: ClassVar[float] = 0.02
    # How often modules that were decided are taken as known to decide all of them again.
    ROUNDS: ClassVar[int] = 3
    # More modules tell an equalizer nothing new, but take time.
    MAX_CASES: ClassVar[int] = 1500
    # The share of the known modules that have to be right for a symbol to be there.
    MIN_KNOWN: ClassVar[float] = 0.85
    # Modules of fewer pixels are sampled on the smoothest curve through the pixels, which
    # otherwise would blur them once more, and in some places more than in others.
    SMALL_SIDE: ClassVar[float] = 4.0
    # The pixels on each side that this curve depends on.
    WINDOW: ClassVar[int] = 3
    # The most points, in each direction, whose mean is a sample.
    MOST_POINTS: ClassVar[int] = 5
    # The modules from one place where the levels are measured to the next, and around it.
    LEVEL_STEP: ClassVar[int] = 4
    LEVEL_REACH: ClassVar[int] = 9
    # The share of the light that the brightest places have in colors.
    BRIGHT: ClassVar[float] = 0.83
    __slots__ = ("size", "inverted", "samples", "light", "levels", "equalizer")

    def __init__(self, raster: Raster, location: QRLocation) -> None:
        self.size: int = location.size
        self.inverted: bool = location.inverted
        function = QRCode.function_modules(QRCode.version_of(self.size))
        # The light at points half a module apart, from MARGIN points before the symbol.
        self.samples: List[List[LinearRGB]] = self.sampled(raster, location)
        # The brightness of each.
        self.light: List[List[float]] = [[self.brightness(color) for color in row] for row in self.samples]
        # For each module, and those around the symbol, the light of the darkest places nearby,
        # and how much brighter the brightest ones are.
        self.levels: List[List[Tuple[float, float]]] = self.measured(self.light, self.size)
        self.equalizer: Equalizer = self.learned(function)

    def transposed(self) -> QRPatch:
        """The patch of the same symbol seen in a mirror."""
        out = object.__new__(QRPatch)
        out.size, out.inverted = self.size, self.inverted
        out.samples = [list(column) for column in zip(*self.samples)]
        out.light = [list(column) for column in zip(*self.light)]
        out.levels = [list(column) for column in zip(*self.levels)]
        weights = self.equalizer.weights
        out.equalizer = Equalizer([weights[i % self.SIDE * self.SIDE + i // self.SIDE] for i in range(self.SIDE ** 2)] + weights[-1:])
        return out

    @staticmethod
    def brightness(color: LinearRGB) -> float:
        """The brightness of a color in proportion to light (Rec. 709)."""
        return 0.2126 * color[0] + 0.7152 * color[1] + 0.0722 * color[2]

    # Sampling

    @classmethod
    def sampled(cls, raster: Raster, location: QRLocation) -> List[List[LinearRGB]]:
        """The light at the points of the patch, each the mean of its surroundings."""
        light = [Light.of_srgb(value) for value in range(256)]
        apply = location.transform.apply
        middle = location.size / 2
        center, beside = apply(middle, middle), apply(middle + 1, middle)
        side = math.hypot(beside[0] - center[0], beside[1] - center[1])
        # About one for each pixel.
        points = min(max(int(side / 2 + 0.5), 1), cls.MOST_POINTS)
        look = cls.smooth if side < cls.SMALL_SIDE else cls.straight
        insides = [(point + 0.5) / points - 0.5 for point in range(points)]
        across = 2 * location.size + 1 + 2 * cls.MARGIN
        out = []
        for row in range(across):
            line = []
            for column in range(across):
                colors = [look(raster, light, *apply((column - cls.MARGIN + x) / 2, (row - cls.MARGIN + y) / 2))
                          for y in insides for x in insides]
                red, green, blue = [sum(channel) / len(colors) for channel in zip(*colors)]
                line.append((red, green, blue))
            out.append(line)
        return out

    @staticmethod
    def straight(raster: Raster, light: Sequence[float], x: float, y: float) -> LinearRGB:
        """The light between the centers of the four pixels around a place,
        in proportion to how near they are."""
        width, data = raster.width, raster.data
        x, y = min(max(x - 0.5, 0.0), width - 1.0), min(max(y - 0.5, 0.0), raster.height - 1.0)
        left, top = int(x), int(y)
        dx, dy = x - left, y - top
        a = (top * width + left) * 3
        b = a + (3 if left + 1 < width else 0)
        down = width * 3 if top + 1 < raster.height else 0
        out = []
        for i in range(3):
            p, q, r, s = light[data[a + i]], light[data[b + i]], light[data[a + down + i]], light[data[b + down + i]]
            above, below = p + (q - p) * dx, r + (s - r) * dx
            out.append(above + (below - above) * dy)
        return out[0], out[1], out[2]

    @classmethod
    def smooth(cls, raster: Raster, light: Sequence[float], x: float, y: float) -> LinearRGB:
        """The light at a place on the smoothest curve through the pixels around it (Lanczos)."""
        width, data = raster.width, raster.data
        columns, rows = cls.window(x, width), cls.window(y, raster.height)
        red = green = blue = 0.0
        for row, down in rows:
            start = row * width
            for column, across in columns:
                place = (start + column) * 3
                weight = down * across
                red += light[data[place]] * weight
                green += light[data[place + 1]] * weight
                blue += light[data[place + 2]] * weight
        return red, green, blue

    @classmethod
    def window(cls, value: float, size: int) -> List[Tuple[int, float]]:
        """The pixels around a coordinate, and what each counts."""
        value = min(max(value - 0.5, -1.0), float(size))
        first = math.floor(value) - cls.WINDOW + 1
        weights = [cls.lanczos(value - first - i) for i in range(2 * cls.WINDOW)]
        total = sum(weights)
        return [(min(max(first + i, 0), size - 1), weight / total) for i, weight in enumerate(weights)]

    @classmethod
    def lanczos(cls, distance: float) -> float:
        if abs(distance) < 1e-9:
            return 1.0
        if abs(distance) >= cls.WINDOW:
            return 0.0
        angle = math.pi * distance
        return cls.WINDOW * math.sin(angle) * math.sin(angle / cls.WINDOW) / (angle * angle)

    @classmethod
    def measured(cls, light: Sequence[Sequence[float]], size: int) -> List[List[Tuple[float, float]]]:
        """The levels of each module, and of those around the symbol. They
        are measured at some places, and interpolated in between."""
        places = (size + cls.LEVEL_STEP - 1) // cls.LEVEL_STEP + 1
        low: List[List[float]] = []
        high: List[List[float]] = []
        # Every other point tells as much as all of them.
        ranges = [slice(max(middle - cls.LEVEL_REACH, 0), middle + cls.LEVEL_REACH + 1, 2)
                  for middle in (place * cls.LEVEL_STEP * 2 + cls.MARGIN for place in range(places))]
        for rows in ranges:
            lines = light[rows]
            near = [sorted([value for line in lines for value in line[columns]]) for columns in ranges]
            # Single places may be damaged, or brighter by noise.
            # The smoothest curve through pixels can go below 0 beside an edge.
            low.append([max(values[len(values) // 12], 0.0) for values in near])
            high.append([max(values[len(values) - 1 - len(values) // 12], 0.0) for values in near])

        def split(module: int) -> Tuple[int, float]:
            place = min(max((module - 0.5) / cls.LEVEL_STEP, 0.0), places - 1.0)
            whole = min(int(place), places - 2)
            return whole, place - whole

        def between(of: Sequence[Sequence[float]], top: int, dy: float, left: int, dx: float) -> float:
            above = of[top][left] + (of[top][left + 1] - of[top][left]) * dx
            below = of[top + 1][left] + (of[top + 1][left + 1] - of[top + 1][left]) * dx
            return above + (below - above) * dy

        ways = [split(module) for module in range(size + 2)]
        out = []
        for down in ways:
            line = []
            for across in ways:
                least = between(low, *down, *across)
                line.append((least, max(between(high, *down, *across) - least, 1e-6)))
            out.append(line)
        return out

    # Learning

    def inputs(self, row: int, column: int) -> List[float]:
        """The light around a module of levels, where 0 is as dark as the
        darkest places nearby and 1 as bright as the brightest ones, and then
        a 1."""
        low, range_ = self.levels[row][column]
        left = 2 * column + self.MARGIN - 1 - self.REACH
        top = 2 * row + self.MARGIN - 1 - self.REACH
        out = [(light - low) / range_ for line in self.light[top:top + self.SIDE] for light in line[left:left + self.SIDE]]
        out.append(1.0)
        return out

    def learned(self, function: Sequence[Sequence[Optional[bool]]]) -> Equalizer:
        """Makes the equalizer from the known modules, and then from all that it decides."""
        certain: List[Tuple[int, int, float]] = []
        unknown: List[Tuple[int, int]] = []
        for row in range(self.size + 2):
            for column in range(self.size + 2):
                # Around the symbol is the quiet zone.
                inside = 1 <= row <= self.size and 1 <= column <= self.size
                dark = function[row - 1][column - 1] if inside else False
                if dark is None:
                    unknown.append((row, column))
                else:
                    certain.append((row, column, 1.0 if dark == self.inverted else 0.0))
        certain = certain[::self.step_for(len(certain))]
        unknown = unknown[::self.step_for(len(unknown))]
        known = [(self.inputs(row, column), value) for row, column, value in certain]
        base = EqualizerCases(self.INPUTS)
        for inputs, value in known:
            base.add(inputs, value)
        equalizer = self.solved(base)
        right = sum((equalizer.apply(inputs) > 0.5) == (value > 0.5) for inputs, value in known)
        if right < self.MIN_KNOWN * len(known):
            raise ValueError("No symbol found")
        others = [self.inputs(row, column) for row, column in unknown]
        for _ in range(1, self.ROUNDS):
            cases = base.copy()
            for inputs in others:
                value = equalizer.apply(inputs)
                certainty = min(abs(value - 0.5) * 2, 1.0)
                cases.add(inputs, 1.0 if value > 0.5 else 0.0, certainty * certainty)
            equalizer = self.solved(cases)
        return equalizer

    @classmethod
    def step_for(cls, count: int) -> int:
        """Of so many cases, every so many are enough."""
        return max((count + cls.MAX_CASES - 1) // cls.MAX_CASES, 1)

    @classmethod
    def solved(cls, cases: EqualizerCases) -> Equalizer:
        equalizer = cases.solve(cls.RIDGE)
        if equalizer is None:
            raise ValueError("No symbol found")
        return equalizer

    # Colors

    def colors(self) -> List[List[RGB]]:
        """The color of each module as it would look in even light without
        blur: the brightest places around it have BRIGHT of the light."""
        weights, constant = self.equalizer.weights[:-1], self.equalizer.weights[-1]
        total = sum(weights)
        out = []
        for row in range(1, self.size + 1):
            line = []
            top = 2 * row + self.MARGIN - 1 - self.REACH
            for column in range(1, self.size + 1):
                low, range_ = self.levels[row][column]
                left = 2 * column + self.MARGIN - 1 - self.REACH
                near = [color for samples in self.samples[top:top + self.SIDE] for color in samples[left:left + self.SIDE]]
                color = []
                for channel in zip(*near):
                    seen = sum([weight * value for weight, value in zip(weights, channel)])
                    # As in inputs, but the other way around for the result.
                    light = low + (seen - low * total) + range_ * constant
                    color.append(int(Light.to_srgb(light / (low + range_) * self.BRIGHT) + 0.5))
                line.append((color[0], color[1], color[2]))
            out.append(line)
        return out

    def colors_like(self, known: Sequence[Sequence[Tuple[LinearRGB, float]]]) -> List[List[LinearRGB]]:
        """The color of each module such that those of known modules come as
        near as possible to what is given for them. That has a weight for
        each, 0 if nothing is known.

        Each channel is learned by itself, from the light and from the colors
        around a module. The color has less detail than the brightness in
        most images: for it, the mean of nine points is taken, in the module
        and in those around it.
        """
        size = self.size
        tints = [[tuple(value - light for value in color) for color, light in zip(samples, lights)]
                 for samples, lights in zip(self.samples, self.light)]
        cases = [(row, column) for row in range(size) for column in range(size) if known[row][column][1] > 0]
        cases = cases[::self.step_for(len(cases))]
        lights = [[self.inputs(row + 1, column + 1) for column in range(size)] for row in range(size)]
        channels: List[List[List[float]]] = []
        for channel in range(3):
            plane = [[tint[channel] for tint in line] for line in tints]
            # For each point, the sum of the nine points around it.
            sums = [[a + b + c for a, b, c in zip(*lines)] for lines in zip(plane, plane[1:], plane[2:])]
            sums = [[a + b + c for a, b, c in zip(line, line[1:], line[2:])] for line in sums]

            def inputs(row: int, column: int) -> List[float]:
                range_ = self.levels[row + 1][column + 1][1]
                # Two points before the center, and one less as the sums begin with the second point.
                top, left = 2 * row + self.MARGIN - 2, 2 * column + self.MARGIN - 2
                return lights[row][column] + [value / 9 / range_ for line in sums[top:top + 5:2] for value in line[left:left + 5:2]]

            learned = EqualizerCases(self.INPUTS + 9)
            for row, column in cases:
                color, weight = known[row][column]
                learned.add(inputs(row, column), color[channel], weight)
            equalizer = self.solved(learned)
            channels.append([[equalizer.apply(inputs(row, column)) for column in range(size)] for row in range(size)])
        return [list(zip(*lines)) for lines in zip(*channels)]
