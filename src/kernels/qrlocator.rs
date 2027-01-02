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
    pub const BAND: usize = 1 << 17;
    /// The pixels of a line that [`Self::crossings`] looks at together.
    const CHANGES: u32 = 16;
    /// How far a run may be from the length it should have, in modules.
    pub const SLACK: f64 = 0.6;
    /// The largest number by which [`Self::crossings`] multiplies a length.
    pub const MOST_SHARES: usize = 35;

    /// A number that is known when the kernel is compiled.
    fn real<T: Float>(value: f64) -> Expr<T> {
        Expr::new(T::from_f64(value))
    }

    /// The number of parts of this length that hold `size` elements.
    #[function]
    fn parts(size: u32, length: u32) -> u32 {
        (size + length - 1) / length
    }

    // Tiles

    /// The least and the largest luma of every `step`th pixel of each tile.
    #[kernel]
    pub fn tile_ranges(luma: &[u8], width: u32, height: u32, tile: u32, step: u32, out: &mut [UInt2]) {
        let id = Grid::id();
        let (left, top) = (id.x * tile, id.y * tile);
        let (right, bottom) = ((left + tile).min(width), (top + tile).min(height));
        let mut low = 255u32;
        let mut high = 0u32;
        for row in QRLocatorKernels::parts(top, step)..QRLocatorKernels::parts(bottom, step) {
            for column in QRLocatorKernels::parts(left, step)..QRLocatorKernels::parts(right, step) {
                let value = luma[row * step * width + column * step] as u32;
                low = low.min(value);
                high = high.max(value);
            }
        }
        out[id.y * Grid::size().x + id.x] = Vector2::of(low, high);
    }

    /// The limit of each tile, by the brightness in it and in those around it.
    ///
    /// `ways` tells how far the limit is from the darkest value, by the
    /// difference between it and the background. Tiles with a difference
    /// below `contrast` have no dark pixels.
    #[kernel]
    pub fn tile_limits(ranges: &[UInt2], ways: &[i32], contrast: u32, inverted: u32, out: &mut [i32]) {
        let (id, tiles) = (Grid::id(), Grid::size());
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
        let between = line / each * step + place + if place >= middle { 1u32 } else { 0 };
        if others == 1 { between } else { middle + line * step }
    }

    /// The elements for each line in the memory of [`Self::crossings`]: its pixels with one
    /// before and one after them, in whole groups.
    pub const fn line_length(width: usize) -> usize {
        (width / Self::CHANGES as usize + 2) * Self::CHANGES as usize
    }

    /// The most finder patterns that can begin in a line.
    pub const fn line_room(width: usize) -> usize {
        width / 2 + 1
    }

    /// Looks for runs of dark and light pixels with the proportions 1:1:3:1:1 of a finder
    /// pattern in the lines from `first` on ([`Self::row_of`] tells their rows).
    ///
    /// Each line gets [`Self::line_room`] groups of six numbers in `found`: where the five
    /// runs begin in the line, and where the last one ends. `counts` has how many of them
    /// there are. `dark` and `starts` are memory with [`Self::line_length`] elements for
    /// each line.
    ///
    /// The ends of runs are up to half a pixel from the edges between dark and light. So
    /// the runs are left out where they are less than `least` pixels long together, or have
    /// lengths that would not fit if each were one more or less, and then where the edges,
    /// by the brightness beside them, are clearly in other places.
    #[kernel]
    pub fn crossings(
        luma: &[u8],
        limits: &[i32],
        width: u32,
        tile: u32,
        #[constant] inverted: bool,
        step: u32,
        others: u32,
        first: u32,
        least: u32,
        dark: &mut [u8],
        starts: &mut [u32],
        found: &mut [u32],
        counts: &mut [u32],
    ) {
        let line = Grid::id().x;
        let y = QRLocatorKernels::row_of(first + line, step, others);
        let from = y * width;
        let changes = QRLocatorKernels::CHANGES;
        let groups = width / changes + 1;
        let to = line * ((groups + 1) * changes);
        let pixels = to + 1;
        let tiles = QRLocatorKernels::parts(width, tile);
        for column in 0..tiles {
            let limit = limits[y / tile * tiles + column];
            // Bytes are enough for all that is done for each pixel. A limit beyond them has none dark.
            let bound = limit.clamp(0, 255) as u8;
            let some = (limit == bound as i32).select(1u8, 0u8);
            let left = column * tile;
            for x in left..(left + tile).min(width) {
                let value = luma[from + x];
                let is_dark = if inverted { value >= bound } else { value <= bound };
                dark[pixels + x] = is_dark.select(some, 0u8);
            }
        }
        // No run ends before the first pixel, and the last one does after the last pixel.
        dark[to] = dark[pixels];
        let end = dark[pixels + width - 1] ^ 1;
        for x in width..groups * changes {
            dark[pixels + x] = end;
        }

        // Where each run begins, and the end of the last one. Each place is written, and the
        // next one over it unless a run begins there: nothing depends on what the pixels are.
        starts[to] = 0;
        let mut ends = 1u32;
        for group in 0..groups {
            let start = group * changes;
            // Most groups have no change, which is seen sooner for all of their pixels at once.
            let mut any = 0u8;
            #[unroll]
            for i in 0..changes {
                any |= dark[pixels + start + i] ^ dark[to + start + i];
            }
            if any != 0 {
                #[unroll]
                for i in 0..changes {
                    starts[to + ends] = start + i;
                    ends += (dark[pixels + start + i] ^ dark[to + start + i]) as u32;
                }
            }
        }

        // Every other run is dark, and the first of five has to be.
        let base = to + (dark[pixels] ^ 1) as u32;
        let windows = (ends.max(4) - 4 - (base - to).min(ends.max(4) - 4)) / 2;
        let shares = QRLocatorKernels::MOST_SHARES as u32;
        // A module is a seventh of the total, and may differ by 3/5 of itself: so a side has 2 to 8
        // shares of 35, and the middle, for which twice as much is allowed, 9 to 21.
        // The shortest and the longest side stand for all four.
        let fits_in = |least_length: Expr<u32>, most_length: Expr<u32>, total: Expr<u32>, least: u32, most: u32| {
            (shares * (least_length + 1)).ge(least * (total - 1)) & (shares * (most_length - 1)).le(most * (total + 1))
        };
        let fits = pixels;
        for window in 0..windows {
            let i = base + window * 2;
            let (a, b, c, d, e, end) = (starts[i], starts[i + 1], starts[i + 2], starts[i + 3], starts[i + 4], starts[i + 5]);
            let total = end - a;
            let middle = d - c;
            let (shortest, longest) = ((b - a).min(c - b).min((e - d).min(end - e)), (b - a).max(c - b).max((e - d).max(end - e)));
            let fit = total.ge(least) & fits_in(middle, middle, total, 9, 21) & fits_in(shortest, longest, total, 2, 8);
            dark[fits + window] = fit.select(1u8, 0u8);
        }
        // Each group of numbers begins as the place of its runs in `starts`, written like those.
        let room = line * (width / 2 + 1);
        let mut count = 0u32;
        for window in 0..windows {
            found[(room + count) * 6] = base + window * 2;
            count += dark[fits + window] as u32;
        }

        // The edges between pixels tell more. Numbers of 32 bits are not exact, so this has some
        // room, and whoever takes the results compares them once more.
        let limits_from = y / tile * tiles;
        let edge = |x: Expr<u32>| -> Expr<f32> {
            let (before, after) = (luma[from + x - 1] as i32, luma[from + x] as i32);
            let way = (limits[limits_from + x / tile] - before) as f32 / (after - before) as f32;
            let way = before.eq(after).select(0.5f32, way.clamp(0.0, 1.0));
            (x.eq(0) | x.ge(width)).select(0.0f32, way - 0.5)
        };
        let mut kept = 0u32;
        for number in 0..count {
            let runs = found[(room + number) * 6];
            let (a, b, c, d, e, end) = (starts[runs], starts[runs + 1], starts[runs + 2], starts[runs + 3], starts[runs + 4], starts[runs + 5]);
            let (from_a, from_b, from_c, from_d, from_e, from_end) = (edge(a), edge(b), edge(c), edge(d), edge(e), edge(end));
            let module = ((end - a) as f32 + (from_end - from_a)) / 7.0;
            let slack = module * (QRLocatorKernels::SLACK as f32 + 0.001) + 0.01;
            let side = |from: Expr<u32>, to: Expr<u32>, change: Expr<f32>| ((to - from) as f32 + change - module).abs().lt(slack);
            let middle = ((d - c) as f32 + (from_d - from_c) - module * 3.0).abs().lt(slack * 2.0);
            let fit = side(a, b, from_b - from_a) & side(b, c, from_c - from_b) & middle & side(d, e, from_e - from_d) & side(e, end, from_end - from_e);
            let place = (room + kept) * 6;
            found[place] = a;
            found[place + 1] = b;
            found[place + 2] = c;
            found[place + 3] = d;
            found[place + 4] = e;
            found[place + 5] = end;
            kept += fit.select(1u32, 0u32);
        }
        counts[line] = kept;
    }

    // Places

    /// Where a map takes a point, and what it is divided by, which is 0 for infinity.
    #[function]
    fn apply<T: Float>(maps: &[T], map: u32, x: T, y: T) -> (T, T, T) {
        let m = map * 9;
        let w = maps[m + 6] * x + maps[m + 7] * y + maps[m + 8];
        let px = (maps[m] * x + maps[m + 1] * y + maps[m + 2]) / w;
        let py = (maps[m + 3] * x + maps[m + 4] * y + maps[m + 5]) / w;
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
        let place = (place - QRLocatorKernels::real::<T>(0.5)).clamp(QRLocatorKernels::real::<T>(0.0), last);
        let whole = place as u32;
        (whole, (whole + 1).min(size - 1), place - whole as T)
    }

    /// The brightness at a place, interpolated between the centers of pixels.
    #[function]
    fn brightness<T: Float>(luma: &[u8], width: u32, height: u32, x: T, y: T) -> T {
        let (left, right, dx) = QRLocatorKernels::between::<T>(x, width);
        let (top, bottom, dy) = QRLocatorKernels::between::<T>(y, height);
        let (top, bottom) = (top * width, bottom * width);
        let a = luma[top + left] as T;
        let above = a + (luma[top + right] as T - a) * dx;
        let b = luma[bottom + left] as T;
        let below = b + (luma[bottom + right] as T - b) * dx;
        above + (below - above) * dy
    }

    /// The brightness at a place, and whether it is dark. Outside the image nothing is.
    #[function]
    fn look<T: Float>(luma: &[u8], limits: &[i32], width: u32, height: u32, tile: u32, inverted: u32, x: T, y: T) -> (T, bool) {
        let zero = QRLocatorKernels::real::<T>(0.0);
        let inside = x >= zero && y >= zero && x < width as T && y < height as T;
        let (column, row) = (x as u32 / tile, y as u32 / tile);
        let limit = limits[row * QRLocatorKernels::parts(width, tile) + column] as T;
        let value = QRLocatorKernels::brightness::<T>(luma, width, height, x, y);
        let dark = if inverted == 1 { value >= limit } else { value <= limit };
        (value, inside && dark)
    }

    /// How many `places` around each of `centers` are as dark as they
    /// should be (1 in `expected`), through the map of the same number or
    /// the only one. The count is not exact where fewer than `least` are.
    #[kernel]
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
        let i = Grid::id().x;
        let map = if maps.len() == 9 { 0 } else { i };
        let (x, y) = (centers[i * 2], centers[i * 2 + 1]);
        let total = expected.len();
        let mut misses = 0u32;
        let mut finite = true;
        for place in 0..total {
            let (px, py, w) = QRLocatorKernels::apply::<T>(maps, map, x + places[place * 2], y + places[place * 2 + 1]);
            if w == QRLocatorKernels::real::<T>(0.0) {
                finite = false;
                break;
            }
            let (_, dark) = QRLocatorKernels::look::<T>(luma, limits, width, height, tile, inverted, px, py);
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
    pub fn darks<T: Float>(luma: &[u8], limits: &[i32], width: u32, height: u32, tile: u32, inverted: u32, map: &[T], places: &[T], out: &mut [u8]) {
        let i = Grid::id().x;
        let (x, y, w) = QRLocatorKernels::apply::<T>(map, 0, places[i * 2], places[i * 2 + 1]);
        let (_, dark) = QRLocatorKernels::look::<T>(luma, limits, width, height, tile, inverted, x, y);
        let dark = if dark { 1u32 } else { 0u32 };
        out[i] = if w == QRLocatorKernels::real::<T>(0.0) { 2 } else { dark } as u8;
    }

    /// Through each map, the brightness at each place times its number in
    /// `signs`, added up; not a number if a place is at infinity.
    #[kernel]
    pub fn contrasts<T: Float>(luma: &[u8], width: u32, height: u32, maps: &[T], places: &[T], signs: &[T], out: &mut [T]) {
        let i = Grid::id().x;
        let mut total = QRLocatorKernels::real::<T>(0.0);
        for place in 0..signs.len() {
            let (x, y, w) = QRLocatorKernels::apply::<T>(maps, i, places[place * 2], places[place * 2 + 1]);
            let value = QRLocatorKernels::brightness::<T>(luma, width, height, x, y);
            let value = if w == QRLocatorKernels::real::<T>(0.0) { QRLocatorKernels::real::<T>(f64::NAN) } else { value };
            total = total + signs[place] * value;
        }
        out[i] = total;
    }

    /// Through each map, how many points of the modules in the fourth
    /// quarter of a symbol of `size` modules are as dark as the center of
    /// their module. Every `step`th module is looked at. The count is not
    /// exact where fewer than `least` are.
    #[kernel]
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
        let i = Grid::id().x;
        let first = size / 2;
        let across = QRLocatorKernels::parts(size - first, step);
        let total = across * across * 4;
        let mut misses = 0u32;
        let mut finite = true;
        // From the last module on: maps differ the most there.
        for back in 0..across * across {
            let number = across * across - 1 - back;
            let row = first + number / across * step;
            let column = first + number % across * step;
            let mut center = false;
            #[unroll]
            for (point, dx, dy) in [(0, 0.5, 0.5), (1, 0.15, 0.15), (2, 0.85, 0.15), (3, 0.15, 0.85), (4, 0.85, 0.85)] {
                let (x, y, w) =
                    QRLocatorKernels::apply::<T>(maps, i, column as T + QRLocatorKernels::real::<T>(dx), row as T + QRLocatorKernels::real::<T>(dy));
                finite &= w != QRLocatorKernels::real::<T>(0.0);
                let (_, dark) = QRLocatorKernels::look::<T>(luma, limits, width, height, tile, inverted, x, y);
                if point == 0 {
                    center = dark;
                } else {
                    if dark != center {
                        misses += 1;
                    }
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
    pub fn pixels<T: Float>(#[constant] clamped: bool, width: u32, height: u32, map: &[T], across: u32, margin: u32, points: &[T], out: &mut [u32]) {
        let i = Grid::id().x;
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
        out[i] = if inside { row * width + column } else { 0xFFFF_FFFF };
    }

    /// Adds to the color of each module the mean of what is left of the
    /// `points` pixels under it. `under` has their numbers.
    #[kernel]
    pub fn spread<T: Float>(rest: &[T], under: &[u32], points: u32, colors: &mut [T]) {
        let id = Grid::id();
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
        colors[at] = color.clamp(QRLocatorKernels::real::<T>(0.0), QRLocatorKernels::real::<T>(255.0));
    }

    /// What each pixel shows beyond the colors of the modules it covers:
    /// those in `over[starts[i]..starts[i + 1]]` for pixel i, each as often as it has points there.
    #[kernel]
    pub fn remain<T: Float>(seen: &[u8], colors: &[T], over: &[u32], starts: &[u32], rest: &mut [T]) {
        let id = Grid::id();
        let (first, end) = (starts[id.y], starts[id.y + 1]);
        let count = (end - first) as T;
        let at = id.y * 3 + id.x;
        let mut left = seen[at] as T;
        for i in first..end {
            let color = colors[over[i] * 3 + id.x];
            left = left - color / count;
        }
        rest[at] = left;
    }

    #[allow(dead_code)] // Only the build script calls it.
    pub fn rehearse<T: Float>(device: &Device) -> Result<()> {
        let (bytes, out) = (device.buffer::<u8>(3)?, device.buffer::<u8>(3)?);
        let (words, counts, starts) = (device.buffer::<u32>(2)?, device.buffer::<u32>(1)?, device.buffer::<u32>(2)?);
        let ranges = device.buffer::<UInt2>(1)?;
        let (limits, ways) = (device.buffer::<i32>(1)?, device.buffer::<i32>(256)?);
        let (map, values) = (device.buffer::<T>(9)?, device.buffer::<T>(3)?);
        device.run(Self::tile_ranges(&bytes, 1, 1, 1, 1, &ranges), [1, 1])?;
        device.run(Self::tile_limits(&ranges, &ways, 1, 0, &limits), [1, 1])?;
        for inverted in [false, true] {
            device.run(Self::crossings(&bytes, &limits, 1, 1, inverted, 1, 0, 0, 1, &out, &starts, &words, &counts), 1)?;
        }
        let agreeing = Self::agreeing(&bytes, &limits, 1, 1, 1, 0, &map, &map, &map, &bytes, 0, &counts);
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
