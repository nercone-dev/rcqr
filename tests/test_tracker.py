"""Symbols that are followed through images, as from a camera."""
from typing import List, Sequence, Tuple

import pytest

from rcqr import RCQR, RCQR1Palette, RCQRTracker, Raster

WIDTH, HEIGHT = 300, 200
Code = Tuple[str, Tuple[int, int]]

def image(codes: Sequence[Code]) -> Raster:
    """An image with symbols whose quiet zones begin at these places."""
    data = bytearray(b"\xff" * (WIDTH * HEIGHT * 3))
    for text, (left, top) in codes:
        symbol = RCQR.from_text(text, RCQR1Palette.LIGHT).to_raster(3, 4)
        for y in range(symbol.height):
            to = ((top + y) * WIDTH + left) * 3
            data[to:to + symbol.width * 3] = symbol.data[y * symbol.width * 3:(y + 1) * symbol.width * 3]
    return Raster(WIDTH, HEIGHT, bytes(data))

def see(tracker: RCQRTracker, codes: Sequence[Code]) -> List[Tuple[int, str, Tuple[float, float]]]:
    """The number and the text of each symbol, and where it begins."""
    out = []
    for sight in tracker.update(image(codes)):
        assert sight.reading.location is not None
        x, y = sight.reading.location.corners()[0]
        out.append((sight.id, sight.reading.text, (x - 12, y - 12)))
    return out

def is_at(seen: Tuple[float, float], place: Tuple[int, int]) -> bool:
    return all(abs(a - b) < 1 for a, b in zip(seen, place))

def test_a_symbol_keeps_its_number_wherever_it_moves() -> None:
    tracker = RCQRTracker(RCQR)
    # Steadily, and then in leaps to where it is not expected.
    for place in [(10 + i * 9, 5 + i * 4) for i in range(8)] + [(200, 100), (0, 0), (150, 90)]:
        seen = see(tracker, [("moving", place)])
        assert [(number, text) for number, text, _ in seen] == [(0, "moving")]
        assert is_at(seen[0][2], place)

def test_new_symbols_are_found_while_others_are_followed() -> None:
    tracker = RCQRTracker(RCQR, interval=4)
    assert len(see(tracker, [("first", (10, 20))])) == 1
    # At the latest when the whole image is searched, and after those that came before it.
    for _ in range(4):
        seen = see(tracker, [("other", (150, 10)), ("first", (12, 20))])
        assert seen[0][:2] == (0, "first")
    assert seen[1][:2] == (1, "other") and is_at(seen[1][2], (150, 10))

def test_copies_are_not_mixed_up() -> None:
    tracker = RCQRTracker(RCQR)
    for i in range(7):
        # Side by side, and both moving.
        places = [(10 + i * 5, 30), (100 + i * 5, 30 + i * 3)]
        seen = {number: place for number, _, place in see(tracker, [("copy", place) for place in places])}
        assert len(seen) == 2 and all(is_at(seen[number], place) for number, place in enumerate(places))

def test_a_copy_that_left_takes_no_part_in_the_other() -> None:
    tracker = RCQRTracker(RCQR)
    # One moves over the place of the other, which is gone from the third image on. In the
    # sixth, something else is missing, for which the whole image is searched.
    for i in range(9):
        codes = [("copy", (5 + i * 15, 5))] + [("copy", (110, 5))] * (i < 2) + [("else", (150, 100))] * (i < 5)
        seen = see(tracker, codes)
        assert len(seen) == len(codes)
        assert [number for number, _, place in seen if is_at(place, codes[0][1])] == [0]

def test_copies_that_speed_up_keep_their_numbers() -> None:
    # Always far enough that the place of the image before is nearer to the other copy.
    for interval in (1, 5):
        tracker = RCQRTracker(RCQR, interval=interval)
        for left in (110, 95, 70, 30):
            places = [(left, 30), (left + 95, 30)]
            seen = {number: place for number, _, place in see(tracker, [("copy", place) for place in places])}
            assert all(is_at(seen[number], place) for number, place in enumerate(places))

def test_one_blurred_image_hides_a_symbol_only_there() -> None:
    tracker = RCQRTracker(RCQR, margin=float("inf"))
    assert len(see(tracker, [("a", (10, 20))])) == len(see(tracker, [("a", (10, 20))])) == 1
    tracker = RCQRTracker(RCQR)
    both = [("a", (10, 20)), ("b", (150, 20))]
    for i in range(8):
        assert len(see(tracker, both[:1] if i == 2 else both)) == (1 if i == 2 else 2)

def test_a_symbol_is_forgotten_after_it_was_out_of_sight_for_long() -> None:
    tracker = RCQRTracker(RCQR, patience=3)
    codes = [("gone", (50, 60))]
    for away, number in [(0, 0), (3, 0), (4, 1), (1, 1)]:
        for _ in range(away):
            assert see(tracker, []) == []
        assert see(tracker, codes)[0][0] == number
    tracker.forget()
    assert see(tracker, codes)[0][0] == 2

def test_what_is_partly_outside_is_no_failure() -> None:
    tracker = RCQRTracker(RCQR)
    assert len(see(tracker, [("edge", (195, 90))])) == 1
    assert len(see(tracker, [("edge", (210, 110))])) == 1
    # An image of another size, in which the symbol would be outside.
    assert tracker.update(Raster(30, 30, b"\xff" * 2700)) == []
    assert see(tracker, [("edge", (195, 90))])[0][0] == 0

def test_parts_show_the_same_pixels() -> None:
    whole = image([("part", (100, 90))])
    part = whole.part(90, 80, 120, 110)
    assert (part.width, part.height) == (120, 110)
    assert all(part.pixel(x, y) == whole.pixel(90 + x, 80 + y) for y in range(110) for x in range(120))
    assert RCQR.read(part).text == "part"
    for x, y, width, height in [(0, 0, 0, 1), (0, 0, 1, 0), (WIDTH, 0, 1, 1), (0, HEIGHT, 1, 1), (1, 0, WIDTH, 1), (-1, 0, 2, 1)]:
        with pytest.raises(ValueError):
            whole.part(x, y, width, height)

def test_copies_that_stay_keep_their_numbers_with_a_wide_margin() -> None:
    tracker = RCQRTracker(RCQR, margin=2.0)
    places = [(5, 40), (130, 40)]
    for _ in range(3):
        seen = see(tracker, [("copy", place) for place in places])
        assert [number for number, _, _ in seen] == [0, 1]
        assert all(is_at(place, expected) for (_, _, place), expected in zip(seen, places))
