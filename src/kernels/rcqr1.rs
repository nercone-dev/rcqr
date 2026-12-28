use mibri::prelude::*;
use mibri::{Device, Result};

/// Kernels for version 1 of RCQR. Colors with a fraction are in units of 1/8.
pub struct RCQR1Kernels;

impl RCQR1Kernels {
    /// The value of [`Self::reconcile`] for a module that stays undecided.
    pub const UNDECIDED: u8 = 2;

    /// The color of each module: that of the front (the last of `colors`)
    /// or of the layers that show dark modules behind it.
    #[kernel]
    pub fn colors(modules: &[u8], size: u32, colors: &[u8], out: &mut [u8]) {
        let id = Global::id();
        let (row, column) = (id.y, id.x);
        let (up, left) = (size - 1 - row, size - 1 - column);
        let red = modules[row * size + left] as u32;
        let green = modules[up * size + left] as u32;
        let blue = modules[up * size + column] as u32;
        let front = modules[row * size + column] == 1;
        let set = if front {
            8
        } else {
            red | green << 1 | blue << 2
        };
        let to = (row * size + column) * 3;
        #[unroll]
        for channel in 0..3u32 {
            out[to + channel] = colors[set * 3 + channel];
        }
    }

    /// The squared distance of a color to a reference.
    #[function]
    fn distance(color: Int3, reference: Int3) -> i32 {
        let difference = color - reference;
        difference.x * difference.x + difference.y * difference.y + difference.z * difference.z
    }

    #[function]
    fn color(colors: &[u8], module: u32) -> Int3 {
        int3(
            colors[module * 3] as i32,
            colors[module * 3 + 1] as i32,
            colors[module * 3 + 2] as i32,
        ) * 8
    }

    /// The squared distance of each color to its nearest reference.
    #[kernel]
    pub fn noise(colors: &[u8], references: &[Int3], out: &mut [i32]) {
        let i = Global::id().x;
        let color = RCQR1Kernels::color(colors, i);
        let mut least = 0x7FFF_FFFFi32;
        for r in 0..9 {
            least = least.min(RCQR1Kernels::distance(color, references[r]));
        }
        out[i] = least;
    }

    /// The likeliest value of every module, and how certain it is.
    ///
    /// Each invocation decides a module of the first quarter of the symbol
    /// together with those at the mirrored places, since they show each
    /// other's values. `function` has 0 or 1 for modules whose value is
    /// known, and 2 for the others.
    #[kernel]
    pub fn reconcile(
        colors: &[u8],
        references: &[Int3],
        limit: i32,
        function: &[u8],
        size: u32,
        values: &mut [u8],
        confidence: &mut [u8],
    ) {
        let id = Global::id();
        let (row, column) = (id.y, id.x);
        let (up, left) = (size - 1 - row, size - 1 - column);
        // Bit 0 of a member's number exchanges left and right, bit 1 top and
        // bottom. On an axis some members coincide, and only the first counts.
        let mut places = [0u32; 4];
        places[0] = row * size + column;
        places[1] = row * size + left;
        places[2] = up * size + column;
        places[3] = up * size + left;
        let mut same = 0u32;
        if column == left {
            same |= 1;
        }
        if row == up {
            same |= 2;
        }

        // The cost of each color for each member, at most the limit.
        let mut costs = [0i32; 36];
        // For each member, the values it can have: bit 0 for light, bit 1 for dark.
        let mut possible = [0u32; 4];
        #[unroll]
        for member in 0..4u32 {
            let place = places[member];
            let color = RCQR1Kernels::color(colors, place);
            #[unroll]
            for r in 0..9u32 {
                costs[member * 9 + r] = RCQR1Kernels::distance(color, references[r]).min(limit);
            }
            let known = function[place] as u32;
            possible[member] = if known == 2 { 3 } else { known + 1 };
        }

        // The least cost at which each member is light, and dark; -1 for none.
        let mut best = [-1i32; 8];
        for values in 0..16u32 {
            // Members that coincide have the same value.
            let mut allowed = true;
            let mut cost = 0i32;
            #[unroll]
            for member in 0..4u32 {
                let first = member & !same;
                let value = values >> member & 1;
                allowed &= value == values >> first & 1;
                allowed &= possible[member] >> value & 1 == 1;
                let red = values >> (member ^ 1) & 1;
                let green = values >> (member ^ 3) & 1;
                let blue = values >> (member ^ 2) & 1;
                let set = if value == 1 {
                    8
                } else {
                    red | green << 1 | blue << 2
                };
                cost += if first == member {
                    costs[member * 9 + set]
                } else {
                    0
                };
            }
            if allowed {
                #[unroll]
                for member in 0..4u32 {
                    let place = member * 2 + (values >> member & 1);
                    let least = best[place];
                    best[place] = if least < 0 || cost < least {
                        cost
                    } else {
                        least
                    };
                }
            }
        }

        #[unroll]
        for member in 0..4u32 {
            let light = best[member * 2];
            let dark = best[member * 2 + 1];
            let mut value = 2u32;
            let mut certainty = 0u32;
            if light < 0 {
                value = 1;
                certainty = 255;
            } else if dark < 0 {
                value = 0;
                certainty = 255;
            } else if light != dark {
                value = if dark < light { 1 } else { 0 };
                // Three colors that agree make a module certain.
                let difference = (dark - light).abs() as u64;
                certainty = (255 * difference / (3 * limit as u64)).min(255) as u32;
            }
            if member & same == 0 {
                values[places[member]] = value as u8;
                confidence[places[member]] = certainty as u8;
            }
        }
    }

    #[allow(dead_code)] // Only the build script calls it.
    pub fn rehearse(device: &Device) -> Result<()> {
        let (bytes, out) = (device.buffer::<u8>(27)?, device.buffer::<u8>(3)?);
        let confidence = device.buffer::<u8>(1)?;
        let references = device.buffer::<Int3>(9)?;
        let distances = device.buffer::<i32>(1)?;
        device.run(Self::colors(&bytes, 1, &bytes, &out), [1, 1])?;
        device.run(Self::noise(&bytes, &references, &distances), 1)?;
        let reconcile = Self::reconcile(&bytes, &references, 1, &bytes, 1, &out, &confidence);
        device.run(reconcile, [1, 1])?;
        Ok(())
    }
}
