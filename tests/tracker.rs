//! Symbols that are followed through images, as from a camera.
use rcqr::{RCQR, RCQR1Options, RCQR1Palette, RCQRTracker, RCQRTrackerOptions, Raster};

const SIDE: [usize; 2] = [420, 300];

/// An image with symbols whose quiet zones begin at these places.
fn image(codes: &[(&str, [usize; 2])]) -> Raster<'static> {
    let options = RCQR1Options { palette: RCQR1Palette::LIGHT, ..Default::default() };
    let mut data = vec![255; SIDE[0] * SIDE[1] * 3];
    for (text, [left, top]) in codes {
        let symbol = RCQR::from_text_with(text, &options).unwrap().to_raster(4, 4).unwrap();
        for y in 0..symbol.height() {
            let to = ((top + y) * SIDE[0] + left) * 3;
            let length = symbol.width() * 3;
            data[to..to + length].copy_from_slice(&symbol.data()[y * length..(y + 1) * length]);
        }
    }
    Raster::new(SIDE[0], SIDE[1], data).unwrap()
}

/// The number and the text of each symbol, and where it begins.
fn see(tracker: &mut RCQRTracker<RCQR>, codes: &[(&str, [usize; 2])]) -> Vec<(u64, String, [f64; 2])> {
    let sights = tracker.update(&image(codes)).unwrap();
    let corner = |reading: &rcqr::RCQR1Reading| reading.location().unwrap().corners().unwrap()[0];
    sights
        .iter()
        .map(|sight| (sight.id, sight.reading.text().unwrap(), corner(&sight.reading)))
        .map(|(id, text, (x, y))| (id, text, [x - 16.0, y - 16.0]))
        .collect()
}

fn is_at(seen: [f64; 2], place: [usize; 2]) -> bool {
    (seen[0] - place[0] as f64).abs() < 1.0 && (seen[1] - place[1] as f64).abs() < 1.0
}

#[test]
fn a_symbol_keeps_its_number_wherever_it_moves() {
    let mut tracker = RCQRTracker::default();
    // Steadily, and then in leaps to where it is not expected.
    let steady = (0..12).map(|i| [10 + i * 12, 20 + i * 5]);
    for place in steady.chain([[290, 170], [0, 0], [200, 150]]) {
        let seen = see(&mut tracker, &[("moving", place)]);
        assert_eq!(seen.len(), 1, "{place:?}");
        assert!(seen[0].0 == 0 && seen[0].1 == "moving" && is_at(seen[0].2, place), "{place:?} {seen:?}");
    }
}

#[test]
fn new_symbols_are_found_while_others_are_followed() {
    let options = RCQRTrackerOptions { interval: 4, ..Default::default() };
    let mut tracker = RCQRTracker::new(options);
    assert_eq!(*tracker.options(), options);
    assert_eq!(see(&mut tracker, &[("first", [20, 20])]).len(), 1);
    let both = [("other", [200, 10]), ("first", [22, 20])];
    // At the latest when the whole image is searched, and after those that came before it.
    let seen: Vec<_> = (0..4).map(|_| see(&mut tracker, &both)).collect();
    assert!(seen.iter().all(|seen| seen[0].1 == "first" && seen[0].0 == 0));
    let last = &seen[3];
    assert!(last.len() == 2 && last[1].1 == "other" && last[1].0 == 1 && is_at(last[1].2, [200, 10]));
}

#[test]
fn copies_are_not_mixed_up() {
    let mut tracker = RCQRTracker::default();
    for i in 0..12 {
        // Side by side, and both moving.
        let places = [[10 + i * 6, 30], [10 + 120 + i * 6, 30 + i * 3]];
        let seen = see(&mut tracker, &places.map(|place| ("copy", place)));
        assert_eq!(seen.len(), 2);
        for (number, place) in places.into_iter().enumerate() {
            let same = seen.iter().find(|seen| seen.0 == number as u64).unwrap();
            assert!(is_at(same.2, place), "{i} {seen:?}");
        }
    }
}

#[test]
fn a_copy_that_left_takes_no_part_in_the_other() {
    let mut tracker = RCQRTracker::default();
    // One moves over the place of the other, which is gone from the third image on. In the
    // sixth, something else is missing, for which the whole image is searched.
    for i in 0..12 {
        let mut codes = vec![("copy", [10 + i * 20, 20])];
        if i < 2 {
            codes.push(("copy", [150, 20]));
        }
        if i < 5 {
            codes.push(("else", [200, 170]));
        }
        let seen = see(&mut tracker, &codes);
        assert_eq!(seen.len(), codes.len(), "{i} {seen:?}");
        let first = seen.iter().find(|seen| is_at(seen.2, codes[0].1)).unwrap();
        assert_eq!(first.0, 0, "{i} {seen:?}");
    }
}

#[test]
fn copies_that_speed_up_keep_their_numbers() {
    // Always far enough that the place of the image before is nearer to the other copy.
    for interval in [1, 5] {
        let mut tracker = RCQRTracker::new(RCQRTrackerOptions { interval, ..Default::default() });
        for left in [170, 150, 115, 60, 0] {
            let places = [[left, 30], [left + 130, 30]];
            let seen = see(&mut tracker, &places.map(|place| ("copy", place)));
            for (number, place) in places.into_iter().enumerate() {
                assert!(seen.iter().any(|seen| seen.0 == number as u64 && is_at(seen.2, place)), "{interval} {left} {seen:?}");
            }
        }
    }
}

#[test]
fn one_blurred_image_hides_a_symbol_only_there() {
    let mut tracker = RCQRTracker::default();
    let both = [("a", [20, 20]), ("b", [200, 20])];
    for i in 0..12 {
        let seen = see(&mut tracker, if i == 2 || i == 7 { &both[..1] } else { &both });
        assert_eq!(seen.len(), if i == 2 || i == 7 { 1 } else { 2 }, "{i}");
    }
}

#[test]
fn images_can_own_their_pixels() {
    let pixels = image(&[("own", [100, 90])]);
    let owned: Raster<'static> = {
        let data = pixels.data().to_vec();
        let borrowed = Raster::from_pixels(SIDE[0], SIDE[1], SIDE[0] * 3, rcqr::helpers::PixelFormat::RGB, &data).unwrap();
        borrowed.part(90, 80, 150, 140).unwrap().into_owned()
    };
    assert_eq!(owned, pixels.part(90, 80, 150, 140).unwrap());
}

#[test]
fn a_symbol_is_forgotten_after_it_was_out_of_sight_for_long() {
    let options = RCQRTrackerOptions { patience: 3, ..Default::default() };
    let mut tracker = RCQRTracker::new(options);
    let place = [50, 60];
    for (away, id) in [(0, 0), (3, 0), (4, 1), (1, 1)] {
        for _ in 0..away {
            assert!(see(&mut tracker, &[]).is_empty());
        }
        assert_eq!(see(&mut tracker, &[("gone", place)])[0].0, id, "{away}");
    }
    tracker.forget();
    assert_eq!(see(&mut tracker, &[("gone", place)])[0].0, 2);
}

#[test]
fn what_is_partly_outside_is_no_failure() {
    let mut tracker = RCQRTracker::default();
    assert_eq!(see(&mut tracker, &[("edge", [280, 160])]).len(), 1);
    assert_eq!(see(&mut tracker, &[("edge", [300, 180])]).len(), 1);
    // An image of another size, in which the symbol would be outside.
    let small = Raster::new(30, 30, vec![255; 2700]).unwrap();
    assert!(tracker.update(&small).unwrap().is_empty());
    assert_eq!(see(&mut tracker, &[("edge", [280, 160])])[0].0, 0);
}

#[test]
fn parts_show_the_same_pixels() {
    let whole = image(&[("part", [100, 90])]);
    let part = whole.part(90, 80, 150, 140).unwrap();
    assert_eq!((part.width(), part.height()), (150, 140));
    assert!((0..140).all(|y| (0..150).all(|x| part.pixel(x, y) == whole.pixel(90 + x, 80 + y))));
    let copy = Raster::new(150, 140, (0..140).flat_map(|y| (0..150).map(move |x| (x, y))).flat_map(|(x, y)| whole.pixel(90 + x, 80 + y)).collect()).unwrap();
    assert_eq!(part, copy);
    assert_eq!(part.to_luma().unwrap(), copy.to_luma().unwrap());
    assert_eq!(part.part(10, 10, 140, 130).unwrap(), whole.part(100, 90, 140, 130).unwrap());
    let reading = RCQR::read(&part).unwrap();
    assert_eq!(reading.text().unwrap(), "part");
    for [x, y, width, height] in [[0, 0, 0, 1], [0, 0, 1, 0], [420, 0, 1, 1], [0, 300, 1, 1], [1, 0, 420, 1], [usize::MAX, 0, 2, 1]] {
        assert!(whole.part(x, y, width, height).is_err());
    }
}

#[test]
fn copies_that_stay_keep_their_numbers_with_a_wide_margin() {
    let mut tracker = RCQRTracker::<RCQR>::new(RCQRTrackerOptions { margin: 2.0, ..Default::default() });
    let places = [[10, 50], [160, 50]];
    for _ in 0..4 {
        let seen = see(&mut tracker, &places.map(|place| ("copy", place)));
        assert_eq!(seen.iter().map(|(id, _, _)| *id).collect::<Vec<_>>(), [0, 1]);
        assert!(seen.iter().zip(places).all(|(seen, place)| is_at(seen.2, place)), "{seen:?}");
    }
}
