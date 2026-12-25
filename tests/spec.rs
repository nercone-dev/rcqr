use rcqr::helpers::{BCH, BitReader, BitWriter, Grid, Homography, QRMode, RGB, ReedSolomon};
use rcqr::{
    Error, QRCode, QRErrorCorrection, QRSegment, RCQR, RCQR1, RCQR1Options, RCQR1Palette, RCQRBase,
    RCQRReading, Raster,
};

const VECTORS: &str = include_str!("../testdata/vectors.tsv");
const DAMAGED: &str = include_str!("../testdata/damaged.tsv");
const FOREIGN: RGB = [150, 110, 60];
const PALETTES: [RCQR1Palette; 3] = [RCQR1Palette::DARK, RCQR1Palette::LIGHT, RCQR1Palette::VIVID];

struct Row {
    text: &'static str,
    options: RCQR1Options,
    modules: Grid<char>,
}

fn rows(data: &'static str) -> impl Iterator<Item = Row> {
    data.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            let version = f[1].parse().unwrap();
            let size = QRCode::size_of(version).unwrap();
            assert_eq!(f[4].len(), size * size);
            Row {
                text: f[0],
                options: RCQR1Options {
                    error_correction: level(f[2]),
                    version: Some(version),
                    mask: Some(f[3].parse().unwrap()),
                    ..RCQR1Options::default()
                },
                modules: Grid::from_fn(size, |r, c| char::from(f[4].as_bytes()[r * size + c])),
            }
        })
}

fn level(name: &str) -> QRErrorCorrection {
    QRErrorCorrection::ALL
        .into_iter()
        .find(|level| level.name() == name)
        .unwrap()
}

fn painted(modules: &Grid<char>, palette: &RCQR1Palette) -> Grid<RGB> {
    Grid::from_fn(modules.size(), |r, c| match modules[(r, c)] {
        'F' => palette.front(),
        'X' => FOREIGN,
        digit => palette.colors()[digit.to_digit(8).unwrap() as usize],
    })
}

/// A small generator (xorshift), so that the tests need no dependency.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % limit
    }
}

#[test]
fn shared_vectors() {
    let mut n = 0;
    for row in rows(VECTORS) {
        let symbol = RCQR1::from_text_with(row.text, &row.options).unwrap();
        let shown = Grid::from_fn(symbol.size(), |r, c| match symbol.layers(r, c) {
            None => 'F',
            Some(set) => char::from_digit(set as u32, 8).unwrap(),
        });
        assert_eq!(shown, row.modules, "{}", row.text);
        for palette in &PALETTES {
            let reading = RCQR1::read_colors(&painted(&row.modules, palette)).unwrap();
            assert_eq!(reading.text().unwrap(), row.text);
            assert!(reading.layered());
            assert_eq!(reading.code().modules(), symbol.code().modules());
            assert_eq!(Some(reading.code().mask()), row.options.mask);
        }
        n += 1;
    }
    assert!(n > 0);
}

#[test]
fn damaged_symbols_are_restored() {
    let mut n = 0;
    for row in rows(DAMAGED) {
        let front = Grid::from_fn(row.modules.size(), |r, c| row.modules[(r, c)] == 'F');
        assert_eq!(QRCode::decode(&front), Err(Error::Uncorrectable));
        let reading = RCQR1::read_colors(&painted(&row.modules, &RCQR1Palette::DARK)).unwrap();
        assert_eq!(reading.text().unwrap(), row.text);
        assert!(reading.layered() && reading.restored() > 0);
        n += 1;
    }
    assert!(n > 0);
}

// spec/v1.md section 4
#[test]
fn palettes() {
    for palette in &PALETTES {
        for (set, color) in palette.colors().into_iter().enumerate() {
            let mut exact = palette.background().map(f64::from);
            for (i, layer) in palette.layers().into_iter().enumerate() {
                if set >> i & 1 == 1 {
                    for (e, v) in exact.iter_mut().zip(layer) {
                        *e = (*e + f64::from(v)) / 2.0;
                    }
                }
            }
            assert!(
                color
                    .iter()
                    .zip(exact)
                    .all(|(&c, e)| (f64::from(c) - e).abs() <= 0.5)
            );
        }
        assert_eq!(
            RCQR1Palette::new(palette.front(), palette.background(), palette.layers()),
            Ok(*palette)
        );
    }
    assert_eq!(
        PALETTES.map(|palette| palette.compatible()),
        [true, true, false]
    );
    let (white, black, red) = ([255; 3], [0; 3], [200, 0, 0]);
    for (front, background, layers) in [
        (white, white, [red; 3]),
        (white, black, [black, red, red]),
        ([128; 3], [200; 3], [white; 3]),
        (white, black, [[1, 0, 0], [2, 0, 0], [4, 0, 0]]),
        (
            white,
            black,
            [[250, 250, 250], [250, 250, 200], [250, 200, 250]],
        ),
    ] {
        assert_eq!(
            RCQR1Palette::new(front, background, layers),
            Err(Error::Palette)
        );
    }
}

// spec/v1.md section 3.1
#[test]
fn calibration_modules() {
    assert_eq!(RCQR1::calibration_modules().count(), 31);
    for text in ["a", "https://nercone.dev/"] {
        let symbol = RCQR1::from_text(text).unwrap();
        let last = symbol.size() - 1;
        for (r, c) in RCQR1::calibration_modules() {
            assert!(matches!(symbol.layers(r, c), Some(0 | 2)));
            assert!(matches!(symbol.layers(r, last - c), Some(0 | 4)));
            assert!(matches!(symbol.layers(last - r, c), Some(0 | 1)));
        }
    }
    for version in 2..=40 {
        let function = QRCode::function_modules(version).unwrap();
        let last = function.size() - 1;
        let count = |value| {
            RCQR1::calibration_modules()
                .filter(|(r, c)| function[(last - r, last - c)] == Some(value))
                .count()
        };
        assert_eq!((count(true), count(false)), (4, 6), "{version}");
    }
}

#[test]
fn images_round_trip() {
    for palette in PALETTES {
        for text in ["", "12345", "こんにちは", &"https://nercone.dev/".repeat(8)] {
            let options = RCQR1Options {
                palette,
                ..RCQR1Options::default()
            };
            let symbol = RCQR1::from_text_with(text, &options).unwrap();
            let raster = symbol.to_raster(4, 4).unwrap();
            assert_eq!(raster.width(), (symbol.size() + 8) * 4);
            let raster = Raster::from_png(&raster.to_png().unwrap()).unwrap();
            let reading = RCQR1::read(&raster).unwrap();
            assert_eq!(reading.text().unwrap(), text);
            assert!(reading.layered());
            assert_eq!(reading.code().modules(), symbol.code().modules());
        }
    }
}

#[test]
fn read_in_any_orientation() {
    let mut raster = RCQR1::from_text("orientation")
        .unwrap()
        .to_raster(3, 4)
        .unwrap();
    let side = raster.width();
    let moved = |raster: &Raster, place: fn(usize, usize, usize) -> (usize, usize)| {
        let data = (0..side * side)
            .flat_map(|i| {
                let (x, y) = place(side - 1, i % side, i / side);
                raster.pixel(x, y)
            })
            .collect();
        Raster::new(side, side, data).unwrap()
    };
    for _ in 0..4 {
        raster = moved(&raster, |last, x, y| (y, last - x));
        for image in [&raster, &moved(&raster, |last, x, y| (last - x, y))] {
            let reading = RCQR1::read(image).unwrap();
            assert_eq!(reading.text().unwrap(), "orientation");
            assert!(reading.layered());
        }
    }
}

// spec/v1.md section 7
#[test]
fn ordinary_qr_codes_are_read_as_such() {
    let code = QRCode::encode(
        &[QRSegment::byte("ordinary")],
        QRErrorCorrection::M,
        None,
        None,
    )
    .unwrap();
    let side = (code.size() + 8) * 3;
    for (front, background) in [([0; 3], [255; 3]), ([255; 3], [0; 3])] {
        let data = (0..side * side)
            .flat_map(|i| {
                let place = |v: usize| (v / 3).checked_sub(4).filter(|&v| v < code.size());
                match (place(i / side), place(i % side)) {
                    (Some(r), Some(c)) if code.modules()[(r, c)] => front,
                    _ => background,
                }
            })
            .collect();
        let reading = RCQR1::read(&Raster::new(side, side, data).unwrap()).unwrap();
        assert_eq!(reading.text().unwrap(), "ordinary");
        assert_eq!((reading.layered(), reading.restored()), (false, 0));
    }
}

#[test]
fn noise_is_not_read() {
    let mut random = Random(7);
    let colors = [[255; 3], [24; 3], [117, 38, 40], [50, 84, 58]];
    for _ in 0..200 {
        let size = [21, 25, 45][random.below(3)];
        let grid = Grid::from_fn(size, |_, _| colors[random.below(4)]);
        assert!(RCQR1::read_colors(&grid).is_err());
    }
    for (width, height) in [(1, 1), (90, 70), (400, 3), (3, 400)] {
        let data = (0..width * height * 3)
            .map(|_| random.below(256) as u8)
            .collect();
        assert!(RCQR1::read(&Raster::new(width, height, data).unwrap()).is_err());
    }
}

/// The corners of each subpath of path data made of M, h, v and z.
fn outlines(data: &str) -> Vec<Vec<(i32, i32)>> {
    data.split_terminator('z')
        .map(|subpath| {
            let sides = subpath.find(['h', 'v']).unwrap();
            let (x, y) = subpath[1..sides].split_once(' ').unwrap();
            assert!(subpath.starts_with('M'));
            let (mut x, mut y) = (x.parse().unwrap(), y.parse().unwrap());
            let mut corners = vec![(x, y)];
            let mut rest = &subpath[sides..];
            while let Some(command) = rest.chars().next() {
                let end = rest[1..].find(['h', 'v']).map_or(rest.len(), |i| i + 1);
                let length: i32 = rest[1..end].parse().unwrap();
                match command {
                    'h' => x += length,
                    _ => y += length,
                }
                corners.push((x, y));
                rest = &rest[end..];
            }
            corners
        })
        .collect()
}

/// The number of groups of covered modules that share edges.
fn groups(cells: &Grid<bool>) -> usize {
    let mut left = cells.clone();
    let mut count = 0;
    for start in 0..cells.size() * cells.size() {
        let mut reached = vec![(start / cells.size(), start % cells.size())];
        count += usize::from(left[reached[0]]);
        while let Some((r, c)) = reached.pop() {
            if r < cells.size() && c < cells.size() && left[(r, c)] {
                left[(r, c)] = false;
                // Beyond the first row or column, the place wraps to one outside the grid.
                reached.extend([
                    (r.wrapping_sub(1), c),
                    (r + 1, c),
                    (r, c.wrapping_sub(1)),
                    (r, c + 1),
                ]);
            }
        }
    }
    count
}

/// Section 2: each layer covers its modules, and modules that share edges form one shape.
#[test]
fn svg_shapes() {
    for version in [2, 7, 40] {
        let options = RCQR1Options {
            version: Some(version),
            ..RCQR1Options::default()
        };
        let symbol = RCQR1::from_text_with("https://nercone.dev/", &options).unwrap();
        let size = symbol.size();
        let modules = symbol.code().modules();
        let last = size - 1;
        let expected = [
            Grid::from_fn(size, |r, c| modules[(r, last - c)]),
            Grid::from_fn(size, |r, c| modules[(last - r, last - c)]),
            Grid::from_fn(size, |r, c| modules[(last - r, c)]),
            modules.clone(),
        ];
        let svg = symbol.to_svg(4);
        let paths: Vec<&str> = svg
            .split(" d=\"")
            .skip(1)
            .map(|rest| rest.split_once('"').unwrap().0)
            .collect();
        assert_eq!(paths.len(), expected.len());
        for (data, cells) in paths.into_iter().zip(&expected) {
            let covered = |r: i32, c: i32| {
                let inside = 0..size as i32;
                inside.contains(&r) && inside.contains(&c) && cells[(r as usize, c as usize)]
            };
            // The unit edges, by row and column; upright ones with the direction in which they are drawn.
            let mut upright = Grid::new(size + 1, 0);
            let mut level = Grid::new(size + 1, false);
            let mut shapes = 0;
            for corners in outlines(data) {
                let mut area = 0;
                let mut before = corners[corners.len() - 1].0 == corners[0].0;
                for (i, &(x0, y0)) in corners.iter().enumerate() {
                    let (x1, y1) = corners[(i + 1) % corners.len()];
                    assert!((x0 == x1) != (y0 == y1));
                    // Sides alternate, so none is split in two.
                    assert!((x0 == x1) != before);
                    before = x0 == x1;
                    area += x0 * y1 - x1 * y0;
                    for y in y0.min(y1)..y0.max(y1) {
                        let edge = &mut upright[(y as usize, x0 as usize)];
                        assert_eq!(*edge, 0);
                        *edge = (y1 - y0).signum();
                    }
                    for x in x0.min(x1)..x0.max(x1) {
                        let edge = &mut level[(y0 as usize, x as usize)];
                        assert!(!*edge);
                        *edge = true;
                    }
                }
                // Holes run the other way around, so their area is negative.
                shapes += usize::from(area > 0);
            }
            // Modules that only touch at a corner are separate shapes.
            assert_eq!(shapes, groups(cells));
            for r in 0..=size {
                let mut winding: i32 = 0;
                for c in 0..=size {
                    let (row, column) = (r as i32, c as i32);
                    let here = covered(row, column);
                    // The winding number is 1 or -1 inside and 0 outside, so both fill rules agree.
                    winding += upright[(r, c)];
                    assert_eq!(winding.abs(), i32::from(here));
                    // Edges lie only between a module that is covered and one that is not.
                    assert_eq!(upright[(r, c)] != 0, here != covered(row, column - 1));
                    assert_eq!(level[(r, c)], here != covered(row - 1, column));
                }
            }
        }
    }
}

#[test]
fn common_interface() {
    fn round_trip<T: RCQRBase>(text: &str) -> String {
        let symbol = T::from_text(text).unwrap();
        assert!(symbol.to_svg().starts_with("<svg "));
        assert_eq!(T::VERSION, 1);
        let reading = T::read(&symbol.to_raster().unwrap()).unwrap();
        assert_eq!(reading.code(), symbol.code());
        T::read_colors(&symbol.colors()).unwrap().text().unwrap()
    }
    assert_eq!(round_trip::<RCQR>("interface"), "interface");
}

#[test]
fn invalid_arguments_are_rejected() {
    let symbol = RCQR1::from_text("a").unwrap();
    assert_eq!(symbol.to_raster(0, 4), Err(Error::ModuleSize));
    assert_eq!(symbol.to_raster(1000, 4), Err(Error::ImageTooLarge));
    assert_eq!(symbol.to_raster(1, usize::MAX), Err(Error::ImageTooLarge));
    let with = |version, mask| {
        let options = RCQR1Options {
            version,
            mask,
            ..RCQR1Options::default()
        };
        RCQR1::from_text_with("a", &options).err()
    };
    assert_eq!(with(None, Some(8)), Some(Error::Mask));
    assert_eq!(with(Some(0), None), Some(Error::Version));
    assert_eq!(with(Some(41), None), Some(Error::Version));
    for size in [0, 1, 17, 22] {
        assert_eq!(
            RCQR1::read_colors(&Grid::new(size, [0; 3])).err(),
            Some(Error::SymbolSize)
        );
    }
    assert_eq!(Raster::new(0, 0, Vec::new()), Err(Error::ImageData));
    assert_eq!(Raster::from_png(b"GIF89a"), Err(Error::NotPNG));
    // Damage to the checksum of the pixels, whose chunk ends 16 bytes before the end.
    let mut damaged = symbol.to_raster(1, 4).unwrap().to_png().unwrap();
    let place = damaged.len() - 17;
    damaged[place] ^= 1;
    assert_eq!(Raster::from_png(&damaged), Err(Error::InvalidPNG));
    let png = symbol.to_raster(1, 4).unwrap().to_png().unwrap();
    assert_eq!(
        Raster::from_png_within(&png, 28 * 29),
        Err(Error::ImageTooLarge)
    );
    for end in 0..png.len() {
        assert!(Raster::from_png(&png[..end]).is_err(), "{end}");
    }
}

// The worked example of ISO/IEC 18004: "01234567" in a version 1-M symbol.
#[test]
fn qr_code_example() {
    let mut expected = vec![0x10, 0x20, 0x0C, 0x56, 0x61, 0x80];
    expected.extend([0xEC, 0x11].repeat(5));
    let checks = [0xA5, 0x24, 0xD4, 0xC1, 0xED, 0x36, 0xC7, 0x87, 0x2C, 0x55];
    assert_eq!(
        ReedSolomon::new(0x11D, 0).encode(&expected, 10).unwrap(),
        checks
    );
    expected.extend(checks);
    let segments = [QRSegment::numeric("01234567").unwrap()];
    assert_eq!(
        QRCode::encode_codewords(&segments, 1, QRErrorCorrection::M).unwrap(),
        expected
    );
}

#[test]
fn reed_solomon_corrects_up_to_its_capacity() {
    let mut random = Random(3);
    for first_root in [0, 1, 112] {
        let code = ReedSolomon::new(0x11D, first_root);
        for _ in 0..500 {
            let checks = 1 + random.below(30);
            let data: Vec<u8> = (0..1 + random.below(60))
                .map(|_| random.below(256) as u8)
                .collect();
            let mut block = data.clone();
            block.extend(code.encode(&data, checks).unwrap());
            let erased = random.below(checks + 1);
            let mut places: Vec<usize> = Vec::new();
            while places.len() < (erased + (checks - erased) / 2).min(block.len()) {
                let place = random.below(block.len());
                if !places.contains(&place) {
                    places.push(place);
                }
            }
            let mut damaged = block.clone();
            for &place in &places {
                damaged[place] ^= 1 + random.below(255) as u8;
            }
            let changed = code
                .decode(&mut damaged, checks, &places[..erased], 0)
                .unwrap();
            assert_eq!(damaged, block);
            places.sort_unstable();
            assert_eq!(changed, places);
        }
    }
    let mut block = [1; 10];
    let code = ReedSolomon::new(0x11D, 0);
    for erasures in [&[10][..], &[0, 0]] {
        assert_eq!(
            code.decode(&mut block, 4, erasures, 0),
            Err(Error::ErasurePosition)
        );
    }
    assert_eq!(code.decode(&mut block, 11, &[], 0), Err(Error::BlockLength));
    assert_eq!(code.encode(&[0; 250], 6), Err(Error::BlockLength));
}

#[test]
fn format_and_version_information() {
    // Values from the tables of ISO/IEC 18004.
    assert_eq!(QRCode::FORMAT.encode(0b00101), Ok(0b100000011001110));
    assert_eq!(QRCode::FORMAT.encode(0b01000), Ok(0b111011111000100));
    assert_eq!(QRCode::VERSION_INFORMATION.encode(7), Ok(0x07C94));
    assert_eq!(QRCode::VERSION_INFORMATION.encode(40), Ok(0x28C69));
    let code = BCH::new(0x537, 5, 0x5412);
    let word = code.encode(19).unwrap();
    assert_eq!(code.decode(&[(word ^ 0b111, 0)]), Some(19));
    assert_eq!(code.decode(&[(word ^ 0b111111, 0b111111)]), Some(19));
    assert_eq!(code.decode(&[(0, 0x7FFF)]), None);
    assert_eq!(code.encode(32), Err(Error::BitWidth));
}

#[test]
fn structure_of_qr_codes() {
    for (version, name, capacity) in [
        (1, "L", 19),
        (1, "H", 9),
        (5, "Q", 62),
        (7, "M", 124),
        (32, "H", 845),
        (40, "L", 2956),
        (40, "M", 2334),
        (40, "Q", 1666),
        (40, "H", 1276),
    ] {
        assert_eq!(QRCode::data_codewords(version, level(name)), Ok(capacity));
    }
    assert_eq!(
        QRCode::alignment_centers(32),
        Ok(vec![6, 34, 60, 86, 112, 138])
    );
    for (version, remainder) in [(1, 0), (2, 7), (7, 0), (14, 3), (21, 4), (28, 3), (35, 0)] {
        assert_eq!(
            QRCode::data_positions(version).unwrap().len(),
            QRCode::total_codewords(version).unwrap() * 8 + remainder
        );
    }
}

#[test]
fn segments_round_trip_in_every_count_width() {
    let segments = vec![
        QRSegment::eci(26).unwrap(),
        QRSegment::eci(999).unwrap(),
        QRSegment::eci(999_999).unwrap(),
        QRSegment::numeric("0012345").unwrap(),
        QRSegment::alphanumeric("A+B:").unwrap(),
        QRSegment::byte([0, 255]),
        QRSegment::kanji("点茗").unwrap(),
        QRSegment::new(QRMode::FNC1Second, Vec::new(), 99).unwrap(),
        QRSegment::new(QRMode::StructuredAppend, Vec::new(), 0x1234).unwrap(),
    ];
    for version in [1, 9, 10, 26, 27, 40] {
        let mut writer = BitWriter::new();
        for segment in &segments {
            segment.write(&mut writer, version).unwrap();
        }
        let mut data = writer.into_bytes();
        data.push(0);
        assert_eq!(QRSegment::read_all(&data, version).as_ref(), Ok(&segments));
    }
    assert_eq!(QRSegment::numeric("12a"), Err(Error::Numeric));
    assert_eq!(QRSegment::alphanumeric("abc"), Err(Error::Alphanumeric));
    assert_eq!(QRSegment::kanji("abc"), Err(Error::Kanji));
    assert_eq!(QRSegment::eci(1_000_000), Err(Error::Segment));
    assert_eq!(
        QRSegment::read_all(&[0b0110_0000], 1),
        Err(Error::ModeIndicator)
    );
    assert_eq!(QRSegment::read_all(&[0x40, 0x30], 1), Err(Error::EndOfData));
    assert_eq!(BitReader::new(&[0]).read(9), Err(Error::EndOfData));
}

#[test]
fn text_uses_the_announced_character_set() {
    let eci = |n| QRSegment::eci(n).unwrap();
    let text = |segments: &[QRSegment]| QRSegment::text_of(segments);
    assert_eq!(text(&QRSegment::for_text("日本語 é")).unwrap(), "日本語 é");
    assert_eq!(QRSegment::for_text("日本")[0], eci(26));
    assert_eq!(QRSegment::for_text("0123")[0].mode(), QRMode::Numeric);
    assert_eq!(QRSegment::for_text("AB 1")[0].mode(), QRMode::Alphanumeric);
    assert_eq!(QRSegment::for_text("")[0].mode(), QRMode::Byte);
    assert_eq!(text(&[QRSegment::byte("é")]).unwrap(), "é");
    assert_eq!(text(&[QRSegment::byte([0xE9])]).unwrap(), "é");
    assert_eq!(text(&[eci(3), QRSegment::byte("é")]).unwrap(), "Ã©");
    let kanji = [0x8A, 0xBF, 0x8E, 0x9A];
    assert_eq!(text(&[eci(20), QRSegment::byte(kanji)]).unwrap(), "漢字");
    // A character may span two segments.
    let split = [
        eci(26),
        QRSegment::byte([0xE6, 0x97]),
        QRSegment::byte([0xA5]),
    ];
    assert_eq!(text(&split).unwrap(), "日");
    let fnc1 = [
        QRSegment::new(QRMode::FNC1First, Vec::new(), 0).unwrap(),
        QRSegment::alphanumeric("10A%21B%%C").unwrap(),
    ];
    assert_eq!(text(&fnc1).unwrap(), "10A\x1d21B%C");
    assert_eq!(text(&[eci(26), QRSegment::byte([0xFF])]), Err(Error::Text));
    assert_eq!(
        text(&[eci(899), QRSegment::byte([0])]),
        Err(Error::CharacterSet(899))
    );
}

#[test]
fn homography_maps_its_points() {
    let source = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
    let target = [(10.0, 10.0), (30.0, 12.0), (8.0, 40.0), (50.0, 60.0)];
    let transform = Homography::from_points(&source, &target).unwrap();
    for ((x, y), (u, v)) in source.into_iter().zip(target) {
        let (a, b) = transform.apply(x, y).unwrap();
        assert!((a - u).abs() < 1e-9 && (b - v).abs() < 1e-9);
    }
    let line = [(0.0, 0.0), (1.0, 1.0), (2.0, 2.0), (3.0, 3.0)];
    assert_eq!(
        Homography::from_points(&line, &target),
        Err(Error::Homography)
    );
}
