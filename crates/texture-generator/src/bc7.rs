// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! BC7's 4×4 blocks, as desktop GPUs sample them, 8 bits a texel, in mode 6 alone: one subset, RGBA endpoints of 7 bits
//! and a shared bit each, and 16 weights of 4 bits. Each block's endpoints are fitted along its colours' principal axis,
//! its RGB where every alpha is 255 and its RGBA where alpha varies, as a base colour's height does, then by least
//! squares, and each endpoint's shared bit and each texel's weight chosen exactly against how a GPU decodes them. See
//! the BC7 format in the Khronos Data Format Specification, chapter 21.
use crate::fit;

/// What each of the 16 weights is, out of 64.
const WEIGHTS: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

/// An endpoint as stored: 7 bits a channel, RGBA, and its shared lowest bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct End {
    channels: [u8; 4],
    bit: u8,
}

impl End {
    /// The endpoint nearest `color`, RGBA, with shared bit `bit`.
    fn nearest(color: [u8; 4], bit: u8) -> Self {
        let quantize =
            |value: u8| ((i32::from(value) - i32::from(bit) + 1) / 2).clamp(0, 127) as u8;
        Self {
            channels: color.map(quantize),
            bit,
        }
    }

    /// Its channels, 8 bits each, as a decoder reads them.
    fn color(self) -> [u32; 4] {
        self.channels
            .map(|value| u32::from(value) << 1 | u32::from(self.bit))
    }
}

/// The squared error of `texels`, RGBA, with endpoints `ends`, each texel at its best weight, and those weights; or, once
/// the error reaches `bound`, which no choice that reaches it can better, that error, so far.
fn weigh(texels: &[[u8; 4]; 16], ends: [End; 2], bound: u32) -> (u32, [u8; 16]) {
    let [low, high] = ends.map(End::color);
    let palette: [[u32; 4]; 16] = WEIGHTS.map(|weight| {
        std::array::from_fn(|channel| {
            (low[channel] * (64 - weight) + high[channel] * weight + 32) >> 6
        })
    });
    // Where every alpha is 255, as across an opaque block, each weight's error in alpha is the same for every texel.
    let opaque = texels.iter().all(|texel| texel[3] == 255);
    let channels = if opaque { 3 } else { 4 };
    let fixed = palette.map(|color| if opaque { (255 - color[3]).pow(2) } else { 0 });
    let mut chosen = [0u8; 16];
    let mut total = 0;
    for (texel, chosen) in texels.iter().zip(&mut chosen) {
        let mut best = u32::MAX;
        for (index, (color, fixed)) in palette.iter().zip(fixed).enumerate() {
            let mut error = fixed;
            for channel in 0..channels {
                let difference = color[channel].abs_diff(u32::from(texel[channel]));
                error += difference * difference;
            }
            if error < best {
                best = error;
                *chosen = index as u8;
            }
        }
        total += best;
        if total >= bound {
            break;
        }
    }
    (total, chosen)
}

/// The best of the four choices of shared bits for endpoints `colors`, RGBA, if any is better than `bound`, or an error
/// no better than it.
fn best(texels: &[[u8; 4]; 16], colors: [[u8; 4]; 2], bound: u32) -> (u32, [End; 2], [u8; 16]) {
    let mut best = (bound, [End::nearest(colors[0], 0); 2], [0; 16]);
    for bits in 0..4u8 {
        let ends = [
            End::nearest(colors[0], bits & 1),
            End::nearest(colors[1], bits >> 1),
        ];
        let (error, weights) = weigh(texels, ends, best.0);
        if error < best.0 {
            best = (error, ends, weights);
        }
    }
    best
}

/// `colors`, RGB, opaque.
fn opaque(colors: [[u8; 3]; 2]) -> [[u8; 4]; 2] {
    colors.map(|[red, green, blue]| [red, green, blue, 255])
}

/// The endpoints along `texels`' principal axis, then by least squares for the weights `at`, of their RGB, opaque, if
/// every alpha is 255, or of their RGBA.
fn fit(texels: &[[u8; 4]; 16], at: Option<&[f32; 16]>) -> Option<[[u8; 4]; 2]> {
    let opaque_block = texels.iter().all(|texel| texel[3] == 255);
    match (at, opaque_block) {
        (None, true) => Some(opaque(fit::principal::<3>(texels))),
        (None, false) => Some(fit::principal::<4>(texels)),
        (Some(at), true) => fit::least_squares::<3>(texels, at).map(opaque),
        (Some(at), false) => fit::least_squares::<4>(texels, at),
    }
}

/// One 4×4 block of `texels`, each in its row's order, the rows top first, as 16 bytes of BC7.
pub fn block(texels: &[[u8; 4]; 16]) -> [u8; 16] {
    let fractions = WEIGHTS.map(|weight| weight as f32 / 64.0);
    let mut chosen = best(
        texels,
        fit(texels, None).expect("a principal axis always fits"),
        u32::MAX,
    );
    for _ in 0..2 {
        let at = chosen.2.map(|index| fractions[usize::from(index)]);
        let Some(colors) = fit(texels, Some(&at)) else {
            break;
        };
        let next = best(texels, colors, chosen.0);
        if next.0 >= chosen.0 {
            break;
        }
        chosen = next;
    }
    let (_, mut ends, mut weights) = chosen;
    // The first texel's weight is stored without its top bit, so it must be less than 8: swap the endpoints and turn the
    // weights about if not.
    if weights[0] >= 8 {
        ends.swap(0, 1);
        weights = weights.map(|index| 15 - index);
    }
    // Mode 6: six zeros and a one, the endpoints by channel, the low then the high, the shared bits, then the weights.
    let mut bits: u128 = 1 << 6;
    let mut at = 7;
    let mut put = |value: u128, width: u32| {
        bits |= value << at;
        at += width;
    };
    for channel in 0..4 {
        for end in &ends {
            put(u128::from(end.channels[channel]), 7);
        }
    }
    put(u128::from(ends[0].bit), 1);
    put(u128::from(ends[1].bit), 1);
    for (index, weight) in weights.iter().enumerate() {
        put(u128::from(*weight), if index == 0 { 3 } else { 4 });
    }
    bits.to_le_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_is_read_back_by_another_decoder_closely() {
        let cases: [[[u8; 4]; 16]; 4] = [
            std::array::from_fn(|index| [(index % 4 * 60) as u8, 40, 200, 255]),
            std::array::from_fn(|index| [(255 - index * 17) as u8, (index * 8) as u8, 30, 255]),
            [[90, 120, 33, 255]; 16],
            std::array::from_fn(|index| {
                let hash = crate::noise::hash(index as u32, 0, 4);
                [hash as u8, (hash >> 8) as u8, (hash >> 16) as u8, 255]
            }),
        ];
        for (case, texels) in cases.iter().enumerate() {
            let block = block(texels);
            let mut decoded = [0u8; 64];
            bcdec_rs::bc7(&block, &mut decoded, 16);
            for (index, want) in texels.iter().enumerate() {
                let got = &decoded[index * 4..index * 4 + 4];
                assert!(got[3] >= 254, "{case} {index}");
                for channel in 0..3 {
                    let error = (i32::from(got[channel]) - i32::from(want[channel])).abs();
                    // Ramps within half of one of the 16 weights' steps, and noise, which no line through colours
                    // holds, loosely.
                    let bound = if case == 3 { 160 } else { 10 };
                    assert!(error <= bound, "{case} {index}: {got:?} for {want:?}");
                }
            }
        }
        // Alpha, where it varies, as a height does.
        let heights: [[u8; 4]; 16] = std::array::from_fn(|index| {
            let t = index as u8 * 12;
            [40 + t, 30 + t / 2, 20, 30 + t]
        });
        let mut decoded = [0u8; 64];
        bcdec_rs::bc7(&block(&heights), &mut decoded, 16);
        for (index, want) in heights.iter().enumerate() {
            for channel in 0..4 {
                let error =
                    (i32::from(decoded[index * 4 + channel]) - i32::from(want[channel])).abs();
                assert!(
                    error <= 6,
                    "{index} {channel}: {:?} for {want:?}",
                    &decoded[index * 4..index * 4 + 4]
                );
            }
        }
        // The first weight's top bit is never set.
        let swapped: [[u8; 4]; 16] = std::array::from_fn(|index| {
            let value = 255 - index as u8 * 16;
            [value, value, value, 255]
        });
        let block = block(&swapped);
        assert_eq!(u128::from_le_bytes(block) & 0x7f, 1 << 6);
        let mut decoded = [0u8; 64];
        bcdec_rs::bc7(&block, &mut decoded, 16);
        let (first, last) = (decoded[0], decoded[60]);
        assert!(first >= 250 && last <= 20, "{first} {last}");
    }
}
