use rcqr::helpers::{BCH, BitReader, BitWriter, Grid, Homography, QRMode, RGB, ReedSolomon};
use rcqr::helpers::{Luma, QRLocator};
use rcqr::{Error, QRCode, QRErrorCorrection, QRSegment, RCQR, RCQR1, RCQR1Options, RCQR1Palette, RCQRBase, RCQRReading, Raster};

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
    data.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(|line| {
        let f: Vec<&str> = line.split('\t').collect();
        let version = f[1].parse().unwrap();
        let size = QRCode::size_of(version).unwrap();
        assert_eq!(f[4].len(), size * size);
        Row {
            text: f[0],
            options: RCQR1Options { error_correction: level(f[2]), version: Some(version), mask: Some(f[3].parse().unwrap()), ..RCQR1Options::default() },
            modules: Grid::from_fn(size, |r, c| char::from(f[4].as_bytes()[r * size + c])),
        }
    })
}

fn level(name: &str) -> QRErrorCorrection {
    QRErrorCorrection::ALL.into_iter().find(|level| level.name() == name).unwrap()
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
            assert!(color.iter().zip(exact).all(|(&c, e)| (f64::from(c) - e).abs() <= 0.5));
        }
        assert_eq!(RCQR1Palette::new(palette.front(), palette.background(), palette.layers()), Ok(*palette));
    }
    assert_eq!(PALETTES.map(|palette| palette.compatible()), [true, true, false]);
    let (white, black, red) = ([255; 3], [0; 3], [200, 0, 0]);
    for (front, background, layers) in [
        (white, white, [red; 3]),
        (white, black, [black, red, red]),
        ([128; 3], [200; 3], [white; 3]),
        (white, black, [[1, 0, 0], [2, 0, 0], [4, 0, 0]]),
        (white, black, [[250, 250, 250], [250, 250, 200], [250, 200, 250]]),
    ] {
        assert_eq!(RCQR1Palette::new(front, background, layers), Err(Error::Palette));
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
        let count = |value| RCQR1::calibration_modules().filter(|(r, c)| function[(last - r, last - c)] == Some(value)).count();
        assert_eq!((count(true), count(false)), (4, 6), "{version}");
    }
}

#[test]
fn images_round_trip() {
    for palette in PALETTES {
        for text in ["", "12345", "こんにちは", &"https://nercone.dev/".repeat(8)] {
            let options = RCQR1Options { palette, ..RCQR1Options::default() };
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
    let mut raster = RCQR1::from_text("orientation").unwrap().to_raster(3, 4).unwrap();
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

// spec/v1.md section 3.1: if the calibration modules do not suffice, another mask or a larger
// version is taken, and it fails if neither may change.
#[test]
fn symbols_show_the_colors_of_their_layers() {
    let level = QRErrorCorrection::L;
    let mut refused = 0;
    for mask in 0..8 {
        // Zeros show where the mask inverts, so the same bits make every module light. The first
        // 12 bits are the mode and the number of bytes, 17, which fill the symbol.
        let codewords = vec![0; QRCode::total_codewords(1).unwrap()];
        let inverted = QRCode::draw(1, level, mask, &codewords).unwrap();
        let positions = QRCode::data_positions(1).unwrap();
        let bits: Vec<bool> = positions[12..12 + 17 * 8].iter().map(|&position| inverted[position]).collect();
        let data: Vec<u8> = bits.chunks(8).map(|bits| bits.iter().fold(0, |byte, &bit| byte << 1 | u8::from(bit))).collect();
        let make = |version, mask| {
            let options = RCQR1Options { error_correction: level, version, mask, ..RCQR1Options::default() };
            RCQR1::from_bytes(&data, &options)
        };
        match make(Some(1), Some(mask)) {
            Ok(symbol) => assert!(RCQR1::calibratable(symbol.code().modules())),
            Err(e) => {
                assert_eq!(e, Error::Calibration);
                refused += 1;
                let other = make(Some(1), None).unwrap();
                assert_ne!(other.code().mask(), mask);
                let larger = make(None, Some(mask)).unwrap();
                assert_eq!((larger.code().version(), larger.code().mask()), (2, mask));
            }
        }
    }
    assert!(refused > 0);
}

#[test]
fn confidence_has_to_fit() {
    let (modules, small) = (Grid::new(21, false), Grid::new(17, 255));
    let formats = QRCode::decode_formats(&modules, &small);
    assert_eq!(formats, Err(Error::SymbolSize));
    let format = QRCode::decode_format(&modules, &small);
    assert_eq!(format, Err(Error::SymbolSize));
}

// spec/v1.md section 7
#[test]
fn ordinary_qr_codes_are_read_as_such() {
    let code = QRCode::encode(&[QRSegment::byte("ordinary")], QRErrorCorrection::M, None, None).unwrap();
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
        let data = (0..width * height * 3).map(|_| random.below(256) as u8).collect();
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
                reached.extend([(r.wrapping_sub(1), c), (r + 1, c), (r, c.wrapping_sub(1)), (r, c + 1)]);
            }
        }
    }
    count
}

/// Section 2: each layer covers its modules, and modules that share edges form one shape.
#[test]
fn svg_shapes() {
    for version in [2, 7, 40] {
        let options = RCQR1Options { version: Some(version), ..RCQR1Options::default() };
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
        let paths: Vec<&str> = svg.split(" d=\"").skip(1).map(|rest| rest.split_once('"').unwrap().0).collect();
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
        T::read_colors(&symbol.colors().unwrap()).unwrap().text().unwrap()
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
        let options = RCQR1Options { version, mask, ..RCQR1Options::default() };
        RCQR1::from_text_with("a", &options).err()
    };
    assert_eq!(with(None, Some(8)), Some(Error::Mask));
    assert_eq!(with(Some(0), None), Some(Error::Version));
    assert_eq!(with(Some(41), None), Some(Error::Version));
    for size in [0, 1, 17, 22] {
        assert_eq!(RCQR1::read_colors(&Grid::new(size, [0; 3])).err(), Some(Error::SymbolSize));
    }
    assert_eq!(Raster::new(0, 0, Vec::new()), Err(Error::ImageData));
    assert_eq!(Raster::from_png(b"GIF89a"), Err(Error::NotPNG));
    // Damage to the checksum of the pixels, whose chunk ends 16 bytes before the end.
    let mut damaged = symbol.to_raster(1, 4).unwrap().to_png().unwrap();
    let place = damaged.len() - 17;
    damaged[place] ^= 1;
    assert_eq!(Raster::from_png(&damaged), Err(Error::InvalidPNG));
    let png = symbol.to_raster(1, 4).unwrap().to_png().unwrap();
    assert_eq!(Raster::from_png_within(&png, 28 * 29), Err(Error::ImageTooLarge));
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
    assert_eq!(ReedSolomon::new(0x11D, 0).encode(&expected, 10).unwrap(), checks);
    expected.extend(checks);
    let segments = [QRSegment::numeric("01234567").unwrap()];
    assert_eq!(QRCode::encode_codewords(&segments, 1, QRErrorCorrection::M).unwrap(), expected);
}

#[test]
fn reed_solomon_corrects_up_to_its_capacity() {
    let mut random = Random(3);
    for first_root in [0, 1, 112] {
        let code = ReedSolomon::new(0x11D, first_root);
        for _ in 0..500 {
            let checks = 1 + random.below(30);
            let data: Vec<u8> = (0..1 + random.below(60)).map(|_| random.below(256) as u8).collect();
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
            let changed = code.decode(&mut damaged, checks, &places[..erased], 0).unwrap();
            assert_eq!(damaged, block);
            places.sort_unstable();
            assert_eq!(changed, places);
        }
    }
    let mut block = [1; 10];
    let code = ReedSolomon::new(0x11D, 0);
    for erasures in [&[10][..], &[0, 0]] {
        assert_eq!(code.decode(&mut block, 4, erasures, 0), Err(Error::ErasurePosition));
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
    for (version, name, capacity) in
        [(1, "L", 19), (1, "H", 9), (5, "Q", 62), (7, "M", 124), (32, "H", 845), (40, "L", 2956), (40, "M", 2334), (40, "Q", 1666), (40, "H", 1276)]
    {
        assert_eq!(QRCode::data_codewords(version, level(name)), Ok(capacity));
    }
    assert_eq!(QRCode::alignment_centers(32), Ok(vec![6, 34, 60, 86, 112, 138]));
    for (version, remainder) in [(1, 0), (2, 7), (7, 0), (14, 3), (21, 4), (28, 3), (35, 0)] {
        assert_eq!(QRCode::data_positions(version).unwrap().len(), QRCode::total_codewords(version).unwrap() * 8 + remainder);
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
    assert_eq!(QRSegment::read_all(&[0b0110_0000], 1), Err(Error::ModeIndicator));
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
    let split = [eci(26), QRSegment::byte([0xE6, 0x97]), QRSegment::byte([0xA5])];
    assert_eq!(text(&split).unwrap(), "日");
    let fnc1 = [QRSegment::new(QRMode::FNC1First, Vec::new(), 0).unwrap(), QRSegment::alphanumeric("10A%21B%%C").unwrap()];
    assert_eq!(text(&fnc1).unwrap(), "10A\x1d21B%C");
    assert_eq!(text(&[eci(26), QRSegment::byte([0xFF])]), Err(Error::Text));
    assert_eq!(text(&[eci(899), QRSegment::byte([0])]), Err(Error::CharacterSet(899)));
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
    assert_eq!(Homography::from_points(&line, &target), Err(Error::Homography));
}

/// `raster` shrunk to `side` pixels, each the mean of the area it covers.
fn shrunk(raster: &Raster, side: usize) -> Raster<'static> {
    let scale = raster.width() as f64 / side as f64;
    let overlap = |pixel: usize, place: usize| {
        let start = (pixel as f64).max(place as f64 * scale);
        let end = (pixel as f64 + 1.0).min((place as f64 + 1.0) * scale);
        (end - start).max(0.0)
    };
    let covered = |place: usize| {
        let start = (place as f64 * scale) as usize;
        start..((place as f64 + 1.0) * scale).ceil().min(raster.width() as f64) as usize
    };
    let mut data = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let mut total = [0.0; 3];
            for v in covered(y) {
                for u in covered(x) {
                    let share = overlap(u, x) * overlap(v, y) / (scale * scale);
                    for (sum, value) in total.iter_mut().zip(raster.pixel(u, v)) {
                        *sum += share * f64::from(value);
                    }
                }
            }
            data.extend(total.map(|sum| (sum + 0.5) as u8));
        }
    }
    Raster::new(side, side, data).unwrap()
}

#[test]
fn small_modules_are_read() {
    for palette in [RCQR1Palette::DARK, RCQR1Palette::LIGHT] {
        for text in ["small", "https://nercone.dev/", &"https://nercone.dev/".repeat(4)] {
            let options = RCQR1Options { palette, ..RCQR1Options::default() };
            let symbol = RCQR1::from_text_with(text, &options).unwrap();
            let raster = symbol.to_raster(8, 4).unwrap();
            for module in [1.5, 1.6, 1.8, 2.3] {
                let side = ((symbol.size() + 8) as f64 * module).round() as usize;
                let reading = RCQR1::read(&shrunk(&raster, side)).unwrap();
                assert_eq!(reading.text().unwrap(), text, "{module}");
            }
        }
    }
}

/// `raster` with a rectangle of modules, counted from the top left of the symbol, in one color.
fn covered(raster: &Raster, module: usize, rows: [usize; 2], columns: [usize; 2]) -> Raster<'static> {
    let inside = |place: usize, [from, to]: [usize; 2]| ((from + 4) * module..(to + 4) * module).contains(&place);
    let width = raster.width();
    let data = (0..width * raster.height())
        .flat_map(|i| match (i % width, i / width) {
            (x, y) if inside(x, columns) && inside(y, rows) => [40, 45, 42],
            (x, y) => raster.pixel(x, y),
        })
        .collect();
    Raster::new(width, raster.height(), data).unwrap()
}

#[test]
fn one_finder_pattern_may_be_covered() {
    for palette in [RCQR1Palette::DARK, RCQR1Palette::LIGHT] {
        for text in ["covered", "https://nercone.dev/", &"https://nercone.dev/".repeat(6)] {
            let options = RCQR1Options { palette, ..RCQR1Options::default() };
            let symbol = RCQR1::from_text_with(text, &options).unwrap();
            let raster = symbol.to_raster(6, 4).unwrap();
            let far = symbol.size() - 7;
            for (row, column) in [(0, 0), (0, far), (far, 0)] {
                for part in [2, 7] {
                    let image = covered(&raster, 6, [row, row + 7], [column, column + part]);
                    let reading = RCQR1::read(&image).unwrap_or_else(|e| panic!("{e}: {text} {row} {column} {part} {palette:?}"));
                    assert_eq!(reading.text().unwrap(), text);
                    assert_eq!(reading.code().modules(), symbol.code().modules());
                }
            }
        }
    }
}

// ISO/IEC 18004: the format information is there twice, so that one copy may be lost.
#[test]
fn one_copy_of_the_format_information_may_be_lost() {
    let mut random = Random(11);
    let code = QRCode::encode(&[QRSegment::byte("format")], QRErrorCorrection::Q, None, None).unwrap();
    for positions in QRCode::format_positions(code.version()).unwrap() {
        for _ in 0..300 {
            let mut modules = code.modules().clone();
            for position in positions {
                modules[position] = random.below(2) == 1;
            }
            assert_eq!(QRCode::decode(&modules).as_ref(), Ok(&code));
        }
    }
}

/// A PNG image of one white pixel, with `extra` chunks before the pixels.
fn pixel_with(extra: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let png = Raster::new(1, 1, vec![255; 3]).unwrap().to_png().unwrap();
    let checksum = |data: &[u8]| {
        !data.iter().fold(u32::MAX, |crc, &byte| (0..8).fold(crc ^ u32::from(byte), |crc, _| crc >> 1 ^ (0xEDB8_8320 & (crc & 1).wrapping_neg())))
    };
    // The signature and the header take 33 bytes.
    let mut out = png[..33].to_vec();
    for (name, data) in extra {
        let content = [&name[..], data].concat();
        out.extend((data.len() as u32).to_be_bytes());
        out.extend(&content);
        out.extend(checksum(&content).to_be_bytes());
    }
    out.extend(&png[33..]);
    out
}

#[test]
fn metadata_does_not_count_as_pixels() {
    let mut text = b"Comment\0".to_vec();
    text.resize(100_000, b'a');
    let raster = Raster::from_png_within(&pixel_with(&[(b"tEXt", text)]), 1).unwrap();
    assert_eq!(raster.data(), [255; 3]);
}

#[test]
fn luma_between_pixels() {
    let luma = Luma::new(2, 2, vec![0, 100, 200, 100]);
    for ((x, y), value) in [((0.5, 0.5), 0.0), ((1.5, 0.5), 100.0), ((1.0, 0.5), 50.0), ((0.5, 1.0), 100.0), ((1.0, 1.0), 100.0), ((-9.0, 9.0), 200.0)] {
        assert_eq!(luma.at(x, y), value);
    }
}

#[test]
fn locator_finds_the_corners() {
    let symbol = RCQR1::from_text("https://nercone.dev/").unwrap();
    let raster = symbol.to_raster(5, 4).unwrap();
    let location = QRLocator::locate(&raster).unwrap().next().unwrap().unwrap();
    assert_eq!((location.size, location.inverted), (25, true));
    for (x, y) in [(0.0, 0.0), (25.0, 0.0), (0.0, 25.0), (25.0, 25.0)] {
        let (u, v) = location.transform.apply(x, y).unwrap();
        assert!((u - (x + 4.0) * 5.0).abs() < 0.5 && (v - (y + 4.0) * 5.0).abs() < 0.5);
    }
}

#[test]
fn readings_tell_where_the_symbol_is() {
    let symbol = RCQR1::from_text("https://nercone.dev/").unwrap();
    let raster = symbol.to_raster(8, 4).unwrap();
    let reading = RCQR1::read(&raster).unwrap();
    let corners = reading.location().unwrap().corners().unwrap();
    let (near, far) = (32.0, 32.0 + 8.0 * symbol.size() as f64);
    for ((x, y), (ex, ey)) in corners.into_iter().zip([(near, near), (far, near), (near, far), (far, far)]) {
        assert!((x - ex).hypot(y - ey) < 1.0, "{x} {y}");
    }
    let colors = symbol.colors().unwrap();
    assert!(RCQR1::read_colors(&colors).unwrap().location().is_none());
}

#[test]
fn malformed_palettes_are_refused() {
    let palette = |colors: Vec<u8>, extra: &[(&[u8; 4], Vec<u8>)]| {
        let mut png = pixel_with(&[&[(b"PLTE", colors)], extra].concat());
        // An indexed image of 8 bits: the color type is the byte after the depth.
        png[25] = 3;
        let header = pixel_with(&[(b"IHDR", png[16..29].to_vec())]);
        png[29..33].copy_from_slice(&header[33 + 8 + 13..33 + 8 + 17]);
        Raster::from_png(&png)
    };
    for colors in [1, 4, 5] {
        assert_eq!(palette(vec![0; colors], &[]), Err(Error::InvalidPNG));
    }
    let alphas = [(b"tRNS", vec![0; 2])];
    assert_eq!(palette(vec![0; 3], &alphas), Err(Error::InvalidPNG));
}

// ISO/IEC 18004: unused capacity is filled with padding codewords.
#[test]
fn blocks_of_zeros_are_no_symbol() {
    for version in [1, 2, 7] {
        for level in QRErrorCorrection::ALL {
            let codewords = vec![0; QRCode::total_codewords(version).unwrap()];
            let modules = QRCode::draw(version, level, 0, &codewords).unwrap();
            assert!(QRCode::decode(&modules).is_err());
            let empty = QRCode::encode(&[], level, Some(version), None).unwrap();
            assert_eq!(QRCode::decode(empty.modules()), Ok(empty));
        }
    }
}

/// Two finder patterns far apart, with a timing pattern between them.
#[test]
fn sizes_no_symbol_has_are_not_searched_for() {
    let (width, height) = (8001usize, 40usize);
    let data = (0..width * height)
        .flat_map(|i| {
            let (x, y) = (i % width, (i / width).wrapping_sub(8));
            let ring = |x: usize| x.abs_diff(3).max(y.abs_diff(3));
            let dark = match x {
                0..=7 => matches!(ring(x), 0 | 1 | 3),
                _ if x + 8 >= width => matches!(ring(width - 1 - x), 0 | 1 | 3),
                _ => y == 6 && x % 2 == 0,
            };
            [if dark { 0 } else { 255 }; 3]
        })
        .collect();
    let raster = Raster::new(width, height, data).unwrap();
    let start = std::time::Instant::now();
    assert!(RCQR1::read(&raster).is_err());
    // It took a minute when the search grew with the distance.
    assert!(start.elapsed().as_secs() < 20);
}

/// ISO/IEC 18004 7.4.9 and 7.4.10: a terminator, zeros up to the next codeword, then EC and 11 in
/// turn. Where more was restored than errors at unknown places could be, little else tells
/// that the content is right.
#[test]
fn what_was_restored_with_erasures_has_its_padding() {
    let (version, level) = (1, QRErrorCorrection::M);
    let mut writer = BitWriter::new();
    QRSegment::byte(*b"abc").write(&mut writer, version).unwrap();
    writer.write(0, 4).unwrap();
    let start = writer.into_bytes();
    let rest = QRCode::data_codewords(version, level).unwrap() - start.len();
    let standard: Vec<u8> = [0xEC, 0x11].into_iter().cycle().take(rest).collect();
    let after_zero = [&[0], &standard[..rest - 1]].concat();
    let other = vec![0x5A; rest];
    for (padding, readable) in [(standard, true), (after_zero, true), (other, false)] {
        let data = [start.clone(), padding].concat();
        let checks = QRCode::REED_SOLOMON.encode_all(&[&data], 10).unwrap();
        let codewords = [&data[..], &checks[0]].concat();
        let clean = QRCode::draw(version, level, 0, &codewords).unwrap();
        assert_eq!(QRCode::decode(&clean).unwrap().data(), b"abc");
        // Six codewords: with two check symbols for protection, four errors can be corrected.
        let mut damaged = clean.clone();
        let mut confidence = Grid::new(clean.size(), QRCode::MAX_CONFIDENCE);
        for &place in &QRCode::data_positions(version).unwrap()[..6 * 8] {
            damaged[place] = !damaged[place];
            confidence[place] = 0;
        }
        let read = QRCode::decode_with_confidence(&damaged, &confidence);
        assert_eq!(read.is_ok(), readable);
        assert!(read.is_err() || read.unwrap().data() == b"abc");
    }
}

#[test]
fn versions_that_do_not_exist_have_no_segments() {
    for version in [0, 41, usize::MAX] {
        assert_eq!(QRSegment::byte(*b"a").write(&mut BitWriter::new(), version), Err(Error::Version));
        assert_eq!(QRSegment::read_all(&[0], version), Err(Error::Version));
        assert_eq!(QRMode::Byte.count_bits(version), None);
    }
    assert_eq!([1, 9, 10, 26, 27, 40].map(|version| QRMode::Numeric.count_bits(version).unwrap()), [10, 10, 12, 12, 14, 14]);
}

/// The powers of 2 repeat after 255.
#[test]
fn roots_of_reed_solomon_codes_repeat() {
    let codes = [usize::MAX % 255, usize::MAX].map(|root| ReedSolomon::new(0x11D, root).encode_all(&[b"data"], 9).unwrap());
    assert_eq!(codes[0], codes[1]);
}
