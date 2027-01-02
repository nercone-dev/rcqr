//! Images as a camera takes them: blurred by the lens, with little light, noise and small modules.
//!
//! What an image shows follows from optics alone: light adds up, the values in the image are on the
//! curve of sRGB (IEC 61966-2-1), and the noise of light grows with its square root.
use rcqr::helpers::{Burst, Equalizer, EqualizerCases, Grid, Light, Luma, QRView, QRViews};
use rcqr::{QRCode, QRErrorCorrection, RCQR, RCQR1Options, RCQR1Palette, RCQR1Reading, RCQRTracker, RCQRTrackerOptions, Raster};

const SIDE: usize = 240;
const TEXT: &str = "https://example.com/far";

/// How a picture is taken. Lengths are in pixels.
#[derive(Clone, Copy)]
struct Camera {
    module: f64,
    blur: f64,
    /// The light that reaches the camera from something white, where 1 is the most that an image can show.
    light: f64,
    /// What is left of it on the other side of the symbol.
    far_light: f64,
    /// The noise of full light.
    noise: f64,
    /// Whether a lamp shines into the camera.
    lamp: bool,
    /// Where the symbol is.
    center: (f64, f64),
    /// Another number gives other noise.
    frame: u32,
}

impl Default for Camera {
    fn default() -> Camera {
        Camera { module: 4.0, blur: 0.5, light: 0.8, far_light: 1.0, noise: 0.002, lamp: false, center: (120.0, 120.0), frame: 1 }
    }
}

/// Numbers that look random, and are the same in each run.
struct Numbers(u32);

impl Numbers {
    /// From 0 up to 1.
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        f64::from(self.0 >> 8) / f64::from(1 << 24)
    }

    /// Of a normal distribution.
    fn normal(&mut self) -> f64 {
        (0..12).map(|_| self.next()).sum::<f64>() - 6.0
    }
}

impl Camera {
    /// The picture of a print, slightly turned, on a card in the color of its background, and that on something gray.
    fn take(&self, print: &Print) -> Raster<'static> {
        let size = print.code.size() as f64;
        let linear = |color: [u8; 3]| color.map(|value| Light::of_srgb(f64::from(value)));
        let (sin, cos) = 0.3f64.sin_cos();
        let mut light = vec![[0.0; 3]; SIDE * SIDE];
        for (i, pixel) in light.iter_mut().enumerate() {
            for part in 0..16 {
                let x = (i % SIDE) as f64 + (f64::from(part % 4) + 0.5) / 4.0 - self.center.0;
                let y = (i / SIDE) as f64 + (f64::from(part / 4) + 0.5) / 4.0 - self.center.1;
                let (u, v) = ((cos * x + sin * y) / self.module + size / 2.0, (cos * y - sin * x) / self.module + size / 2.0);
                let within = |margin: f64| (-margin..size + margin).contains(&u) && (-margin..size + margin).contains(&v);
                let color = match (within(0.0), within(4.0)) {
                    (true, _) => linear(print.colors[(v as usize, u as usize)]),
                    (_, true) => linear(print.background),
                    _ => [0.2; 3],
                };
                let way = (x / (size * self.module) + 0.5).clamp(0.0, 1.0);
                let strength = self.light * (1.0 + (self.far_light - 1.0) * way) / 16.0;
                for (sum, value) in pixel.iter_mut().zip(color) {
                    *sum += value * strength;
                }
            }
            if self.lamp && i % SIDE < 24 && i / SIDE < 24 {
                *pixel = [1.0; 3];
            }
        }
        for step in [1, SIDE] {
            light = self.blurred(&light, step);
        }
        let mut numbers = Numbers(self.frame);
        let values = light.as_flattened().iter().map(|&value| {
            let value = value + numbers.normal() * self.noise * (value + 0.01).sqrt();
            Light::to_srgb(value).round() as u8
        });
        Raster::new(SIDE, SIDE, values.collect()).unwrap()
    }

    /// Blurred along rows (a step of 1) or columns.
    fn blurred(&self, light: &[[f64; 3]], step: usize) -> Vec<[f64; 3]> {
        let reach = (self.blur * 3.0).ceil() as isize;
        let weights: Vec<f64> = (-reach..=reach).map(|i| (-((i * i) as f64) / (2.0 * self.blur * self.blur)).exp()).collect();
        let total: f64 = weights.iter().sum();
        (0..light.len())
            .map(|i| {
                let place = (i / step % SIDE) as isize;
                let mut out = [0.0; 3];
                for (offset, weight) in (-reach..=reach).zip(&weights) {
                    let other = (place + offset).clamp(0, SIDE as isize - 1);
                    for (sum, value) in out.iter_mut().zip(light[i.wrapping_add_signed((other - place) * step as isize)]) {
                        *sum += value * weight / total;
                    }
                }
                out
            })
            .collect()
    }
}

/// What the camera looks at.
struct Print {
    code: QRCode,
    colors: Grid<[u8; 3]>,
    background: [u8; 3],
}

impl Print {
    /// An ordinary QR code, in black on white.
    fn plain() -> Print {
        let code = Print::layered(RCQR1Palette::LIGHT).code;
        let colors = Grid::from_fn(code.size(), |row, column| if code.modules()[(row, column)] { [0; 3] } else { [255; 3] });
        Print { code, colors, background: [255; 3] }
    }

    fn layered(palette: RCQR1Palette) -> Print {
        let symbol = RCQR::from_text_with(TEXT, &RCQR1Options { palette, ..Default::default() }).unwrap();
        Print { code: symbol.code().clone(), colors: symbol.colors().unwrap(), background: palette.background() }
    }

    /// One of each kind.
    fn all() -> [Print; 3] {
        [Print::plain(), Print::layered(RCQR1Palette::DARK), Print::layered(RCQR1Palette::LIGHT)]
    }
}

/// Reads the symbol in the picture, and checks that it is the right one and in its place.
fn read(camera: &Camera, print: &Print) -> RCQR1Reading {
    let reading = RCQR::read(&camera.take(print)).unwrap();
    check(camera, print, &reading);
    reading
}

fn check(camera: &Camera, print: &Print, reading: &RCQR1Reading) {
    assert_eq!(*reading.code(), print.code);
    let half = print.code.size() as f64 * camera.module / 2.0;
    let (sin, cos) = 0.3f64.sin_cos();
    let corners = reading.location().unwrap().corners().unwrap();
    for ((x, y), (u, v)) in corners.into_iter().zip([(-half, -half), (half, -half), (-half, half), (half, half)]) {
        let expected = (camera.center.0 + cos * u - sin * v, camera.center.1 + sin * u + cos * v);
        assert!((x - expected.0).hypot(y - expected.1) < camera.module, "{x} {y} {expected:?}");
    }
}

#[test]
fn small_modules_behind_a_lens_are_read() {
    for (module, blur) in [(2.5, 1.1), (2.0, 0.9), (1.7, 0.8)] {
        for print in Print::all() {
            read(&Camera { module, blur, ..Default::default() }, &print);
        }
    }
}

#[test]
fn blurred_symbols_are_read() {
    // The lens spreads the light of a module over its neighbors.
    for (module, blur) in [(3.0, 1.5), (6.0, 3.0)] {
        for print in Print::all() {
            read(&Camera { module, blur, ..Default::default() }, &print);
        }
    }
}

#[test]
fn symbols_with_hardly_any_light_are_read() {
    // In the image, white is at about 30 of 255, and its noise at a third to a half of that.
    for (module, light, noise) in [(6.0, 0.012, 0.045), (8.0, 0.01, 0.06)] {
        for print in Print::all() {
            read(&Camera { module, light, noise, ..Default::default() }, &print);
        }
    }
}

#[test]
fn light_may_be_uneven() {
    for print in Print::all() {
        read(&Camera { far_light: 0.15, blur: 1.7, ..Default::default() }, &print);
        read(&Camera { far_light: 0.08, blur: 0.9, noise: 0.02, ..Default::default() }, &print);
        // The lamp is a hundred times as bright as the card.
        read(&Camera { light: 0.01, noise: 0.03, lamp: true, ..Default::default() }, &print);
    }
}

#[test]
fn layers_are_read_in_bad_pictures() {
    for palette in [RCQR1Palette::DARK, RCQR1Palette::LIGHT] {
        let print = Print::layered(palette);
        assert!(read(&Camera { module: 6.0, blur: 3.0, ..Default::default() }, &print).layered());
        assert!(read(&Camera { module: 2.0, blur: 0.9, ..Default::default() }, &print).layered());
        assert!(read(&Camera { module: 6.0, light: 0.012, noise: 0.045, ..Default::default() }, &print).layered());
    }
}

#[test]
fn views_can_be_chosen() {
    let camera = Camera { module: 1.7, blur: 0.8, ..Default::default() };
    let print = Print::plain();
    let image = camera.take(&print);
    assert!(RCQR::read_in(&image, &[]).is_err());
    assert!(RCQR::read_all_in(&image, &[]).unwrap().is_empty());
    let sharp = [QRView { halvings: 0, sharp: true }];
    check(&camera, &print, &RCQR::read_in(&image, &sharp).unwrap());
    // Each symbol appears once, in however many views it is seen.
    let all = RCQR::read_all(&image).unwrap();
    assert_eq!(all.len(), 1);
    check(&camera, &print, &all[0]);
}

#[test]
fn nothing_is_read_where_nothing_is() {
    for light in [0.005, 0.05, 0.5] {
        let mut numbers = Numbers(7);
        let values = (0..SIDE * SIDE * 3).map(|_| Light::to_srgb(light * (1.0 + numbers.normal() / 2.0)).round() as u8);
        assert!(RCQR::read_all(&Raster::new(SIDE, SIDE, values.collect()).unwrap()).unwrap().is_empty());
    }
    // Images in which no symbol has room are no failure.
    for (width, height) in [(1, 1), (1, 300), (20, 20), (21, 21), (43, 43), (300, 21)] {
        assert!(RCQR::read_all(&Raster::new(width, height, vec![90; width * height * 3]).unwrap()).unwrap().is_empty());
    }
}

#[test]
fn black_areas_are_no_failure() {
    // Where something black lies on a symbol there is no light at all. What is gone may be too much.
    let options = RCQR1Options { error_correction: QRErrorCorrection::L, version: Some(7), ..Default::default() };
    let symbol = RCQR::from_text_with(&"x".repeat(140), &options).unwrap();
    let colors = symbol.colors().unwrap();
    for (side, first) in [16, 18, 20].into_iter().flat_map(|side| [13, 14, 15].map(|first| (side, first))) {
        let black = first..first + side;
        let covered = Grid::from_fn(symbol.size(), |row, column| if black.contains(&row) && black.contains(&column) { [0; 3] } else { colors[(row, column)] });
        let image = Raster::from_grid(&covered, 3, 12, symbol.palette().background()).unwrap();
        assert!(RCQR::read_all(&image).unwrap().iter().all(|reading| reading.code() == symbol.code()));
    }
}

#[test]
fn a_copy_does_not_take_the_place_of_one_that_is_hard_to_see() {
    // Two codes say the same. The one that is easy to see comes later, and elsewhere.
    let print = Print::plain();
    let small = Camera { module: 1.7, blur: 0.8, ..Default::default() }.take(&print);
    let large = Camera::default().take(&print);
    let beside = |other: &dyn Fn(usize) -> Vec<u8>| {
        let rows = (0..SIDE).flat_map(|y| [small.data()[y * SIDE * 3..(y + 1) * SIDE * 3].to_vec(), other(y)].concat());
        Raster::new(SIDE * 2, SIDE, rows.collect()).unwrap()
    };
    let alone = beside(&|_| vec![124; SIDE * 3]);
    let both = beside(&|y| large.data()[y * SIDE * 3..(y + 1) * SIDE * 3].to_vec());
    let mut tracker = RCQRTracker::<RCQR>::default();
    let found = (0..QRView::ALL.len()).map(|_| tracker.update(&alone).unwrap().len()).last();
    assert_eq!(found, Some(1));
    let mut places = Vec::new();
    for _ in 0..2 * tracker.options().interval {
        let sights = tracker.update(&both).unwrap();
        places = sights.iter().map(|sight| (sight.id, sight.reading.location().unwrap().corners().unwrap()[0].0 > SIDE as f64)).collect();
        assert_eq!(places[0], (0, false));
    }
    assert_eq!(places, [(0, false), (1, true)]);
}

#[test]
fn symbols_that_are_hard_to_see_are_followed() {
    let print = Print::plain();
    let mut tracker = RCQRTracker::<RCQR>::default();
    let take = |step: usize| Camera { module: 1.7, blur: 0.8, center: (100.0 + 3.0 * step as f64, 120.0), ..Default::default() };
    // Each image is searched in another view. It is found once all had their turn, and stays from then on.
    let mut seen = Vec::new();
    for step in 0..QRView::ALL.len() + 12 {
        let sights = tracker.update(&take(step).take(&print)).unwrap();
        assert!(sights.len() <= 1);
        for sight in &sights {
            assert_eq!(sight.id, 0);
            check(&take(step), &print, &sight.reading);
        }
        seen.push(sights.len());
    }
    let first = seen.iter().position(|&count| count == 1).unwrap();
    assert!(first < QRView::ALL.len());
    assert!(seen[first..].iter().all(|&count| count == 1), "{seen:?}");
}

/// Frames of a symbol that is too dark for each of them, taken by a hand that shakes.
fn dark_frames(print: &Print) -> Vec<(Camera, Raster<'static>)> {
    let places = [(0.0, 0.0), (5.0, -3.0), (9.0, 2.0), (4.0, 7.0), (-2.0, 9.0), (-6.0, 4.0), (-9.0, -1.0), (-4.0, -6.0)];
    (1..)
        .zip(places.into_iter().cycle().take(16))
        .map(|(frame, (x, y))| {
            let camera = Camera { module: 5.0, light: 0.01, noise: 0.11, center: (120.0 + x, 120.0 + y), frame, ..Default::default() };
            (camera, camera.take(print))
        })
        .collect()
}

#[test]
fn frames_in_the_dark_are_added_up() {
    for print in Print::all() {
        let frames = dark_frames(&print);
        let mut tracker = RCQRTracker::<RCQR>::default();
        let mut count = 0;
        for (camera, image) in &frames {
            for sight in tracker.update(image).unwrap() {
                assert_eq!(sight.id, 0);
                check(camera, &print, &sight.reading);
                count += 1;
            }
        }
        // The noise of eight images together is a third of that of one.
        assert!(count >= 2);
    }
}

#[test]
fn bursts_follow_the_hand() {
    let print = Print::plain();
    let frames = dark_frames(&print);
    let mut burst = Burst::new(&frames[0].1).unwrap();
    for (camera, image) in &frames[1..] {
        assert!(burst.add(image).unwrap());
        let (x, y) = burst.shift();
        let (right, down) = (camera.center.0 - frames[0].0.center.0, camera.center.1 - frames[0].0.center.1);
        assert!((f64::from(x) - right).abs() <= 2.0 && (f64::from(y) - down).abs() <= 2.0, "{x} {y} instead of {right} {down}");
    }
    assert_eq!(burst.count(), frames.len());
    // The same image as often as one likes is that image.
    let bright = Camera::default().take(&print);
    let mut same = Burst::new(&bright).unwrap();
    assert!(same.add(&bright).unwrap() && same.shift() == (0, 0));
    assert!(same.image().unwrap().data().iter().zip(bright.data()).all(|(a, b)| a.abs_diff(*b) <= 4));
    // One of another size is none of these, and where there is nothing to see, nothing moves.
    assert!(!same.add(&Raster::new(200, 240, vec![0; 200 * 240 * 3]).unwrap()).unwrap());
    let even = Raster::new(100, 80, vec![9; 100 * 80 * 3]).unwrap();
    let mut burst = Burst::new(&even).unwrap();
    while burst.count() < Burst::MAX_COUNT {
        assert!(burst.add(&even).unwrap() && burst.shift() == (0, 0));
    }
    assert!(!burst.add(&even).unwrap());
    assert!(Burst::new(&Raster::new(63, 400, vec![9; 63 * 400 * 3]).unwrap()).is_err());
}

#[test]
fn bursts_show_no_symbol_where_there_is_none() {
    let mut tracker = RCQRTracker::<RCQR>::new(RCQRTrackerOptions { burst: 3, ..Default::default() });
    for (width, height) in [(1, 1), (30, 200), (64, 64), (150, 100)] {
        let mut numbers = Numbers(11);
        for _ in 0..9 {
            let data = (0..width * height * 3).map(|_| (numbers.next() * 60.0) as u8).collect();
            assert!(tracker.update(&Raster::new(width, height, data).unwrap()).unwrap().is_empty());
        }
    }
}

#[test]
fn light_follows_the_curve_of_srgb() {
    // IEC 61966-2-1: linear up to 0.04045, then a power of 2.4.
    assert!((Light::of_srgb(10.0) - 10.0 / 255.0 / 12.92).abs() < 1e-12);
    assert!((Light::of_srgb(188.0) - 0.502_886).abs() < 1e-6);
    assert_eq!((Light::of_srgb(0.0), Light::of_srgb(255.0)), (0.0, 1.0));
    for value in 0..=255u8 {
        assert_eq!(Light::to_srgb(Light::of_srgb(f64::from(value))).round() as u8, value);
    }
    assert_eq!((Light::to_srgb(-1.0), Light::to_srgb(2.0).round()), (0.0, 255.0));
}

#[test]
fn light_adds_up_when_an_image_is_made_smaller() {
    // Black and white in turn give half of the light, and not half of the sRGB value. The last column is left out.
    let data = (0..35).map(|i| if i % 7 % 2 == 0 { 255 } else { 0 }).collect();
    let half = Light::from_luma(&Luma::new(7, 5, data)).unwrap().halved().unwrap();
    assert_eq!((half.width(), half.height()), (3, 2));
    assert!(half.data().unwrap().iter().all(|&light| light.abs_diff(32768) <= 1));
    assert!(Light::from_luma(&Luma::new(1, 9, vec![0; 9])).unwrap().halved().is_err());
}

#[test]
fn even_areas_stay_even() {
    for (width, height) in [(1, 1), (2, 3), (16, 17), (33, 40)] {
        let light = Light::from_luma(&Luma::new(width, height, vec![100; width * height])).unwrap();
        let soft = light.softened().unwrap();
        assert_eq!(soft.data().unwrap(), light.data().unwrap());
        assert_eq!(light.sharpened(&soft).unwrap().data().unwrap(), light.data().unwrap());
        assert!(light.evened(&soft).unwrap().data().iter().all(|&value| value == 0));
        let large = Luma::new(width, height, vec![100; width * height]).doubled().unwrap();
        assert_eq!((large.width(), large.height()), (width * 2, height * 2));
        assert!(large.data().iter().all(|&value| value == 100));
    }
}

#[test]
fn contrast_becomes_the_same_everywhere() {
    // Stripes of 4 pixels, a hundred times as bright on one side as on the other.
    let light = |x: usize| 0.9 * 100f64.powf(-(x as f64) / 199.0) * if x / 4 % 2 == 0 { 1.0 } else { 0.2 };
    let data = (0..200 * 40).map(|i| Light::to_srgb(light(i % 200)).round() as u8).collect();
    let image = Light::from_luma(&Luma::new(200, 40, data)).unwrap();
    let even = image.evened(&image).unwrap();
    for x in 0..200 {
        let (value, is_bright) = (even.row(20)[x], x / 4 % 2 == 0);
        assert!(if is_bright { value > 128 } else { value < 128 }, "{x} {value}");
    }
}

#[test]
fn doubled_images_lie_on_the_curve() {
    // Any way of interpolating that is worth its name keeps a slope.
    let data = (0..30 * 20).map(|i| (i % 30 * 4 + i / 30 * 3) as u8).collect();
    let large = Luma::new(30, 20, data).doubled().unwrap();
    for (y, x) in (6..34).flat_map(|y| (6..54).map(move |x| (y, x))) {
        let expected = (x as f64 / 2.0 - 0.25) * 4.0 + (y as f64 / 2.0 - 0.25) * 3.0;
        assert!((f64::from(large.row(y)[x]) - expected).abs() <= 1.0);
    }
}

#[test]
fn views_have_the_size_that_they_say() {
    let mut views = QRViews::new(Luma::new(100, 90, (0..9000).map(|i| (i % 251) as u8).collect()));
    for view in QRView::ALL {
        let look = views.look(view).unwrap().unwrap();
        assert!((look.width() as f64 * view.scale() - 100.0).abs() < 4.0 && (look.height() as f64 * view.scale() - 90.0).abs() < 4.0);
    }
    assert!(views.look(QRView { halvings: 3, sharp: false }).unwrap().is_none());
    // There is a view for modules of any size, and fewer for larger ones.
    let counts = [1.0, 3.0, 8.0, 20.0, 1000.0].map(|module| QRView::ALL.iter().filter(|view| view.suits(module)).count());
    assert!(counts[0] == QRView::ALL.len() && counts.is_sorted_by(|a, b| a >= b) && counts[4] > 0);
    assert!(views.look(QRView { halvings: u32::MAX, sharp: true }).unwrap().is_none());
}

#[test]
fn equalizers_undo_a_mixture() {
    // Each input is what two neighbors make together; the first source is 1.5 a - 0.5 b.
    let mut numbers = Numbers(3);
    let (mut first, mut second) = (EqualizerCases::new(3), EqualizerCases::new(3));
    for _ in 0..50 {
        let (x, y) = (numbers.next(), numbers.next());
        let inputs = [0.75 * x + 0.25 * y, 0.25 * x + 0.75 * y, 1.0];
        first.add(&inputs, x + 2.0, 1.0);
        second.add(&inputs, y, 1.0);
    }
    for (cases, expected) in [(first, [1.5, -0.5, 2.0]), (second, [-0.5, 1.5, 0.0])] {
        let equalizer = cases.solve(0.0).unwrap();
        assert!(equalizer.weights().iter().zip(expected).all(|(weight, expected)| (weight - expected).abs() < 1e-9));
        assert!((equalizer.apply(&[0.75, 0.25, 1.0]) - (0.75 * expected[0] + 0.25 * expected[1] + expected[2])).abs() < 1e-9);
    }
    // A case that counts nothing changes nothing, and one that counts twice is the same as two.
    let (mut once, mut twice) = (EqualizerCases::new(1), EqualizerCases::new(1));
    once.add(&[2.0], 6.0, 2.0);
    once.add(&[1.0], 9.0, 0.0);
    (0..2).for_each(|_| twice.add(&[2.0], 6.0, 1.0));
    assert_eq!(once, twice);
    assert_eq!(once.solve(0.0).unwrap(), Equalizer::new(vec![3.0]));
    // Without enough cases there is no answer, unless the smallest weights are asked for.
    let mut few = EqualizerCases::new(2);
    few.add(&[1.0, 1.0], 1.0, 1.0);
    assert!(few.solve(0.0).is_none());
    assert!(few.solve(1e-6).unwrap().weights().iter().all(|weight| (weight - 0.5).abs() < 1e-3));
}
