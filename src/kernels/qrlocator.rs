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
    /// What [`Self::pixels`] gives for a point outside the image.
    pub const OUTSIDE: u32 = u32::MAX;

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

    #[function]
    fn is_dark(value: i32, limit: i32, inverted: u32) -> bool {
        if inverted == 1 {
            value >= limit
        } else {
            value <= limit
        }
    }

    /// Where the brightness passes `limit` between the centers of two
    /// neighboring pixels with these values, as a share of the way.
    #[function]
    fn crossing<T: Float>(limit: i32, before: i32, after: i32) -> T {
        let way = (limit - before) as T / (after - before) as T;
        let way = way.clamp(
            QRLocatorKernels::real::<T>(0.0),
            QRLocatorKernels::real::<T>(1.0),
        );
        if before == after {
            QRLocatorKernels::real::<T>(0.5)
        } else {
            way
        }
    }

    /// The module size if five runs have the proportions 1:1:3:1:1 of a
    /// finder pattern, and 0 if not.
    #[function]
    fn module_of<T: Float>(a: T, b: T, c: T, d: T, e: T, least: T) -> T {
        // A processor that rounds a product and a sum once would decide otherwise at the limit.
        let (module, fits) = Language::precise(|| {
            let module = (a + b + c + d + e) / QRLocatorKernels::real::<T>(7.0);
            let slack = module * QRLocatorKernels::real::<T>(0.6);
            let fits = (a - module).abs() < slack
                && (b - module).abs() < slack
                && (d - module).abs() < slack
                && (e - module).abs() < slack
                && (c - module * QRLocatorKernels::real::<T>(3.0)).abs()
                    < slack * QRLocatorKernels::real::<T>(2.0);
            (module, fits)
        });
        if fits && module >= least {
            module
        } else {
            QRLocatorKernels::real::<T>(0.0)
        }
    }

    /// The center of a finder pattern on the horizontal or vertical line
    /// through (x, y), and its module size (0 for none) along that line.
    #[function]
    fn cross<T: Float>(
        luma: &[u8],
        limits: &[i32],
        width: u32,
        height: u32,
        tile: u32,
        inverted: u32,
        x: i32,
        y: i32,
        #[constant] vertical: bool,
        longest: T,
        least: T,
    ) -> (T, T) {
        let columns = width.div_ceil(tile);
        // Where the line begins in the image, how far its pixels are apart, and how many there are.
        let (first, step, count, start) = if vertical {
            (x as u32, width, height as i32, y)
        } else {
            (y as u32 * width, 1u32, width as i32, x)
        };
        let limit_at = |at| {
            if vertical {
                limits[at as u32 / tile * columns + x as u32 / tile]
            } else {
                limits[y as u32 / tile * columns + at as u32 / tile]
            }
        };
        let mut edges = [QRLocatorKernels::real::<T>(0.0); 6];
        let here = luma[first + start as u32 * step] as i32;
        let mut good = QRLocatorKernels::is_dark(here, limit_at(start), inverted);
        #[unroll]
        for side in 0..2u32 {
            let sign = if side == 0 { -1i32 } else { 1i32 };
            let mut distance = 1i32;
            #[unroll]
            for state in 0..3u32 {
                while good {
                    let at = start + sign * distance;
                    let mut dark = false;
                    if at >= 0 && at < count {
                        let value = luma[first + at as u32 * step] as i32;
                        dark = QRLocatorKernels::is_dark(value, limit_at(at), inverted);
                    }
                    if dark == (state == 1) {
                        break;
                    }
                    distance += 1;
                    if distance as T > longest {
                        good = false;
                    }
                }
                if good {
                    // How far the edge is from the pixel beyond it on the way back; the image
                    // ends half a pixel on.
                    let at = start + sign * distance;
                    let back = at - sign;
                    let mut share = QRLocatorKernels::real::<T>(0.5);
                    if at >= 0 && at < count && back >= 0 && back < count {
                        let after = luma[first + at as u32 * step] as i32;
                        let before = luma[first + back as u32 * step] as i32;
                        share = QRLocatorKernels::crossing::<T>(limit_at(at), before, after);
                    }
                    let one = QRLocatorKernels::real::<T>(1.0);
                    let away = if side == 0 { share - one } else { one - share };
                    edges[side * 3 + state] = at as T + QRLocatorKernels::real::<T>(0.5) - away;
                    distance += 1;
                }
            }
        }
        let zero = QRLocatorKernels::real::<T>(0.0);
        let module = QRLocatorKernels::module_of::<T>(
            edges[1] - edges[2],
            edges[0] - edges[1],
            edges[3] - edges[0],
            edges[4] - edges[3],
            edges[5] - edges[4],
            least,
        );
        let center = (edges[2] + edges[5]) / QRLocatorKernels::real::<T>(2.0);
        (center, if good { module } else { zero })
    }

    /// Finds what looks like a finder pattern along every `step`th row and
    /// along the column and the row through its center.
    ///
    /// `count` becomes the number found. As far as there is room, `places`
    /// gets the row and the number in the row, `values` the center and the
    /// module size of each, in any order. `least` is the smallest module size.
    #[kernel(workgroup = 1)]
    pub fn scan<T: Float>(
        luma: &[u8],
        limits: &[i32],
        width: u32,
        height: u32,
        tile: u32,
        inverted: u32,
        step: u32,
        least: T,
        count: &mut [u32],
        places: &mut [UInt2],
        values: &mut [T],
    ) {
        let y = step / 2 + Global::id().x * step;
        let row = y * width;
        let line = y / tile * width.div_ceil(tile);
        let half = QRLocatorKernels::real::<T>(0.5);
        // The last six edges between dark and light, the newest last.
        let mut a = QRLocatorKernels::real::<T>(-1.0);
        let mut b = QRLocatorKernels::real::<T>(-1.0);
        let mut c = QRLocatorKernels::real::<T>(-1.0);
        let mut d = QRLocatorKernels::real::<T>(-1.0);
        let mut e = QRLocatorKernels::real::<T>(-1.0);
        let mut f = QRLocatorKernels::real::<T>(0.0);
        // Checked once here instead of for each pixel.
        if width == 0 || row + width > luma.len() || width > u32::MAX - row {
            return;
        }
        let mut part = 0u32;
        let mut part_end = tile;
        let mut limit = limits[line];
        let mut last = QRLocatorKernels::is_dark(luma[row] as i32, limit, inverted);
        let mut found = 0u32;
        let mut x = 1u32;
        while x <= width {
            // On to the next edge.
            while x < width {
                if x == part_end {
                    part += 1;
                    part_end += tile;
                    limit = limits[line + part];
                }
                // SAFETY: x < width, and the whole row is inside of the image.
                let value = unsafe { Language::unchecked(|| luma[row + x]) } as i32;
                if QRLocatorKernels::is_dark(value, limit, inverted) != last {
                    break;
                }
                x += 1;
            }
            // The end of the row is an edge, too.
            let mut place = width as T;
            if x < width {
                let (before, value) = (luma[row + x - 1] as i32, luma[row + x] as i32);
                place = x as T - half + QRLocatorKernels::crossing::<T>(limit, before, value);
            }
            a = b;
            b = c;
            c = d;
            d = e;
            e = f;
            f = place;
            // The run that ended now is dark, as the first and the third before it.
            if last && a >= QRLocatorKernels::real::<T>(0.0) {
                let module =
                    QRLocatorKernels::module_of::<T>(b - a, c - b, d - c, e - d, f - e, least);
                if module > QRLocatorKernels::real::<T>(0.0) {
                    let center = ((c + d) / QRLocatorKernels::real::<T>(2.0)) as i32;
                    let longest = f - a;
                    let (down, height_module) = QRLocatorKernels::cross::<T>(
                        luma, limits, width, height, tile, inverted, center, y as i32, true,
                        longest, least,
                    );
                    if height_module > QRLocatorKernels::real::<T>(0.0) {
                        let (across, width_module) = QRLocatorKernels::cross::<T>(
                            luma,
                            limits,
                            width,
                            height,
                            tile,
                            inverted,
                            center,
                            down.floor() as i32,
                            false,
                            longest,
                            least,
                        );
                        if width_module > QRLocatorKernels::real::<T>(0.0) {
                            let to = count[0].atomic_add(1);
                            places[to] = uint2(y, found);
                            found += 1;
                            values[to * 3] = across;
                            values[to * 3 + 1] = down;
                            values[to * 3 + 2] =
                                (width_module + height_module) / QRLocatorKernels::real::<T>(2.0);
                        }
                    }
                }
            }
            last = !last;
            x += 1;
        }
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

    /// The brightness at each place through `map`, and whether it is dark
    /// (0 or 1; 2 for a place at infinity).
    #[kernel]
    pub fn looks<T: Float>(
        luma: &[u8],
        limits: &[i32],
        width: u32,
        height: u32,
        tile: u32,
        inverted: u32,
        map: &[T],
        places: &[T],
        values: &mut [T],
        darks: &mut [u8],
    ) {
        let i = Global::id().x;
        let (x, y, w) = QRLocatorKernels::apply::<T>(map, 0, places[i * 2], places[i * 2 + 1]);
        let (value, dark) =
            QRLocatorKernels::look::<T>(luma, limits, width, height, tile, inverted, x, y);
        values[i] = value;
        let dark = if dark { 1u32 } else { 0u32 };
        darks[i] = if w == QRLocatorKernels::real::<T>(0.0) {
            2
        } else {
            dark
        } as u8;
    }

    /// Through each map, how many points of the modules in the fourth
    /// quarter of a symbol of `size` modules are as dark as the center of
    /// their module. Every `step`th module is looked at.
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
        out: &mut [u32],
    ) {
        let i = Global::id().x;
        let mut score = 0u32;
        let mut finite = true;
        for row in (size / 2..size).step_by(step) {
            for column in (size / 2..size).step_by(step) {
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
                    let (_, dark) = QRLocatorKernels::look::<T>(
                        luma, limits, width, height, tile, inverted, x, y,
                    );
                    if point == 0 {
                        center = dark;
                    } else {
                        score += if dark == center { 1 } else { 0 };
                    }
                }
            }
        }
        out[i] = if finite { score } else { 0xFFFF_FFFF };
    }

    // Colors

    /// The color of each module of a symbol: the mean of nine points around
    /// its center. `infinite` becomes 1 if one is at infinity.
    #[kernel]
    pub fn sample<T: Float>(
        pixels: &[u8],
        width: u32,
        height: u32,
        map: &[T],
        out: &mut [u8],
        infinite: &mut [u32],
    ) {
        let id = Global::id();
        let mut red = 0u32;
        let mut green = 0u32;
        let mut blue = 0u32;
        let mut finite = true;
        #[unroll]
        for (dx, dy) in [0.3, 0.5, 0.7]
            .into_iter()
            .flat_map(|dy| [0.3, 0.5, 0.7].map(|dx| (dx, dy)))
        {
            let (x, y, w) = QRLocatorKernels::apply::<T>(
                map,
                0,
                id.x as T + QRLocatorKernels::real::<T>(dx),
                id.y as T + QRLocatorKernels::real::<T>(dy),
            );
            finite &= w != QRLocatorKernels::real::<T>(0.0);
            // Numbers below 0 become 0.
            let column = (x as u32).min(width - 1);
            let row = (y as u32).min(height - 1);
            let from = (row * width + column) * 3;
            red += pixels[from] as u32;
            green += pixels[from + 1] as u32;
            blue += pixels[from + 2] as u32;
        }
        if !finite {
            infinite[0].atomic_store(1);
        }
        // The mean of values up to 255.
        let to = (id.y * Global::size().x + id.x) * 3;
        out[to] = ((red + 4) / 9) as u8;
        out[to + 1] = ((green + 4) / 9) as u8;
        out[to + 2] = ((blue + 4) / 9) as u8;
    }

    /// The number of the pixel under each of `points` x `points` points of
    /// each module, for `across` x `across` modules that begin one before the symbol.
    #[kernel]
    pub fn pixels<T: Float>(
        width: u32,
        height: u32,
        map: &[T],
        across: u32,
        points: u32,
        out: &mut [u32],
    ) {
        let i = Global::id().x;
        let (point, module) = (i % (points * points), i / (points * points));
        let one = QRLocatorKernels::real::<T>(1.0);
        let half = QRLocatorKernels::real::<T>(0.5);
        let x = (module % across) as T - one + ((point % points) as T + half) / points as T;
        let y = (module / across) as T - one + ((point / points) as T + half) / points as T;
        let (x, y, w) = QRLocatorKernels::apply::<T>(map, 0, x, y);
        let zero = QRLocatorKernels::real::<T>(0.0);
        let inside = w != zero && x >= zero && y >= zero && x < width as T && y < height as T;
        out[i] = if inside {
            y as u32 * width + x as u32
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
        let (ranges, places) = (device.buffer::<UInt2>(1)?, device.buffer::<UInt2>(1)?);
        let (limits, ways) = (device.buffer::<i32>(1)?, device.buffer::<i32>(256)?);
        let (map, values) = (device.buffer::<T>(9)?, device.buffer::<T>(3)?);
        let zero = T::from_f64(0.0);
        device.run(Self::tile_ranges(&bytes, 1, 1, 1, 1, &ranges), [1, 1])?;
        device.run(Self::tile_limits(&ranges, &ways, 1, 0, &limits), [1, 1])?;
        let scan = Self::scan(
            &bytes, &limits, 1, 1, 1, 0, 1, zero, &counts, &places, &values,
        );
        device.run(scan, 1)?;
        let agreeing = Self::agreeing(
            &bytes, &limits, 1, 1, 1, 0, &map, &map, &map, &bytes, 0, &counts,
        );
        device.run(agreeing, 1)?;
        let looks = Self::looks(&bytes, &limits, 1, 1, 1, 0, &map, &map, &values, &out);
        device.run(looks, 1)?;
        let uniformity = Self::uniformity(&bytes, &limits, 1, 1, 1, 0, &map, 1, 1, &counts);
        device.run(uniformity, 1)?;
        device.run(Self::sample(&bytes, 1, 1, &map, &out, &counts), [1, 1])?;
        device.run(Self::pixels(1, 1, &map, 1, 1, &counts), 1)?;
        device.run(Self::spread(&map, &words, 1, &values), [3, 1])?;
        device.run(Self::remain(&bytes, &map, &words, &words, &values), [3, 1])?;
        Ok(())
    }
}
