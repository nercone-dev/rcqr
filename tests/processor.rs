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
