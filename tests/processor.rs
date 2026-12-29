//! The kernels of the crate, on a device that runs only those compiled with it.
//! iOS lets no program make code, so one that is missing would be interpreted there.

use mibri::{BackendKind, Device, DeviceOptions, Engine, Engines};
use rcqr::helpers::{Grid, PixelFormat, Processor, QRLocator};
use rcqr::{Error, QRCode, RCQR1, RCQR1Options, RCQR1Palette, Raster};

fn share() {
    let options = DeviceOptions {
        engines: Engines::only(Engine::Precompiled),
        ..Processor::options()
    };
    let info = Device::list_of(BackendKind::CPU).remove(0);
    let device = Device::open(&info, options).unwrap();
    // The tests of this file share a process, so another one may have been first.
    let _ = Processor::new(device).share();
}

#[test]
fn every_kernel_is_compiled_with_the_crate() {
    share();
    assert!(Processor::new(Device::new().unwrap()).share().is_err());
    let text = "RCQR ".repeat(60);
    let symbol = RCQR1::from_text(&text).unwrap();
    // Whole modules, and ones so small that their colors have to be separated.
    let raster = symbol.to_raster(3, 4).unwrap();
    assert_eq!(RCQR1::read(&raster).unwrap().text().unwrap(), text);
    let small = symbol.to_raster(1, 4).unwrap();
    assert_ne!(RCQR1::read(&small).err(), Some(Error::Device));
    // A covered corner, which is searched for, and whose place is refined.
    let mut data = raster.data().to_vec();
    for row in 0..36 {
        let start = row * raster.width() * 3;
        data[start..start + 36 * 3].fill(90);
    }
    let covered = Raster::new(raster.width(), raster.height(), data).unwrap();
    assert_ne!(RCQR1::read(&covered).err(), Some(Error::Device));
    let reading = RCQR1::read(&Raster::from_png(&raster.to_png().unwrap()).unwrap());
    assert!(reading.unwrap().layered());
}

/// A symbol on a plain area with these sides, its top left corner at (`x`, `y`).
fn placed(symbol: &Raster, [width, height]: [usize; 2], [x, y]: [usize; 2]) -> Raster {
    let mut data = symbol.pixel(0, 0).repeat(width * height);
    for row in 0..symbol.height() {
        let from = row * symbol.width() * 3;
        let to = ((y + row) * width + x) * 3;
        let length = symbol.width() * 3;
        data[to..to + length].copy_from_slice(&symbol.data()[from..from + length]);
    }
    Raster::new(width, height, data).unwrap()
}

/// Large images are searched in other ways than small ones, and at first not in every row.
#[test]
fn symbols_of_any_size_are_found_in_large_images() {
    share();
    let text = "https://nercone.dev/";
    for palette in [RCQR1Palette::DARK, RCQR1Palette::LIGHT] {
        let options = RCQR1Options {
            palette,
            ..RCQR1Options::default()
        };
        let symbol = RCQR1::from_text_with(text, &options).unwrap();
        // Lengths of images that are, and that are not, multiples of a word.
        for (side, module, place) in [
            ([2600, 1900], 2, [2441, 1777]),
            ([2601, 1901], 2, [3, 5]),
            ([1201, 1003], 30, [77, 11]),
            ([5003, 1201], 3, [4871, 600]),
        ] {
            let raster = placed(&symbol.to_raster(module, 4).unwrap(), side, place);
            let reading = RCQR1::read(&raster).unwrap();
            assert_eq!(reading.text().unwrap(), text, "{side:?} {module}");
            assert!(reading.layered());
            let [first, ..] = reading.location().unwrap().corners().unwrap();
            let expected = place.map(|place| (place + 4 * module) as f64);
            let distance = (first.0 - expected[0]).hypot(first.1 - expected[1]);
            assert!(
                distance < module as f64 / 2.0,
                "{side:?} {module} {first:?}"
            );
        }
    }
}

/// Three of them are enough to search only some rows, in which those of a small symbol can be missed.
#[test]
fn what_looks_like_finder_patterns_hides_no_symbol() {
    share();
    let text = "https://nercone.dev/";
    for palette in [RCQR1Palette::DARK, RCQR1Palette::LIGHT] {
        let options = RCQR1Options {
            palette,
            ..RCQR1Options::default()
        };
        let symbol = RCQR1::from_text_with(text, &options).unwrap();
        let small = symbol.to_raster(2, 4).unwrap();
        for place in [[700, 3001], [31, 2222], [1100, 1503]] {
            let side = [1200, 4000];
            let mut data = placed(&small, side, place).data().to_vec();
            for (x, y) in [(40, 60), (900, 330), (90, 1200)] {
                for (r, c) in (0..70).flat_map(|r| (0..70).map(move |c| (r, c))) {
                    if (r / 10usize).abs_diff(3).max((c / 10usize).abs_diff(3)) != 2 {
                        let first = ((y + r) * side[0] + x + c) * 3;
                        data[first..first + 3].copy_from_slice(&palette.front());
                    }
                }
            }
            let reading = RCQR1::read(&Raster::new(side[0], side[1], data).unwrap()).unwrap();
            assert_eq!(reading.text().unwrap(), text, "{place:?}");
            assert!(reading.layered());
        }
    }
}

/// The luma of Rec. 601 of pixels over white, whatever their format, and wherever they are in
/// images that are too large to be computed at once.
#[test]
fn luma_of_every_format() {
    share();
    let formats = [
        PixelFormat::Gray,
        PixelFormat::GrayAlpha,
        PixelFormat::RGB,
        PixelFormat::RGBA,
        PixelFormat::RGBX,
        PixelFormat::BGRA,
        PixelFormat::BGRX,
    ];
    for format in formats {
        for (width, height) in [(1, 1), (5, 3), (1031, 1021)] {
            let stride = width * format.samples() + 3;
            let mut state = 1u32;
            let data: Vec<u8> = (0..stride * height)
                .map(|_| {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (state >> 24) as u8
                })
                .collect();
            let raster = Raster::from_pixels(width, height, stride, format, &data).unwrap();
            let luma = raster.to_luma().unwrap();
            for y in 0..height {
                for (x, &value) in luma.row(y).iter().enumerate() {
                    let first = y * stride + x * format.samples();
                    let pixel = &data[first..first + format.samples()];
                    let (color, alpha) = match (format, pixel) {
                        (PixelFormat::Gray, &[v]) => ([v; 3], 255),
                        (PixelFormat::GrayAlpha, &[v, a]) => ([v; 3], a),
                        (PixelFormat::RGB, &[r, g, b]) => ([r, g, b], 255),
                        (PixelFormat::RGBA, &[r, g, b, a]) => ([r, g, b], a),
                        (PixelFormat::RGBX, &[r, g, b, _]) => ([r, g, b], 255),
                        (PixelFormat::BGRA, &[b, g, r, a]) => ([r, g, b], a),
                        (PixelFormat::BGRX, &[b, g, r, _]) => ([r, g, b], 255),
                        _ => unreachable!(),
                    };
                    let over_white = |v: u8| {
                        let share = f64::from(alpha) / 255.0;
                        (f64::from(v) * share + 255.0 * (1.0 - share)).round()
                    };
                    let [r, g, b] = color.map(over_white);
                    assert_eq!(raster.pixel(x, y).map(f64::from), [r, g, b], "{format:?}");
                    // In thousandths, so that nothing is rounded but the result.
                    let expected = ((299.0 * r + 587.0 * g + 114.0 * b + 500.0) / 1000.0).floor();
                    assert_eq!(f64::from(value), expected, "{format:?} {x} {y}");
                }
            }
        }
    }
}

#[test]
fn images_are_the_same_in_every_format() {
    share();
    let (r, g, b) = (10, 200, 77);
    let plain = Raster::new(2, 1, vec![r, g, b, b, r, g]).unwrap();
    for (format, data) in [
        (PixelFormat::RGBX, [r, g, b, 9, b, r, g, 9]),
        (PixelFormat::BGRA, [b, g, r, 255, g, r, b, 255]),
    ] {
        let raster = Raster::from_pixels(2, 1, 8, format, &data).unwrap();
        assert_eq!(raster, plain);
        assert_eq!(raster.to_png(), plain.to_png());
    }
    let other = Raster::from_pixels(2, 1, 8, PixelFormat::BGRX, &[0; 8]).unwrap();
    assert_ne!(other, plain);
}

#[test]
fn pixels_of_every_format() {
    share();
    let color = [200u8, 100, 50];
    let [r, g, b] = color;
    // Half opaque over white, rounded to the nearest: v * 51 / 255 + 255 * 204 / 255.
    let faint = color.map(|v| ((u32::from(v) * 51 + 255 * 204 + 127) / 255) as u8);
    for (format, pixel, expected) in [
        (PixelFormat::Gray, vec![r], [r; 3]),
        (PixelFormat::GrayAlpha, vec![r, 51], [faint[0]; 3]),
        (PixelFormat::RGB, vec![r, g, b], color),
        (PixelFormat::RGBA, vec![r, g, b, 51], faint),
        (PixelFormat::RGBX, vec![r, g, b, 51], color),
        (PixelFormat::BGRA, vec![b, g, r, 51], faint),
        (PixelFormat::BGRX, vec![b, g, r, 0], color),
    ] {
        assert_eq!(format.samples(), pixel.len());
        let row = pixel.repeat(3);
        // Rows with bytes between them that belong to no pixel; the last one ends early.
        let mut data = row.clone();
        data.extend([1; 5]);
        data.extend(&row);
        let raster = Raster::from_pixels(3, 2, row.len() + 5, format, &data).unwrap();
        assert_eq!(raster.data(), expected.repeat(6), "{format:?}");
        data.pop();
        let short = Raster::from_pixels(3, 2, row.len() + 5, format, &data);
        assert_eq!(short, Err(Error::ImageData));
    }
    for (width, height, stride) in [(0, 1, 4), (1, 0, 4), (2, 1, 4), (usize::MAX, 2, usize::MAX)] {
        let raster = Raster::from_pixels(width, height, stride, PixelFormat::RGBA, &[0; 4]);
        assert!(raster.is_err());
    }
}

/// At the limit of what counts as a finder pattern, a product and a sum that are rounded
/// once decide otherwise than ones that are rounded twice, and not every processor has the former.
#[test]
fn every_processor_rounds_alike() {
    share();
    let widths = [2usize, 2, 14, 2, 3];
    let mut row = vec![200u8; 8];
    for (i, width) in widths.into_iter().enumerate() {
        row.extend(vec![if i % 2 == 0 { 0 } else { 200 }; width]);
    }
    row.extend([200; 8]);
    // The same proportions from top to bottom.
    let core = 12..26;
    let data = (0..row.len())
        .flat_map(|y| {
            let across = if core.contains(&y) { 0 } else { row[y] };
            row.iter().flat_map(move |&value| [value.max(across); 3])
        })
        .collect();
    let raster = Raster::new(row.len(), row.len(), data).unwrap();
    // The brightness passes 50 a quarter of a pixel from the dark side of each edge, so
    // dark runs are half a pixel shorter, and light ones longer.
    let runs = [1.5f64, 2.5, 13.5, 2.5, 2.5];
    let module = runs.iter().sum::<f64>() / 7.0;
    let excess = (runs[2] - module * 3.0).abs();
    let slack = module * 0.6 * 2.0;
    assert!((excess - slack).abs() < 1e-14, "not at the limit");
    let locator = QRLocator::new(&raster, false, 0.75).unwrap();
    assert_eq!(!locator.finders().is_empty(), excess < slack);
}

#[test]
fn narrow_images_take_little_memory() {
    share();
    // At least one candidate per line would need more than a gigabyte.
    let raster = Raster::new(21, 1 << 20, vec![255; 63 << 20]).unwrap();
    assert_eq!(RCQR1::read(&raster).err(), Some(Error::NotFound));
}

#[test]
fn nothing_is_no_failure_of_the_device() {
    share();
    let none = Grid::new(0, [0; 3]);
    assert_eq!(
        Raster::from_grid(&none, 1, 0, [0; 3]),
        Err(Error::ImageData)
    );
    // A margin around nothing, whatever size nothing has.
    for side in [1, usize::MAX / 5, 1 << (usize::BITS - 1)] {
        let raster = Raster::from_grid(&none, side, 1, [7; 3]).unwrap();
        assert_eq!((raster.width(), raster.height()), (2, 2));
        assert_eq!(raster.data(), [7; 12]);
    }
    assert_eq!(
        QRCode::penalty(&Grid::new(0, false)),
        Err(Error::SymbolSize)
    );
}

#[test]
fn cells_are_drawn_with_their_margin() {
    share();
    let colors = Grid::from_fn(2, |row, column| [row as u8, column as u8, 9]);
    let raster = Raster::from_grid(&colors, 2, 1, [7; 3]).unwrap();
    assert_eq!((raster.width(), raster.height()), (6, 6));
    for y in 0..6 {
        for x in 0..6 {
            let inside = (1..5).contains(&x) && (1..5).contains(&y);
            let expected = if inside {
                [(y as u8 - 1) / 2, (x as u8 - 1) / 2, 9]
            } else {
                [7; 3]
            };
            assert_eq!(raster.pixel(x, y), expected, "{x} {y}");
        }
    }
    let options = RCQR1Options {
        palette: RCQR1Palette::LIGHT,
        ..RCQR1Options::default()
    };
    let symbol = RCQR1::from_text_with("0", &options).unwrap();
    assert_eq!(symbol.to_raster(0, 4), Err(Error::ModuleSize));
    assert_eq!(symbol.to_raster(usize::MAX, 4), Err(Error::ImageTooLarge));
}
