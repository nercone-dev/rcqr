use crate::error::Error;
use crate::helpers::{BCH, BitWriter, Grid, QRSegment, ReedSolomon};

/// Error correction levels, from the weakest to the strongest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QRErrorCorrection {
    L,
    M,
    Q,
    H,
}

impl QRErrorCorrection {
    pub const ALL: [QRErrorCorrection; 4] = [
        QRErrorCorrection::L,
        QRErrorCorrection::M,
        QRErrorCorrection::Q,
        QRErrorCorrection::H,
    ];

    /// The indicator in the format information.
    pub fn indicator(self) -> u32 {
        match self {
            QRErrorCorrection::L => 0b01,
            QRErrorCorrection::M => 0b00,
            QRErrorCorrection::Q => 0b11,
            QRErrorCorrection::H => 0b10,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            QRErrorCorrection::L => "L",
            QRErrorCorrection::M => "M",
            QRErrorCorrection::Q => "Q",
            QRErrorCorrection::H => "H",
        }
    }
}

/// A `(row, column)` of a symbol.
pub type Position = (usize, usize);

/// A QR Code Model 2 symbol, as defined by ISO/IEC 18004.
///
/// `true` is a dark module. "Dark" is the role in the standard: a symbol may
/// be drawn with its dark modules lighter than the rest.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct QRCode {
    version: usize,
    error_correction: QRErrorCorrection,
    mask: u8,
    modules: Grid<bool>,
    segments: Vec<QRSegment>,
}

impl QRCode {
    pub const MIN_VERSION: usize = 1;
    pub const MAX_VERSION: usize = 40;
    /// The size of a symbol of the smallest version.
    pub const MIN_SIZE: usize = 21;
    pub const MASKS: u8 = 8;
    pub const FORMAT: BCH = BCH::new(0x537, 5, 0x5412);
    pub const VERSION_INFORMATION: BCH = BCH::new(0x1F25, 6, 0);
    pub const REED_SOLOMON: &'static ReedSolomon = &ReedSolomon::new(0x11D, 0);
    pub const MAX_CONFIDENCE: u8 = 255;
    /// Check symbols kept for detection when erasures are used (.docs/design.md).
    pub const ERASURE_RESERVE: usize = 2;

    /// Error correction codewords per block, by version from 1.
    fn checks(error_correction: QRErrorCorrection) -> &'static [usize; 40] {
        match error_correction {
            QRErrorCorrection::L => &[
                7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28,
                28, 30, 30, 26, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
            ],
            QRErrorCorrection::M => &[
                10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26,
                28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28,
            ],
            QRErrorCorrection::Q => &[
                13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28,
                30, 30, 30, 30, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
            ],
            QRErrorCorrection::H => &[
                17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30,
                24, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
            ],
        }
    }

    /// Error correction blocks, by version from 1.
    fn blocks(error_correction: QRErrorCorrection) -> &'static [usize; 40] {
        match error_correction {
            QRErrorCorrection::L => &[
                1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12,
                12, 13, 14, 15, 16, 17, 18, 19, 19, 20, 21, 22, 24, 25,
            ],
            QRErrorCorrection::M => &[
                1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20,
                21, 23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49,
            ],
            QRErrorCorrection::Q => &[
                1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23, 25,
                27, 29, 34, 34, 35, 38, 40, 43, 45, 48, 51, 53, 56, 59, 62, 65, 68,
            ],
            QRErrorCorrection::H => &[
                1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34, 30,
                32, 35, 37, 40, 42, 45, 48, 51, 54, 57, 60, 63, 66, 70, 74, 77, 81,
            ],
        }
    }

    /// Codewords that only protect against misdecoding (p in ISO/IEC 18004).
    fn misdecode_protection(version: usize, error_correction: QRErrorCorrection) -> usize {
        match (version, error_correction) {
            (1, QRErrorCorrection::L) => 3,
            (1, QRErrorCorrection::M) | (2, QRErrorCorrection::L) => 2,
            (1, QRErrorCorrection::Q | QRErrorCorrection::H) | (3, QRErrorCorrection::L) => 1,
            _ => 0,
        }
    }

    pub fn version(&self) -> usize {
        self.version
    }

    pub fn error_correction(&self) -> QRErrorCorrection {
        self.error_correction
    }

    pub fn mask(&self) -> u8 {
        self.mask
    }

    pub fn modules(&self) -> &Grid<bool> {
        &self.modules
    }

    pub fn segments(&self) -> &[QRSegment] {
        &self.segments
    }

    pub fn size(&self) -> usize {
        self.modules.size()
    }

    /// The text of the segments; fails if they hold none (see [`QRSegment::text_of`]).
    pub fn text(&self) -> Result<String, Error> {
        QRSegment::text_of(&self.segments)
    }

    /// The bytes of the segments, one after another.
    pub fn data(&self) -> Vec<u8> {
        self.segments
            .iter()
            .flat_map(|s| s.data())
            .copied()
            .collect()
    }

    // Structure

    pub fn size_of(version: usize) -> Result<usize, Error> {
        if !(Self::MIN_VERSION..=Self::MAX_VERSION).contains(&version) {
            return Err(Error::Version);
        }
        Ok(version * 4 + 17)
    }

    pub fn version_of(size: usize) -> Result<usize, Error> {
        let version = size.saturating_sub(17) / 4;
        if Self::size_of(version) != Ok(size) {
            return Err(Error::SymbolSize);
        }
        Ok(version)
    }

    /// The rows (and columns) on which alignment patterns are centered.
    pub fn alignment_centers(version: usize) -> Result<Vec<usize>, Error> {
        let size = Self::size_of(version)?;
        if version == 1 {
            return Ok(Vec::new());
        }
        let count = version / 7 + 2;
        let step = if version == 32 {
            26
        } else {
            (version * 4 + count * 2 + 1) / (count * 2 - 2) * 2
        };
        let mut centers = vec![6];
        centers.extend((0..count - 1).rev().map(|i| size - 7 - i * step));
        Ok(centers)
    }

    /// The position of each bit of both copies of the format information,
    /// least significant bit first.
    pub fn format_positions(version: usize) -> Result<[[Position; 15]; 2], Error> {
        let size = Self::size_of(version)?;
        let first = std::array::from_fn(|i| match i {
            0..=5 => (i, 8),
            6 | 7 => (i + 1, 8),
            8 => (8, 7),
            _ => (8, 14 - i),
        });
        let second = std::array::from_fn(|i| match i {
            0..=7 => (8, size - 1 - i),
            _ => (size - 15 + i, 8),
        });
        Ok([first, second])
    }

    /// The position of each bit of both copies of the version information,
    /// least significant bit first; `None` below version 7.
    pub fn version_positions(version: usize) -> Result<Option<[[Position; 18]; 2]>, Error> {
        let size = Self::size_of(version)?;
        if version < 7 {
            return Ok(None);
        }
        let first: [Position; 18] = std::array::from_fn(|i| (i / 3, size - 11 + i % 3));
        Ok(Some([first, first.map(|(row, column)| (column, row))]))
    }

    /// The modules that are the same in every symbol of `version`; `None`
    /// for the others.
    ///
    /// The format information is not among them, as it depends on the symbol.
    pub fn function_modules(version: usize) -> Result<Grid<Option<bool>>, Error> {
        let size = Self::size_of(version)?;
        let mut out = Grid::new(size, None);
        for i in 0..size {
            out[(6, i)] = Some(i % 2 == 0);
            out[(i, 6)] = Some(i % 2 == 0);
        }
        for (y, x) in [(3, 3), (3, size - 4), (size - 4, 3)] {
            for row in y.saturating_sub(4)..size.min(y + 5) {
                for column in x.saturating_sub(4)..size.min(x + 5) {
                    let ring = row.abs_diff(y).max(column.abs_diff(x));
                    out[(row, column)] = Some(matches!(ring, 0 | 1 | 3));
                }
            }
        }
        let centers = Self::alignment_centers(version)?;
        for &y in &centers {
            for &x in &centers {
                if [(6, 6), (6, size - 7), (size - 7, 6)].contains(&(y, x)) {
                    continue;
                }
                for row in y - 2..y + 3 {
                    for column in x - 2..x + 3 {
                        out[(row, column)] = Some(row.abs_diff(y).max(column.abs_diff(x)) != 1);
                    }
                }
            }
        }
        out[(size - 8, 8)] = Some(true);
        if let Some(copies) = Self::version_positions(version)? {
            // Versions 7 to 40 fit in the 6 bits of data.
            let bits = Self::VERSION_INFORMATION.encode(version as u32)?;
            for positions in copies {
                for (i, position) in positions.into_iter().enumerate() {
                    out[position] = Some(bits >> i & 1 == 1);
                }
            }
        }
        Ok(out)
    }

    /// The position of every module that holds data, in the order of the bits.
    pub fn data_positions(version: usize) -> Result<Vec<Position>, Error> {
        let size = Self::size_of(version)?;
        let mut reserved = Self::function_modules(version)?;
        for position in Self::format_positions(version)?.into_iter().flatten() {
            reserved[position] = Some(false);
        }
        let mut out = Vec::new();
        let mut upward = true;
        for right in (7..size).rev().step_by(2).chain([5, 3, 1]) {
            for i in 0..size {
                let row = if upward { size - 1 - i } else { i };
                for column in [right, right - 1] {
                    if reserved[(row, column)].is_none() {
                        out.push((row, column));
                    }
                }
            }
            upward = !upward;
        }
        Ok(out)
    }

    /// Whether `mask` inverts the module.
    pub fn mask_bit(mask: u8, row: usize, column: usize) -> Result<bool, Error> {
        Ok(match mask {
            0 => (row + column) % 2 == 0,
            1 => row % 2 == 0,
            2 => column % 3 == 0,
            3 => (row + column) % 3 == 0,
            4 => (row / 2 + column / 3) % 2 == 0,
            5 => row * column % 2 + row * column % 3 == 0,
            6 => (row * column % 2 + row * column % 3) % 2 == 0,
            7 => ((row + column) % 2 + row * column % 3) % 2 == 0,
            _ => return Err(Error::Mask),
        })
    }

    pub fn total_codewords(version: usize) -> Result<usize, Error> {
        let size = Self::size_of(version)?;
        let mut modules = size * size - 3 * 64 - 31 - 2 * (size - 16);
        if version >= 2 {
            let count = version / 7 + 2;
            modules -= (count * count - 3) * 25 - (count - 2) * 2 * 5;
        }
        if version >= 7 {
            modules -= 36;
        }
        Ok(modules / 8)
    }

    /// The number of data codewords of each block, and of check codewords per block.
    pub fn block_sizes(
        version: usize,
        error_correction: QRErrorCorrection,
    ) -> Result<(Vec<usize>, usize), Error> {
        let total = Self::total_codewords(version)?;
        let blocks = Self::blocks(error_correction)[version - 1];
        let checks = Self::checks(error_correction)[version - 1];
        let (short, longer) = (total / blocks, total % blocks);
        let sizes = (0..blocks)
            .map(|i| short - checks + usize::from(i >= blocks - longer))
            .collect();
        Ok((sizes, checks))
    }

    pub fn data_codewords(
        version: usize,
        error_correction: QRErrorCorrection,
    ) -> Result<usize, Error> {
        Ok(Self::block_sizes(version, error_correction)?.0.iter().sum())
    }

    /// For each block, the places of its codewords in the symbol's codeword sequence.
    pub fn interleaving(
        version: usize,
        error_correction: QRErrorCorrection,
    ) -> Result<Vec<Vec<usize>>, Error> {
        let (sizes, checks) = Self::block_sizes(version, error_correction)?;
        let longest = sizes.iter().copied().max().unwrap_or(0);
        let mut out = vec![Vec::with_capacity(longest + checks); sizes.len()];
        let mut place = 0..;
        for i in 0..longest {
            for (block, &size) in out.iter_mut().zip(&sizes) {
                if i < size {
                    block.extend(place.next());
                }
            }
        }
        for _ in 0..checks {
            for block in &mut out {
                block.extend(place.next());
            }
        }
        Ok(out)
    }

    // Encoding

    /// Yields every symbol that holds `segments`, the preferred one first.
    ///
    /// Without `version`, the smallest version that fits comes first, then
    /// the larger ones; within a version, the masks come in the order of
    /// their penalty. Fails if nothing fits.
    pub fn candidates(
        segments: &[QRSegment],
        error_correction: QRErrorCorrection,
        version: Option<usize>,
        mask: Option<u8>,
    ) -> Result<impl Iterator<Item = QRCode>, Error> {
        if mask.is_some_and(|mask| mask >= Self::MASKS) {
            return Err(Error::Mask);
        }
        let versions = match version {
            Some(version) => {
                Self::size_of(version)?;
                version..=version
            }
            None => Self::MIN_VERSION..=Self::MAX_VERSION,
        };
        let mut fitting = versions
            .filter_map(move |version| {
                let codewords = Self::encode_codewords(segments, version, error_correction).ok()?;
                Some((version, codewords))
            })
            .peekable();
        if fitting.peek().is_none() {
            return Err(Error::Capacity);
        }
        Ok(fitting.flat_map(move |(version, codewords)| {
            let masks = match mask {
                Some(mask) => mask..mask + 1,
                None => 0..Self::MASKS,
            };
            // The version and the masks are valid, so drawing does not fail.
            let mut symbols: Vec<QRCode> = masks
                .filter_map(|mask| {
                    Some(QRCode {
                        version,
                        error_correction,
                        mask,
                        modules: Self::draw(version, error_correction, mask, &codewords).ok()?,
                        segments: segments.to_vec(),
                    })
                })
                .collect();
            if symbols.len() > 1 {
                symbols.sort_by_cached_key(|symbol| Self::penalty(&symbol.modules));
            }
            symbols
        }))
    }

    /// The symbol that holds `segments`, in the smallest version and with
    /// the mask of the lowest penalty unless they are given.
    pub fn encode(
        segments: &[QRSegment],
        error_correction: QRErrorCorrection,
        version: Option<usize>,
        mask: Option<u8>,
    ) -> Result<QRCode, Error> {
        Self::candidates(segments, error_correction, version, mask)?
            .next()
            .ok_or(Error::Capacity)
    }

    /// The codewords of the symbol in the order they are placed.
    pub fn encode_codewords(
        segments: &[QRSegment],
        version: usize,
        error_correction: QRErrorCorrection,
    ) -> Result<Vec<u8>, Error> {
        let (sizes, checks) = Self::block_sizes(version, error_correction)?;
        let capacity: usize = sizes.iter().sum();
        let mut writer = BitWriter::new();
        for segment in segments {
            segment.write(&mut writer, version)?;
            if writer.len() > capacity * 8 {
                return Err(Error::Capacity);
            }
        }
        let terminator = (capacity * 8 - writer.len()).min(4);
        writer.write(0, terminator as u32)?;
        let mut data = writer.into_bytes();
        let padding = [0xEC, 0x11].into_iter().cycle();
        data.extend(padding.take(capacity - data.len()));
        let mut out = vec![0; Self::total_codewords(version)?];
        let mut rest = data.as_slice();
        for (size, places) in sizes
            .into_iter()
            .zip(Self::interleaving(version, error_correction)?)
        {
            let (block, after) = rest.split_at(size);
            rest = after;
            let checks = Self::REED_SOLOMON.encode(block, checks)?;
            for (place, &codeword) in places.into_iter().zip(block.iter().chain(&checks)) {
                out[place] = codeword;
            }
        }
        Ok(out)
    }

    /// The modules of a symbol with these codewords.
    pub fn draw(
        version: usize,
        error_correction: QRErrorCorrection,
        mask: u8,
        codewords: &[u8],
    ) -> Result<Grid<bool>, Error> {
        let function = Self::function_modules(version)?;
        let mut out = Grid::from_fn(function.size(), |row, column| {
            function[(row, column)] == Some(true)
        });
        for (i, (row, column)) in Self::data_positions(version)?.into_iter().enumerate() {
            // The remainder bits after the last codeword are 0.
            let bit = codewords
                .get(i / 8)
                .is_some_and(|c| c >> (7 - i % 8) & 1 == 1);
            out[(row, column)] = bit != Self::mask_bit(mask, row, column)?;
        }
        let bits = Self::FORMAT.encode(error_correction.indicator() << 3 | u32::from(mask))?;
        for positions in Self::format_positions(version)? {
            for (i, position) in positions.into_iter().enumerate() {
                out[position] = bits >> i & 1 == 1;
            }
        }
        Ok(out)
    }

    /// The penalty score of ISO/IEC 18004 by which masks are compared.
    ///
    /// # Panics
    ///
    /// If the grid is empty.
    pub fn penalty(modules: &Grid<bool>) -> usize {
        const PATTERN: [bool; 11] = [
            true, false, true, true, true, false, true, false, false, false, false,
        ];
        let size = modules.size();
        let mut score = 0;
        // The light modules beside the pattern may lie in the quiet zone.
        let mut wide = vec![false; size + 8];
        for i in 0..size * 2 {
            for j in 0..size {
                wide[j + 4] = if i < size {
                    modules[(i, j)]
                } else {
                    modules[(j, i - size)]
                };
            }
            for run in wide[4..size + 4].chunk_by(|a, b| a == b) {
                if run.len() >= 5 {
                    score += run.len() - 2;
                }
            }
            for window in wide.windows(PATTERN.len()) {
                if window == PATTERN || window.iter().eq(PATTERN.iter().rev()) {
                    score += 40;
                }
            }
        }
        for row in 1..size {
            for column in 1..size {
                let value = modules[(row, column)];
                if value == modules[(row - 1, column)]
                    && value == modules[(row, column - 1)]
                    && value == modules[(row - 1, column - 1)]
                {
                    score += 3;
                }
            }
        }
        let dark = modules.cells().iter().filter(|&&m| m).count();
        score + (dark * 20).abs_diff(size * size * 10) / (size * size) * 10
    }

    // Decoding

    /// Reads a symbol from its modules, correcting errors.
    pub fn decode(modules: &Grid<bool>) -> Result<QRCode, Error> {
        let confidence = Grid::new(modules.size(), Self::MAX_CONFIDENCE);
        Self::decode_with_confidence(modules, &confidence)
    }

    /// Reads a symbol from its modules, correcting errors.
    ///
    /// `confidence` tells how certain each module is, from 0 (unknown) to
    /// [`Self::MAX_CONFIDENCE`]. Codewords with uncertain modules are tried
    /// as erasures, the least certain first, which corrects up to twice as
    /// many of them. The result has the corrected modules.
    pub fn decode_with_confidence(
        modules: &Grid<bool>,
        confidence: &Grid<u8>,
    ) -> Result<QRCode, Error> {
        let version = Self::version_of(modules.size())?;
        if confidence.size() != modules.size() {
            return Err(Error::SymbolSize);
        }
        // The problem with the first format, which is the likeliest.
        let mut problem = None;
        for (error_correction, mask) in Self::decode_formats(modules, confidence)? {
            match Self::decode_as(modules, confidence, version, error_correction, mask) {
                Ok(code) => return Ok(code),
                Err(e) => problem = problem.or(Some(e)),
            }
        }
        Err(problem.unwrap_or(Error::FormatInformation))
    }

    /// Reads a symbol as [`Self::decode_with_confidence`] does, but with a known format.
    fn decode_as(
        modules: &Grid<bool>,
        confidence: &Grid<u8>,
        version: usize,
        error_correction: QRErrorCorrection,
        mask: u8,
    ) -> Result<QRCode, Error> {
        let total = Self::total_codewords(version)?;
        let mut codewords = vec![0u8; total];
        let mut certainty = vec![Self::MAX_CONFIDENCE; total];
        let positions = Self::data_positions(version)?;
        for (i, &(row, column)) in positions.iter().take(total * 8).enumerate() {
            if modules[(row, column)] != Self::mask_bit(mask, row, column)? {
                codewords[i / 8] |= 0x80 >> (i % 8);
            }
            certainty[i / 8] = certainty[i / 8].min(confidence[(row, column)]);
        }

        let (sizes, checks) = Self::block_sizes(version, error_correction)?;
        let protection = Self::misdecode_protection(version, error_correction);
        let mut data = Vec::new();
        for (count, places) in sizes
            .into_iter()
            .zip(Self::interleaving(version, error_correction)?)
        {
            let block: Vec<u8> = places.iter().map(|&p| codewords[p]).collect();
            let block_certainty: Vec<u8> = places.iter().map(|&p| certainty[p]).collect();
            let block = Self::correct(&block, &block_certainty, checks, protection)?;
            for (place, &codeword) in places.into_iter().zip(&block) {
                codewords[place] = codeword;
            }
            data.extend_from_slice(&block[..count]);
        }
        let segments = QRSegment::read_all(&data, version)?;
        // Blocks of zeros are valid, so an area in one pattern can look like
        // a symbol without segments. A real one is filled up with padding.
        let padding = [0xEC, 0x11].into_iter().cycle();
        let empty = std::iter::once(0).chain(padding).take(data.len());
        if segments.is_empty() && !data.iter().copied().eq(empty) {
            return Err(Error::Uncorrectable);
        }
        Ok(QRCode {
            version,
            error_correction,
            mask,
            modules: Self::draw(version, error_correction, mask, &codewords)?,
            segments,
        })
    }

    /// The likeliest error correction level and mask by the format information.
    pub fn decode_format(
        modules: &Grid<bool>,
        confidence: &Grid<u8>,
    ) -> Result<(QRErrorCorrection, u8), Error> {
        Self::decode_formats(modules, confidence)?
            .first()
            .copied()
            .ok_or(Error::FormatInformation)
    }

    /// The error correction levels and masks that the format information can
    /// mean, the likeliest first.
    ///
    /// Damage can turn one copy into that of another format, so only the
    /// rest of the symbol tells which of them is right.
    pub fn decode_formats(
        modules: &Grid<bool>,
        confidence: &Grid<u8>,
    ) -> Result<Vec<(QRErrorCorrection, u8)>, Error> {
        let copies = Self::format_positions(Self::version_of(modules.size())?)?.map(|positions| {
            let mut word = 0;
            let mut erased = 0;
            for (i, position) in positions.into_iter().enumerate() {
                word |= u32::from(modules[position]) << i;
                erased |= u32::from(confidence[position] == 0) << i;
            }
            (word, erased)
        });
        // Both copies together first: that corrects more than either alone,
        // unless one of them is destroyed.
        let mut found: Vec<u32> = [&copies[..], &copies[..1], &copies[1..]]
            .into_iter()
            .filter_map(|attempt| Self::FORMAT.decode(attempt))
            .collect();
        // Those that one of the copies shows with the least damage first. Of
        // equal ones, both copies together are more certain than either alone.
        found.sort_by_cached_key(|&data| {
            copies
                .iter()
                .map(|&(word, erased)| {
                    let expected = Self::FORMAT.encode(data).unwrap_or(0);
                    2 * ((word ^ expected) & !erased).count_ones() + erased.count_ones()
                })
                .min()
        });
        let mut out = Vec::new();
        for data in found {
            let error_correction = QRErrorCorrection::ALL
                .into_iter()
                .find(|level| level.indicator() == data >> 3)
                .ok_or(Error::FormatInformation)?;
            let format = (error_correction, (data & 7) as u8);
            if !out.contains(&format) {
                out.push(format);
            }
        }
        Ok(out)
    }

    /// Corrects one block by generalized minimum distance decoding.
    ///
    /// The least certain codewords are erased, two more on each attempt.
    /// Among the results, the one that contradicts the least certainty wins.
    ///
    /// # Panics
    ///
    /// If `certainty` is shorter than `block`.
    pub fn correct(
        block: &[u8],
        certainty: &[u8],
        checks: usize,
        protection: usize,
    ) -> Result<Vec<u8>, Error> {
        let mut uncertain: Vec<usize> = (0..block.len())
            .filter(|&i| certainty[i] < Self::MAX_CONFIDENCE)
            .collect();
        uncertain.sort_by_key(|&i| certainty[i]);
        let guarded = protection.max(Self::ERASURE_RESERVE);
        let limit = uncertain.len().min(checks.saturating_sub(guarded));
        let mut best: Option<(u32, Vec<u8>)> = None;
        for erased in (0..=limit).step_by(2) {
            let reserve = if erased > 0 { guarded } else { protection };
            let mut corrected = block.to_vec();
            let result =
                Self::REED_SOLOMON.decode(&mut corrected, checks, &uncertain[..erased], reserve);
            let Ok(changed) = result else {
                continue;
            };
            let cost = changed.iter().map(|&i| u32::from(certainty[i])).sum();
            if changed.is_empty() {
                return Ok(corrected);
            }
            if best.as_ref().is_none_or(|(least, _)| cost < *least) {
                best = Some((cost, corrected));
            }
        }
        best.map(|(_, corrected)| corrected)
            .ok_or(Error::Uncorrectable)
    }
}
