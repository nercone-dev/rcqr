from __future__ import annotations

import math
from typing import Generic, List, Optional, Sequence, Tuple, Type, TypeVar, cast

from ..helpers import Burst, QRView, Raster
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

    __slots__ = ("id", "data", "size", "area", "motion", "missed")

    def __init__(self, id: int, data: bytes, size: int, area: RCQRArea) -> None:
        self.id: int = id
        self.data: bytes = data
        # The size in modules.
        self.size: int = size
        self.area: RCQRArea = area
        self.motion: Point = (0.0, 0.0)
        self.missed: int = 0

    def views(self) -> List[QRView]:
        """The views that can show it. With large modules, those that take long are not among them."""
        # Turned by 45 degrees, a symbol looks larger by a factor of 1.41.
        module = self.area.side() / (1.5 * self.size)
        return [view for view in QRView.ALL if view.suits(module)]

class RCQRTracker(Generic[Reading]):
    """Follows the symbols in images that come one after another, as from a
    camera.

    The whole image is only searched from time to time. In between, each
    symbol is read where it is expected, which takes a fraction of the time.
    To look for symbols that are hard to see takes longer than to search the
    pixels as they are, so each search of a whole image uses another one of the
    views of QRView.ALL.

    As long as symbols are in sight, the whole image is searched for others
    once in `interval` images. A symbol that was not seen in more than
    `patience` images one after another is forgotten; if it comes back, it is a
    new one. It is looked for up to `margin` lengths of its longer side around
    the place where it is expected.

    While no symbol is in sight, `burst` images are added up to one with less
    noise, in which symbols are looked for, too. That finds them in the dark.
    0 and 1 stand for none.
    """

    __slots__ = ("version", "interval", "patience", "margin", "_tracks", "_next", "burst", "_age", "_view", "_burst")

    def __init__(self, version: Type[RCQRBase], interval: int = 5, patience: int = 30, margin: float = 0.3,
                 burst: int = 8) -> None:
        self.version: Type[RCQRBase] = version
        self.interval: int = interval
        self.patience: int = patience
        self.margin: float = margin
        self.burst: int = burst
        self._tracks: List[RCQRTrack] = []
        self._next: int = 0
        self._age: int = 0
        # The number of the view in which the whole image is searched next.
        self._view: int = 0
        # The images since a symbol was in sight, up to as many as are added up.
        self._burst: Optional[Burst] = None

    def forget(self) -> None:
        """Forgets all symbols. Those in the next image are new ones."""
        self._tracks = []
        self._burst = None

    def update(self, raster: Raster) -> List[RCQRSight[Reading]]:
        """The symbols in the next image, those that came first before the others."""
        # By the number of the track.
        seen: List[Optional[Tuple[RCQRArea, Reading]]] = [None] * len(self._tracks)
        self._age += 1
        whole = self._age >= self.interval or all(track.missed > 0 for track in self._tracks)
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
            self._view = (self._view + 1) % len(QRView.ALL)
        if any(found is not None for found in seen):
            self._burst = None
        else:
            self._gather(raster, seen)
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
        views = track.views()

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
            first = self.version.read_in(part, views)
        except ValueError:
            return None
        found = matching([first])
        if found is not None and distance(found) < found[0].side() / 2:
            return found
        # Another symbol reaches into the part.
        return matching(self.version.read_all_in(part, views))

    def _search(self, raster: Raster, seen: List[Optional[Tuple[RCQRArea, Reading]]]) -> None:
        """Searches the whole image, for symbols that are followed and for new ones."""
        self._assign(self.version.read_all_in(raster, QRView.ALL[self._view:self._view + 1]), seen)

    def _gather(self, raster: Raster, seen: List[Optional[Tuple[RCQRArea, Reading]]]) -> None:
        """Adds the image to those before it, and looks for symbols in all of
        them together once there are enough."""
        if self.burst < 2:
            return
        try:
            if self._burst is None or not self._burst.add(raster):
                self._burst = Burst(raster)
        except ValueError:
            # Too small an image.
            self._burst = None
            return
        if self._burst.count < self.burst:
            return
        burst, self._burst = self._burst, None
        # Small modules are lost in the dark, and the view for them takes longer than the others together.
        readings = self.version.read_all_in(burst.image(), QRView.ALL[:-1])
        self._assign([reading.moved(*burst.shift) for reading in readings], seen)

    def _assign(self, found: Sequence[RCQRReading], seen: List[Optional[Tuple[RCQRArea, Reading]]]) -> None:
        """Finds out which of the symbols that were read are followed already. The others are new."""
        readings = []
        for reading in found:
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
                    distance = math.hypot(x - motion[0], y - motion[1])
                    # One that was read in this image cannot be somewhere else, too.
                    if order > 0 or distance < start.side() / 2:
                        pairs.append((order, distance, number, place))
        pairs.sort()
        known, taken = set(), set()
        for _, _, number, place in pairs:
            if number not in known and place not in taken:
                known.add(number)
                taken.add(place)
                seen[number] = readings[place]
        for place, new in enumerate(readings):
            if place not in taken:
                self._tracks.append(RCQRTrack(self._next, new[1].code.data, new[1].code.size, new[0]))
                self._next += 1
                seen.append(new)
