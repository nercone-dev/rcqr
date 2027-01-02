from __future__ import annotations

import math
from typing import Generic, List, Optional, Sequence, Tuple, Type, TypeVar, cast

from ..helpers import Raster
from ..helpers.homography import Point
from .base import RCQRBase, RCQRReading

Reading = TypeVar("Reading", bound=RCQRReading)

class RCQRSight(Generic[Reading]):
    """A symbol that an RCQRTracker saw in an image. The id is the same for
    the same symbol in each image, and larger for one that came later."""

    __slots__ = ("id", "reading")

    def __init__(self, id: int, reading: Reading) -> None:
        self.id: int = id
        self.reading: Reading = reading

class RCQRArea:
    """The upright rectangle around a symbol in an image. Raises ValueError if
    the reading has no place in the image."""

    __slots__ = ("low", "high")

    def __init__(self, reading: RCQRReading) -> None:
        if reading.location is None:
            raise ValueError("the reading has no place")
        xs, ys = zip(*reading.location.corners())
        self.low: Point = (min(xs), min(ys))
        self.high: Point = (max(xs), max(ys))

    def side(self) -> float:
        return max(self.high[0] - self.low[0], self.high[1] - self.low[1])

    def way_to(self, other: RCQRArea) -> Point:
        """The way from the center of this one to that of another."""
        x, y = ((c + d - a - b) / 2 for a, b, c, d in zip(self.low, self.high, other.low, other.high))
        return x, y

    def distance(self, other: RCQRArea) -> float:
        return math.hypot(*self.way_to(other))

    def pixels(self, motion: Point, margin: float, raster: Raster) -> Optional[Tuple[int, int, int, int]]:
        """The whole pixels that this area covers after it has moved, with so
        much around it, as x, y, width and height; None if they are all
        outside the image."""
        left, top = (int(max(0.0, low + way - margin)) for low, way in zip(self.low, motion))
        right, bottom = (math.ceil(min(float(size), high + way + margin))
                         for high, way, size in zip(self.high, motion, (raster.width, raster.height)))
        return (left, top, right - left, bottom - top) if left < right and top < bottom else None

class RCQRTrack:
    """A symbol that is followed from image to image: how far it moved from
    one to the next, and the images since it was seen last."""

    __slots__ = ("id", "data", "area", "motion", "missed")

    def __init__(self, id: int, data: bytes, area: RCQRArea) -> None:
        self.id: int = id
        self.data: bytes = data
        self.area: RCQRArea = area
        self.motion: Point = (0.0, 0.0)
        self.missed: int = 0

class RCQRTracker(Generic[Reading]):
    """Follows the symbols in images that come one after another, as from a
    camera.

    The whole image is only searched from time to time. In between, each
    symbol is read where it is expected, which takes a fraction of the time.

    As long as symbols are in sight, the whole image is searched for others
    once in `interval` images. A symbol that was not seen in more than
    `patience` images one after another is forgotten; if it comes back, it is a
    new one. It is looked for up to `margin` lengths of its longer side around
    the place where it is expected.
    """

    __slots__ = ("version", "interval", "patience", "margin", "_tracks", "_next", "_age")

    def __init__(self, version: Type[RCQRBase], interval: int = 5, patience: int = 30, margin: float = 0.3) -> None:
        self.version: Type[RCQRBase] = version
        self.interval: int = interval
        self.patience: int = patience
        self.margin: float = margin
        self._tracks: List[RCQRTrack] = []
        self._next: int = 0
        self._age: int = 0

    def forget(self) -> None:
        """Forgets all symbols. Those in the next image are new ones."""
        self._tracks = []

    def update(self, raster: Raster) -> List[RCQRSight[Reading]]:
        """The symbols in the next image, those that came first before the others."""
        # By the number of the track.
        seen: List[Optional[Tuple[RCQRArea, Reading]]] = [None] * len(self._tracks)
        self._age += 1
        whole = self._age >= self.interval or all(track.missed > 0 for track in self._tracks)
        if not whole:
            # Those that were lost a moment ago may only have been blurred. They come last, as a
            # copy can have taken their place.
            for number, track in sorted(enumerate(self._tracks), key=lambda item: item[1].missed > 0):
                if track.missed == 0 or track.missed < self.interval:
                    seen[number] = self._follow(track, raster, seen)
                    # It went farther than expected, or is out of sight.
                    whole = whole or (seen[number] is None and track.missed == 0)
        if whole:
            self._age = 0
            self._search(raster, seen)
        sights = []
        for track, found in zip(self._tracks, seen):
            if found is None:
                # Nobody knows where it goes from here.
                track.motion = (0.0, 0.0)
                track.missed += 1
                continue
            track.motion = track.area.way_to(found[0]) if track.missed == 0 else (0.0, 0.0)
            track.area, track.missed = found[0], 0
            sights.append(RCQRSight(track.id, found[1]))
        self._tracks = [track for track in self._tracks if track.missed <= self.patience]
        return sights

    def _follow(self, track: RCQRTrack, raster: Raster,
                seen: Sequence[Optional[Tuple[RCQRArea, Reading]]]) -> Optional[Tuple[RCQRArea, Reading]]:
        """Reads a symbol where it is expected. `seen` has the others that were read already."""
        pixels = track.area.pixels(track.motion, track.area.side() * self.margin, raster)
        if pixels is None:
            return None
        x, y, width, height = pixels
        part = raster.part(x, y, width, height)

        def distance(found: Tuple[RCQRArea, Reading]) -> float:
            dx, dy = track.area.way_to(found[0])
            return math.hypot(dx - track.motion[0], dy - track.motion[1])

        def matching(readings: Sequence[RCQRReading]) -> Optional[Tuple[RCQRArea, Reading]]:
            """Of copies, the nearest to the expected place."""
            found = []
            for reading in readings:
                reading = reading.moved(x, y)
                try:
                    area = RCQRArea(reading)
                except ValueError:
                    continue
                # A copy beside it has the same data, but is another one.
                is_other = any(other is not None and other[0].distance(area) < other[0].side() / 2 for other in seen)
                if reading.code.data == track.data and not is_other:
                    found.append((area, cast(Reading, reading)))
            return min(found, key=distance, default=None)

        try:
            first = self.version.read(part)
        except ValueError:
            return None
        found = matching([first])
        if found is not None and distance(found) < found[0].side() / 2:
            return found
        # Another symbol reaches into the part.
        return matching(self.version.read_all(part))

    def _search(self, raster: Raster, seen: List[Optional[Tuple[RCQRArea, Reading]]]) -> None:
        """Searches the whole image, for symbols that are followed and for new ones."""
        readings = []
        for reading in self.version.read_all(raster):
            try:
                readings.append((RCQRArea(reading), cast(Reading, reading)))
            except ValueError:
                continue
        # Of copies, those nearest to each other are the same. Where one was read in this very
        # image counts first, then where it is expected, and last where a lost one was.
        pairs = []
        for number, track in enumerate(self._tracks):
            found = seen[number]
            order = 0 if found is not None else 1 if track.missed == 0 else 2
            start, motion = (track.area, track.motion) if found is None else (found[0], (0.0, 0.0))
            for place, (area, reading) in enumerate(readings):
                if reading.code.data == track.data:
                    x, y = start.way_to(area)
                    pairs.append((order, math.hypot(x - motion[0], y - motion[1]), number, place))
        pairs.sort()
        known, taken = set(), set()
        for _, _, number, place in pairs:
            if number not in known and place not in taken:
                known.add(number)
                taken.add(place)
                seen[number] = readings[place]
        for place, new in enumerate(readings):
            if place not in taken:
                self._tracks.append(RCQRTrack(self._next, new[1].code.data, new[0]))
                self._next += 1
                seen.append(new)
