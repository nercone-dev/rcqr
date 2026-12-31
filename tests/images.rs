//! Images with multiple codes, perspective and local changes of scale.
use rcqr::{RCQR, RCQR1Options, RCQR1Palette, Raster};
use std::f64::consts::PI;

#[test]
fn copies_in_rows_and_both_polarities() {
    let names: Vec<_> = (0..12)
        .map(|i| {
            if i % 2 == 0 {
                i.to_string()
            } else {
                "copy".into()
            }
        })
        .collect();
    let codes: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let options = RCQR1Options {
                palette: if i % 3 == 0 {
                    RCQR1Palette::DARK
                } else {
                    RCQR1Palette::LIGHT
                },
                ..Default::default()
            };
            RCQR::from_text_with(name, &options)
                .unwrap()
                .to_raster(5, 4)
                .unwrap()
        })
        .collect();
    let side = codes[0].width();
    let mut data = Vec::new();
    for group in codes.chunks(4) {
        for y in 0..side {
            for code in group {
                data.extend_from_slice(&code.data()[y * side * 3..(y + 1) * side * 3]);
            }
        }
    }
    let image = Raster::new(side * 4, side * 3, data).unwrap();
    let readings = RCQR::read_all(&image).unwrap();
    assert_eq!(readings.len(), names.len());
    for (i, reading) in readings.iter().enumerate() {
        assert_eq!(reading.text().unwrap(), names[i]);
        assert!(reading.layered());
        let (x, y) = reading.location().unwrap().corners().unwrap()[0];
        assert!(
            (x - (i % 4 * side + 20) as f64).abs() < 1.0
                && (y - (i / 4 * side + 20) as f64).abs() < 1.0
        );
    }
    assert!(names.contains(&RCQR::read(&image).unwrap().text().unwrap()));
    assert!(
        RCQR::read_all(&Raster::new(100, 100, vec![0; 30000]).unwrap())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn perspective_with_and_without_alignment() {
    // The near edge is twice as wide as the far one.
    for version in [1, 4] {
        let options = RCQR1Options {
            version: Some(version),
            palette: RCQR1Palette::LIGHT,
            ..Default::default()
        };
        let symbol = RCQR::from_text_with("tilt", &options).unwrap();
        let colors = symbol.colors().unwrap();
        let n = symbol.size() as f64;
        let mut data = Vec::new();
        for y in 0..400 {
            let t = (f64::from(y) + 0.5 - 45.0) / 310.0;
            let v = n * 2.0 * t / (1.0 + t);
            for x in 0..400 {
                let u = n * (0.5 + (f64::from(x) + 0.5 - 200.0) / (156.0 * (1.0 + t)));
                data.extend(if (0.0..n).contains(&u) && (0.0..n).contains(&v) {
                    colors[(v as usize, u as usize)]
                } else {
                    [255; 3]
                });
            }
        }
        let reading = RCQR::read(&Raster::new(400, 400, data).unwrap()).unwrap();
        assert!(reading.layered());
        assert_eq!(reading.code(), symbol.code());
        let corners = reading.location().unwrap().corners().unwrap();
        let expected = [(122.0, 45.0), (278.0, 45.0), (44.0, 355.0), (356.0, 355.0)];
        for ((x, y), (u, v)) in corners.into_iter().zip(expected) {
            assert!((x - u).hypot(y - v) < 3.0);
        }
    }
}

#[test]
fn ordinary_qr_and_rcqr_on_a_bent_sheet() {
    // The outer edges stay put. In the middle the rows shift by about
    // one module, by a different amount on each side of the sheet.
    let mut data = Vec::new();
    for i in 0..2 {
        let options = RCQR1Options {
            version: Some(4),
            ..Default::default()
        };
        let symbol = RCQR::from_text_with(&format!("warp {i}"), &options).unwrap();
        let colors = symbol.colors().unwrap();
        for y in 0..328 {
            for x in 0..328 {
                let mut u = (f64::from(x) + 0.5) / 8.0 - 4.0;
                let mut v = (f64::from(y) + 0.5) / 8.0 - 4.0;
                if i == 0 {
                    v -= 1.1 * ((v - 6.0) / 21.0 * PI).sin().max(0.0) * (1.0 - 0.4 * u / 33.0);
                } else {
                    u -= 1.15 * ((u - 6.0) / 21.0 * PI).sin().max(0.0) * (0.6 + 0.4 * v / 33.0);
                }
                let place = (v as usize, u as usize);
                let inside = (0.0..33.0).contains(&u) && (0.0..33.0).contains(&v);
                let color = match (i, inside) {
                    (0, true) if symbol.code().modules()[place] => [0; 3],
                    (0, _) => [255; 3],
                    (_, true) => colors[place],
                    _ => RCQR1Palette::DARK.background(),
                };
                data.extend(color);
            }
        }
    }
    let readings = RCQR::read_all(&Raster::new(328, 656, data).unwrap()).unwrap();
    assert_eq!(readings.len(), 2);
    assert_eq!(readings[0].text().unwrap(), "warp 0");
    assert!(!readings[0].layered());
    assert_eq!(readings[1].text().unwrap(), "warp 1");
    assert!(readings[1].layered());
}
