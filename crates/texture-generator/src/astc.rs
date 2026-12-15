//! ASTC's 4×4 blocks, as the Quest's GPU samples them, 8 bits a texel, in two configurations only, each of one
//! partition and one plane, its endpoints direct and of 256 levels, 8 bits each, so that every value is whole bits and
//! none needs ASTC's trits or quints: an opaque block's two RGB endpoints (colour endpoint mode 8) with a 4×4 grid of
//! weights of 8 levels, 3 bits each; and a block whose alpha varies, as a base colour's height does, its two RGBA
//! endpoints (colour endpoint mode 12) with weights of 4 levels, 2 bits each, as many as leave room for alpha's
//! endpoints. Each block's endpoints are fitted along its colours' principal axis, then refined by least squares, its
//! weights chosen exactly against how a GPU decodes them. See ARM's ASTC specification, in the Khronos Data Format
//! Specification, chapter 23.
use crate::fit;

/// An opaque block's mode: a 4×4 grid of weights, one plane, weights of 8 levels (`QUANT_8`).
const BLOCK_MODE: u128 = 0x53;
/// Colour endpoint mode 8, LDR RGB direct.
const MODE: u128 = 8;
/// What each of the 8 weight levels is, out of 64, as a decoder unquantizes them: 3 bits replicated to 6, and one more
/// above 32.
const WEIGHTS: [u32; 8] = [0, 9, 18, 27, 37, 46, 55, 64];
/// A block with alpha's mode: a 4×4 grid of weights, one plane, weights of 4 levels (`QUANT_4`).
const ALPHA_BLOCK_MODE: u128 = 0x42;
/// Colour endpoint mode 12, LDR RGBA direct.
const ALPHA_MODE: u128 = 12;
/// What each of the 4 weight levels is, out of 64: 2 bits replicated to 6, and one more above 32.
const ALPHA_WEIGHTS: [u32; 4] = [0, 21, 43, 64];

/// What a texel of a block with endpoints `low` and `high` decodes to at weight `weight`, in bytes' units, as a GPU
/// reads it: in sRGB, its top 8 bits, which are then decoded from sRGB; in linear, its 16 bits, as a fraction.
fn decoded(low: u8, high: u8, weight: u32, srgb: bool) -> f32 {
    let expand = |value: u8| {
        if srgb {
            u32::from(value) << 8 | 0x80
        } else {
            u32::from(value) * 257
        }
    };
    let value = (expand(low) * (64 - weight) + expand(high) * weight + 32) >> 6;
    if srgb {
        (value >> 8) as f32
    } else {
        value as f32 / 257.0
    }
}

/// The squared error of `texels`' first `N` channels with endpoints `ends`, each texel at its best of the weights
/// `levels`, and those weights' indices.
fn weigh<const N: usize>(
    texels: &[[u8; 4]; 16],
    ends: [[u8; N]; 2],
    levels: &[u32],
    srgb: bool,
) -> (f32, [u8; 16]) {
    let mut chosen = [0u8; 16];
    let mut total = 0.0;
    for (texel, chosen) in texels.iter().zip(&mut chosen) {
        let mut best = f32::MAX;
        for (level, weight) in levels.iter().enumerate() {
            let error: f32 = (0..N)
                .map(|channel| {
                    let difference = decoded(ends[0][channel], ends[1][channel], *weight, srgb)
                        - f32::from(texel[channel]);
                    difference * difference
                })
                .sum();
            if error < best {
                best = error;
                *chosen = level as u8;
            }
        }
        total += best;
    }
    (total, chosen)
}

/// The endpoints of `texels`' first `N` channels, and each texel's index among the weights `levels`: along their
/// principal axis, then by least squares, keeping what is better; the endpoints ordered as a decoder wants them, the
/// first's RGB summing to no more than the second's, lest it swap them and contract blue, the weights turned about to
/// match, which the levels are symmetric for.
fn fitted<const N: usize>(
    texels: &[[u8; 4]; 16],
    levels: &[u32],
    srgb: bool,
) -> ([[u8; N]; 2], [u8; 16]) {
    let mut best = {
        let ends = fit::principal::<N>(texels);
        let (error, weights) = weigh(texels, ends, levels, srgb);
        (error, ends, weights)
    };
    // Least squares, given the weights chosen, twice, keeping what is better.
    for _ in 0..2 {
        let at: [f32; 16] =
            std::array::from_fn(|index| levels[usize::from(best.2[index])] as f32 / 64.0);
        let Some(ends) = fit::least_squares::<N>(texels, &at) else {
            break;
        };
        let (error, weights) = weigh(texels, ends, levels, srgb);
        if error >= best.0 {
            break;
        }
        best = (error, ends, weights);
    }
    let (_, mut ends, mut weights) = best;
    let sum = |end: &[u8; N]| end[..3].iter().map(|value| u32::from(*value)).sum::<u32>();
    if sum(&ends[1]) < sum(&ends[0]) {
        ends.swap(0, 1);
        let last = levels.len() as u8 - 1;
        weights = weights.map(|level| last - level);
    }
    (ends, weights)
}

/// One 4×4 block of RGBA `texels`, each in its row's order, the rows top first, as 16 bytes of ASTC, its colours
/// encoded as sRGB if `srgb`, otherwise linear, its alpha linear: an opaque block, every alpha 255, as RGB with weights
/// of 8 levels; any other as RGBA with weights of 4.
pub fn block(texels: &[[u8; 4]; 16], srgb: bool) -> [u8; 16] {
    let opaque = texels.iter().all(|texel| texel[3] == 255);
    let (mut bits, endpoints, weights, width) = if opaque {
        let (ends, weights) = fitted::<3>(texels, &WEIGHTS, srgb);
        let mut endpoints = [[0u8; 4]; 2];
        for (end, values) in endpoints.iter_mut().zip(ends) {
            end[..3].copy_from_slice(&values);
        }
        (BLOCK_MODE | MODE << 13, (endpoints, 3), weights, 3)
    } else {
        let (ends, weights) = fitted::<4>(texels, &ALPHA_WEIGHTS, srgb);
        (ALPHA_BLOCK_MODE | ALPHA_MODE << 13, (ends, 4), weights, 2)
    };
    // The endpoints from bit 17 up: red's low and high, then green's, then blue's, then alpha's.
    let (ends, channels) = endpoints;
    for channel in 0..channels {
        for (end, values) in ends.iter().enumerate() {
            bits |= u128::from(values[channel]) << (17 + 8 * (channel * 2 + end));
        }
    }
    // The weights from the top bit down, their bits in reverse.
    for (index, level) in weights.iter().enumerate() {
        for bit in 0..width {
            if level >> bit & 1 == 1 {
                bits |= 1 << (127 - (width * index + bit));
            }
        }
    }
    bits.to_le_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(block: [u8; 16], srgb: bool) -> [[u8; 4]; 16] {
        let mut texels = [[0u8; 4]; 16];
        assert!(astc_decode::astc_decode_block(
            &block,
            astc_decode::Footprint::new(4, 4),
            |x, y, color| {
                texels[(y * 4 + x) as usize] = color;
            }
        ));
        let _ = srgb;
        texels
    }

    fn block_of(texel: impl Fn(usize) -> [u8; 4]) -> [[u8; 4]; 16] {
        std::array::from_fn(texel)
    }

    #[test]
    fn a_block_whose_alpha_varies_is_read_back_with_its_alpha_as_it_was_meant() {
        // A height rising with the colour, a height across a flat colour, and noise in all four channels.
        let cases = [
            block_of(|index| {
                let t = index as u8 * 12;
                [40 + t, 30 + t / 2, 20, 30 + t]
            }),
            block_of(|index| [90, 120, 33, (index % 4 * 70) as u8]),
            block_of(|index| {
                let hash = crate::noise::hash(index as u32, 1, 9);
                [
                    hash as u8,
                    (hash >> 8) as u8,
                    (hash >> 16) as u8,
                    (hash >> 24) as u8,
                ]
            }),
        ];
        for (case, texels) in cases.iter().enumerate() {
            for srgb in [false, true] {
                let encoded = block(texels, srgb);
                let bits = u128::from_le_bytes(encoded);
                assert_eq!(bits & 0x1fff, ALPHA_BLOCK_MODE);
                assert_eq!(bits >> 13 & 0xf, ALPHA_MODE);
                let read = decode(encoded, srgb);
                for (index, (got, want)) in read.iter().zip(texels).enumerate() {
                    let level = (0..2).fold(0usize, |level, bit| {
                        level | ((bits >> (127 - (2 * index + bit)) & 1) as usize) << bit
                    });
                    for channel in 0..4 {
                        let end =
                            |end: usize| ((bits >> (17 + 8 * (channel * 2 + end))) & 0xff) as u8;
                        let meant = decoded(end(0), end(1), ALPHA_WEIGHTS[level], srgb);
                        assert!(
                            (f32::from(got[channel]) - meant).abs() <= 0.51,
                            "{case} {srgb} {index} {channel}: {got:?} {meant}"
                        );
                        let error = (i32::from(got[channel]) - i32::from(want[channel])).abs();
                        let bound = if case == 2 { 180 } else { 40 };
                        assert!(
                            error <= bound,
                            "{case} {srgb} {index}: {got:?} for {want:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_block_is_read_back_by_another_decoder_as_it_was_meant() {
        // A ramp across, a ramp of two colours, a flat colour, noise, two colours, and a ramp whose ends the encoder
        // swaps, lest the decoder swap them.
        let cases = [
            block_of(|index| [(index % 4 * 60) as u8, 40, 200, 255]),
            block_of(|index| {
                let t = index as u32 * 17;
                [(255 - t) as u8, (t / 2) as u8, 30, 255]
            }),
            block_of(|_| [90, 120, 33, 255]),
            block_of(|index| {
                let hash = crate::noise::hash(index as u32, 0, 4);
                [hash as u8, (hash >> 8) as u8, (hash >> 16) as u8, 255]
            }),
            block_of(|index| {
                if index < 8 {
                    [250, 250, 250, 255]
                } else {
                    [3, 2, 1, 255]
                }
            }),
            // Red rising as green and blue fall further, so that the end its axis puts first has the greater sum, and
            // the encoder swaps them.
            block_of(|index| {
                let index = index as u8;
                [index * 13, 150 - index * 10, 150 - index * 10, 255]
            }),
        ];
        for (case, texels) in cases.iter().enumerate() {
            for srgb in [false, true] {
                let encoded = block(texels, srgb);
                let read = decode(encoded, srgb);
                for (index, (got, want)) in read.iter().zip(texels).enumerate() {
                    assert_eq!(got[3], 255, "{case} {index}");
                    for channel in 0..3 {
                        let error = (i32::from(got[channel]) - i32::from(want[channel])).abs();
                        // Exactly as this encoder expects it decoded, which in sRGB is its top byte.
                        let (ends, levels) = {
                            let ends = [
                                [0, 2, 4].map(|at| {
                                    ((u128::from_le_bytes(encoded) >> (17 + 8 * at)) & 0xff) as u8
                                }),
                                [1, 3, 5].map(|at| {
                                    ((u128::from_le_bytes(encoded) >> (17 + 8 * at)) & 0xff) as u8
                                }),
                            ];
                            let bits = u128::from_le_bytes(encoded);
                            let level = (0..3).fold(0u32, |level, bit| {
                                level | ((bits >> (127 - (3 * index + bit)) & 1) as u32) << bit
                            });
                            (ends, level)
                        };
                        let meant = decoded(
                            ends[0][channel],
                            ends[1][channel],
                            WEIGHTS[levels as usize],
                            srgb,
                        );
                        assert!(
                            (f32::from(got[channel]) - meant).abs() <= 0.51,
                            "{case} {index} {got:?} {meant}"
                        );
                        // A flat colour and two colours closely, ramps within half of one of the 8 weights' steps,
                        // and noise, which no line through colours holds, loosely.
                        let bound = match case {
                            2 | 4 => 4,
                            3 => 160,
                            _ => 20,
                        };
                        assert!(
                            error <= bound,
                            "{case} {srgb} {index}: {got:?} for {want:?}"
                        );
                    }
                }
            }
        }
    }
}
