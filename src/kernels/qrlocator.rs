use mibri::algorithm::RunLength;
use mibri::prelude::*;
use mibri::{Device, Result};

/// Kernels that look for QR codes in the brightness of an image.
///
/// The image is divided into tiles of `tile` pixels. `limits` has, for each,
/// the luma from which (`inverted`) or up to which a pixel is dark.
///
/// A map from modules to pixels is a 3x3 matrix in row order.
pub struct QRLocatorKernels;

impl QRLocatorKernels {
    /// What [`Self::agreeing`] and [`Self::uniformity`] give if a place is at infinity.
    pub const INFINITE: u32 = u32::MAX;
    /// What [`Self::pixels`] gives for a point without a pixel.
    pub const OUTSIDE: u32 = u32::MAX;
    /// The pixels that are searched for finder patterns at once, if a line has no more.
    pub const BAND: usize = 1 << 20;
    /// The largest number by which [`Self::proportions`] multiplies a length.
    pub const MOST_SHARES: usize = 35;

    /// A number that is known when the kernel is compiled.
    fn real<T: Float>(value: f64) -> Expr<T> {
        T::from_f64(value).constant()
    }

    // Tiles

    /// The least and the largest luma of every `step`th pixel of each tile.
    #[kernel(workgroup = 1)]
    pub fn tile_ranges(
        luma: &[u8],
        width: u32,
        height: u32,
        tile: u32,
        step: u32,
        out: &mut [UInt2],
    ) {
        let id = Global::id();
        let (left, top) = (id.x * tile, id.y * tile);
        let (right, bottom) = ((left + tile).min(width), (top + tile).min(height));
        let mut low = 255u32;
        let mut high = 0u32;
        for y in (top.div_ceil(step) * step..bottom).step_by(step) {
            for x in (left.div_ceil(step) * step..right).step_by(step) {
                let value = luma[y * width + x] as u32;
                low = low.min(value);
                high = high.max(value);
            }
        }
        out[id.y * Global::size().x + id.x] = uint2(low, high);
    }

    /// The limit of each tile, by the brightness in it and in those around it.
    ///
    /// `ways` tells how far the limit is from the darkest value, by the
    /// difference between it and the background. Tiles with a difference
    /// below `contrast` have no dark pixels.
    #[kernel]
    pub fn tile_limits(
        ranges: &[UInt2],
        ways: &[i32],
        contrast: u32,
        inverted: u32,
        out: &mut [i32],
    ) {
        let (id, tiles) = (Global::id(), Global::size());
        let mut low = 255u32;
        let mut high = 0u32;
        for row in id.y.max(1) - 1..(id.y + 2).min(tiles.y) {
            for column in id.x.max(1) - 1..(id.x + 2).min(tiles.x) {
                let range = ranges[row * tiles.x + column];
                low = low.min(range.x);
                high = high.max(range.y);
            }
        }
        // Tiles between the pixels that were looked at can be without any.
        let difference = if high > low { high - low } else { 0 };
        let limit = if difference < contrast {
            if inverted == 1 { 256 } else { -1 }
        } else if inverted == 1 {
            low as i32 + ways[difference]
        } else {
            high as i32 - ways[difference]
        };
        out[id.y * tiles.x + id.x] = limit;
    }

    // Lines

    /// The row that a line of a search looks at: every `step`th one, or, for
    /// `others`, those between them.
    #[function]
    fn row_of(line: u32, step: u32, others: u32) -> u32 {
        let middle = step / 2;
        // With a step of 1 there are no others.
        let each = (step - 1).max(1);
        let place = line % each;
        let between = line / each * step + place + if place >= middle { 1 } else { 0 };
        if others == 1 {
            between
        } else {
            middle + line * step
        }
    }

    /// Whether each pixel of the lines from `first` on is dark ([`Self::row_of`]
    /// tells their rows): one tile of a line at once.
    ///
    /// Bit 0 is set for a dark pixel. Bit 1 differs between a line and the
    /// next, so that a run of equal values ends with its line.
    #[kernel(workgroup = 1)]
    pub fn darken(
        luma: &[u8],
        limits: &[i32],
        width: u32,
        tile: u32,
        #[constant] inverted: bool,
        step: u32,
        others: u32,
        first: u32,
        out: &mut [u8],
    ) {
        let id = Global::id();
        let y = QRLocatorKernels::row_of(first + id.y, step, others);
        let limit = limits[y / tile * Global::size().x + id.x];
        let (from, to) = (y * width, id.y * width);
        // Bytes are enough for all that is done for each pixel. A limit beyond them has none dark.
        let bound = limit.clamp(0, 255) as u8;
        let light = (id.y & 1) << 1;
        let dark = if limit == bound as i32 {
            light | 1
        } else {
            light
        } as u8;
        let light = light as u8;
        let left = id.x * tile;
        for x in left..(left + tile).min(width) {
            let value = luma[from + x];
            let is_dark = if inverted {
                value >= bound
            } else {
                value <= bound
            };
            out[to + x] = is_dark.select(dark, light);
        }
    }

    /// Whether each run and the four after it can have the proportions
    /// 1:1:3:1:1 of a finder pattern, in lines of `width` pixels (0 or 1).
    /// The first of them has to be dark.
    ///
    /// `starts` has the first pixel of each run, and `values` what its pixels
    /// are ([`Self::darken`]). The ends of runs are up to half a pixel from the
    /// edges between dark and light. So this is 0 where the runs are less than
    /// `least` pixels long together, or have lengths that would not fit if each
    /// were one more or less.
    #[kernel]
    pub fn proportions(width: u32, least: u32, starts: &[u32], values: &[u8], out: &mut [u8]) {
        let i = Global::id().x;
        let (begin, b, c) = (starts[i], starts[i + 1], starts[i + 2]);
        let (d, last, end) = (starts[i + 3], starts[i + 4], starts[i + 5]);
        let line_end = (begin / width + 1) * width;
        // The last run of all ends with its line.
        let end = if i + 5 < starts.len() { end } else { line_end };
        // A module is a seventh of the total, and may differ by 3/5 of itself: so a side has 2 to 8
        // shares of 35, and the middle, for which twice as much is allowed, 9 to 21.
        let total = end - begin;
        let shares = QRLocatorKernels::MOST_SHARES as u32;
        let has = |length: Expr<u32>, least: u32, most: u32| {
            (shares * (length + 1) >= least * (total - 1))
                & (shares * (length - 1) <= most * (total + 1))
        };
        let fits = has(b - begin, 2, 8)
            & has(c - b, 2, 8)
            & has(d - c, 9, 21)
            & has(last - d, 2, 8)
            & has(end - last, 2, 8)
            & (total >= least)
            & (last < line_end);
        out[i] = values[i] & if fits { 1 } else { 0 };
    }

    // Places

    /// Where a map takes a point, and what it is divided by, which is 0 for infinity.
    #[function]
    fn apply<T: Float>(maps: &[T], map: u32, x: T, y: T) -> (T, T, T) {
        let m = map * 9;
        let (px, py, w) = Language::precise(|| {
            let w = maps[m + 6] * x + maps[m + 7] * y + maps[m + 8];
            (
                (maps[m] * x + maps[m + 1] * y + maps[m + 2]) / w,
                (maps[m + 3] * x + maps[m + 4] * y + maps[m + 5]) / w,
                w,
            )
        });
        let zero = QRLocatorKernels::real::<T>(0.0);
        // Not a number is no number at least as large.
        let finite = w.abs() >= QRLocatorKernels::real::<T>(1e-12);
        (px, py, if finite { w } else { zero })
    }

    /// The pixel before a place on an axis of `size` pixels, the one after
    /// it, and how far the place is between their centers.
    #[function]
    fn between<T: Float>(place: T, size: u32) -> (u32, u32, T) {
        let last = (size - 1) as T;
        let place = (place - QRLocatorKernels::real::<T>(0.5))
            .clamp(QRLocatorKernels::real::<T>(0.0), last);
        let whole = place as u32;
        (whole, (whole + 1).min(size - 1), place - whole as T)
    }

    /// The brightness at a place, interpolated between the centers of pixels.
    #[function]
    fn brightness<T: Float>(luma: &[u8], width: u32, height: u32, x: T, y: T) -> T {
        let (left, right, dx) = QRLocatorKernels::between::<T>(x, width);
        let (top, bottom, dy) = QRLocatorKernels::between::<T>(y, height);
        let (top, bottom) = (top * width, bottom * width);
        Language::precise(|| {
            let a = luma[top + left] as T;
            let above = a + (luma[top + right] as T - a) * dx;
            let b = luma[bottom + left] as T;
            let below = b + (luma[bottom + right] as T - b) * dx;
            above + (below - above) * dy
        })
    }

    /// The brightness at a place, and whether it is dark. Outside the image nothing is.
    #[function]
    fn look<T: Float>(
        luma: &[u8],
        limits: &[i32],
        width: u32,
        height: u32,
        tile: u32,
        inverted: u32,
        x: T,
        y: T,
    ) -> (T, bool) {
        let zero = QRLocatorKernels::real::<T>(0.0);
        let inside = x >= zero && y >= zero && x < width as T && y < height as T;
        let (column, row) = (x as u32 / tile, y as u32 / tile);
        let limit = limits[row * width.div_ceil(tile) + column] as T;
        let value = QRLocatorKernels::brightness::<T>(luma, width, height, x, y);
        let dark = if inverted == 1 {
            value >= limit
        } else {
            value <= limit
        };
        (value, inside && dark)
    }

    /// How many `places` around each of `centers` are as dark as they
    /// should be (1 in `expected`), through the map of the same number or
    /// the only one. The count is not exact where fewer than `least` are.
    #[kernel(workgroup = 1)]
    pub fn agreeing<T: Float>(
        luma: &[u8],
        limits: &[i32],
        width: u32,
        height: u32,
        tile: u32,
        inverted: u32,
        maps: &[T],
        centers: &[T],
        places: &[T],
        expected: &[u8],
        least: u32,
        out: &mut [u32],
    ) {
        let i = Global::id().x;
        let map = if maps.len() == 9 { 0 } else { i };
        let (x, y) = (centers[i * 2], centers[i * 2 + 1]);
        let total = expected.len();
        let mut misses = 0u32;
        let mut finite = true;
        for place in 0..total {
            let (px, py, w) = QRLocatorKernels::apply::<T>(
                maps,
                map,
                x + places[place * 2],
                y + places[place * 2 + 1],
            );
            if w == QRLocatorKernels::real::<T>(0.0) {
                finite = false;
                break;
            }
            let (_, dark) =
                QRLocatorKernels::look::<T>(luma, limits, width, height, tile, inverted, px, py);
            if dark != (expected[place] == 1) {
                misses += 1;
                if total - misses < least {
                    break;
                }
            }
        }
        out[i] = if finite { total - misses } else { 0xFFFF_FFFF };
    }

    /// Whether each place is dark through `map` (0 or 1; 2 for one at infinity).
    #[kernel]
    pub fn darks<T: Float>(
        luma: &[u8],
        limits: &[i32],
        width: u32,
        height: u32,
        tile: u32,
        inverted: u32,
        map: &[T],
        places: &[T],
        out: &mut [u8],
    ) {
        let i = Global::id().x;
        let (x, y, w) = QRLocatorKernels::apply::<T>(map, 0, places[i * 2], places[i * 2 + 1]);
        let (_, dark) =
            QRLocatorKernels::look::<T>(luma, limits, width, height, tile, inverted, x, y);
        let dark = if dark { 1u32 } else { 0u32 };
        out[i] = if w == QRLocatorKernels::real::<T>(0.0) {
            2
        } else {
            dark
        } as u8;
    }

    /// Through each map, the brightness at each place times its number in
    /// `signs`, added up; not a number if a place is at infinity.
    #[kernel(workgroup = 1)]
    pub fn contrasts<T: Float>(
        luma: &[u8],
        width: u32,
        height: u32,
        maps: &[T],
        places: &[T],
        signs: &[T],
        out: &mut [T],
    ) {
        let i = Global::id().x;
        let mut total = QRLocatorKernels::real::<T>(0.0);
        for place in 0..signs.len() {
            let (x, y, w) =
                QRLocatorKernels::apply::<T>(maps, i, places[place * 2], places[place * 2 + 1]);
            let value = QRLocatorKernels::brightness::<T>(luma, width, height, x, y);
            let value = if w == QRLocatorKernels::real::<T>(0.0) {
                QRLocatorKernels::real::<T>(f64::NAN)
            } else {
                value
            };
            total = Language::precise(|| total + signs[place] * value);
        }
        out[i] = total;
    }

    /// Through each map, how many points of the modules in the fourth
    /// quarter of a symbol of `size` modules are as dark as the center of
    /// their module. Every `step`th module is looked at. The count is not
    /// exact where fewer than `least` are.
    #[kernel(workgroup = 1)]
    pub fn uniformity<T: Float>(
        luma: &[u8],
        limits: &[i32],
        width: u32,
        height: u32,
        tile: u32,
        inverted: u32,
        maps: &[T],
        size: u32,
        step: u32,
        least: u32,
        out: &mut [u32],
    ) {
        let i = Global::id().x;
        let first = size / 2;
        let across = (size - first).div_ceil(step);
        let total = across * across * 4;
        let mut misses = 0u32;
        let mut finite = true;
        // From the last module on: maps differ the most there.
        for number in (0..across * across).rev() {
            let row = first + number / across * step;
            let column = first + number % across * step;
            let mut center = false;
            #[unroll]
            for (point, dx, dy) in [
                (0, 0.5, 0.5),
                (1, 0.15, 0.15),
                (2, 0.85, 0.15),
                (3, 0.15, 0.85),
                (4, 0.85, 0.85),
            ] {
                let (x, y, w) = QRLocatorKernels::apply::<T>(
                    maps,
                    i,
                    column as T + QRLocatorKernels::real::<T>(dx),
                    row as T + QRLocatorKernels::real::<T>(dy),
                );
                finite &= w != QRLocatorKernels::real::<T>(0.0);
                let (_, dark) =
                    QRLocatorKernels::look::<T>(luma, limits, width, height, tile, inverted, x, y);
                if point == 0 {
                    center = dark;
                } else {
                    misses += if dark == center { 0 } else { 1 };
                }
            }
            if !finite || total - misses < least {
                break;
            }
        }
        out[i] = if finite { total - misses } else { 0xFFFF_FFFF };
    }

    // Colors

    /// The number of the pixel under each of some points of each module, for
    /// `across` x `across` modules that begin `margin` before the symbol.
    ///
    /// `points` has their places in a module. A point outside the image has
    /// no pixel, or, if `clamped`, that nearest to it; one at infinity has none.
    #[kernel]
    pub fn pixels<T: Float>(
        #[constant] clamped: bool,
        width: u32,
        height: u32,
        map: &[T],
        across: u32,
        margin: u32,
        points: &[T],
        out: &mut [u32],
    ) {
        let i = Global::id().x;
        let count = points.len() / 2;
        let (point, module) = (i % count, i / count);
        let x = (module % across) as T - margin as T + points[point * 2];
        let y = (module / across) as T - margin as T + points[point * 2 + 1];
        let (x, y, w) = QRLocatorKernels::apply::<T>(map, 0, x, y);
        let zero = QRLocatorKernels::real::<T>(0.0);
        // Numbers below 0 become 0.
        let (column, row) = ((x as u32).min(width - 1), (y as u32).min(height - 1));
        let mut inside = w != zero;
        if !clamped {
            inside &= x >= zero && y >= zero && x < width as T && y < height as T;
        }
        out[i] = if inside {
            row * width + column
        } else {
            0xFFFF_FFFF
        };
    }

    /// Adds to the color of each module the mean of what is left of the
    /// `points` pixels under it. `under` has their numbers.
    #[kernel]
    pub fn spread<T: Float>(rest: &[T], under: &[u32], points: u32, colors: &mut [T]) {
        let id = Global::id();
        let mut total = QRLocatorKernels::real::<T>(0.0);
        let mut count = QRLocatorKernels::real::<T>(0.0);
        for i in 0..points {
            let pixel = under[id.y * points + i];
            if pixel != 0xFFFF_FFFF {
                total += rest[pixel * 3 + id.x];
                count += QRLocatorKernels::real::<T>(1.0);
            }
        }
        let at = id.y * 3 + id.x;
        let color = colors[at] + total / count.max(QRLocatorKernels::real::<T>(1.0));
        colors[at] = color.clamp(
            QRLocatorKernels::real::<T>(0.0),
            QRLocatorKernels::real::<T>(255.0),
        );
    }

    /// What each pixel shows beyond the colors of the modules it covers:
    /// those in `over[starts[i]..starts[i + 1]]` for pixel i, each as often as it has points there.
    #[kernel]
    pub fn remain<T: Float>(
        seen: &[u8],
        colors: &[T],
        over: &[u32],
        starts: &[u32],
        rest: &mut [T],
    ) {
        let id = Global::id();
        let (first, end) = (starts[id.y], starts[id.y + 1]);
        let count = (end - first) as T;
        let at = id.y * 3 + id.x;
        let mut left = seen[at] as T;
        for i in first..end {
            let color = colors[over[i] * 3 + id.x];
            left = Language::precise(|| left - color / count);
        }
        rest[at] = left;
    }

    #[allow(dead_code)] // Only the build script calls it.
    pub fn rehearse<T: Float>(device: &Device) -> Result<()> {
        let (bytes, out) = (device.buffer::<u8>(3)?, device.buffer::<u8>(3)?);
        let (words, counts) = (device.buffer::<u32>(2)?, device.buffer::<u32>(1)?);
        let ranges = device.buffer::<UInt2>(1)?;
        let (limits, ways) = (device.buffer::<i32>(1)?, device.buffer::<i32>(256)?);
        let (map, values) = (device.buffer::<T>(9)?, device.buffer::<T>(3)?);
        device.run(Self::tile_ranges(&bytes, 1, 1, 1, 1, &ranges), [1, 1])?;
        device.run(Self::tile_limits(&ranges, &ways, 1, 0, &limits), [1, 1])?;
        for inverted in [false, true] {
            device.run(
                Self::darken(&bytes, &limits, 1, 1, inverted, 1, 0, 0, &out),
                [1, 1],
            )?;
        }
        // Mibri has other kernels for whole words than for other lengths, and for much than for little.
        for length in [4, 5, Self::BAND, Self::BAND - 1] {
            let runs = device.buffer::<u32>(length)?;
            let (dark, kinds) = (device.buffer::<u8>(length)?, device.buffer::<u8>(length)?);
            let mut commands = device.commands();
            RunLength::encode(&mut commands, &dark, &runs, &kinds, &counts)?;
            commands.submit()?;
        }
        let proportions = Self::proportions(1, 1, &words, &bytes, &out);
        device.run(proportions, 1)?;
        let agreeing = Self::agreeing(
            &bytes, &limits, 1, 1, 1, 0, &map, &map, &map, &bytes, 0, &counts,
        );
        device.run(agreeing, 1)?;
        let darks = Self::darks(&bytes, &limits, 1, 1, 1, 0, &map, &map, &out);
        device.run(darks, 1)?;
        let contrasts = Self::contrasts(&bytes, 1, 1, &map, &map, &map, &values);
        device.run(contrasts, 1)?;
        let uniformity = Self::uniformity(&bytes, &limits, 1, 1, 1, 0, &map, 1, 1, 0, &counts);
        device.run(uniformity, 1)?;
        for clamped in [false, true] {
            let pixels = Self::pixels(clamped, 1, 1, &map, 1, 1, &map, &counts);
            device.run(pixels, 1)?;
        }
        device.run(Self::spread(&map, &words, 1, &values), [3, 1])?;
        device.run(Self::remain(&bytes, &map, &words, &words, &values), [3, 1])?;
        Ok(())
    }
}
