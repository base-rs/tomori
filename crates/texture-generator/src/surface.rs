// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The surfaces generated: what each texel of a tile is, its colour in linear light and its height, from its place in
//! the tile and a seed. Each is made of [`crate::noise`], so each tiles. Its height bends its normal map, and, as its
//! base colour's alpha, says how high it stands among the layers it meets: gravel's stones above the earth they lie on,
//! the earth's pebbles and the grass's blades above the hollows between them, so that one layer gives way to another
//! in its hollows first.
use crate::noise::{cells, fractal, hash, ridged, smoothstep, unit, value};

/// A tiling surface the generator makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Surface {
    /// Packed earth, a farmyard's or a trail's: softly mottled, with fine grit, a few pebbles pressed into it and rare,
    /// faint dry cracks, calm enough not to speckle seen from a few metres away.
    Earth,
    /// Weathered rock: broad undulations, granular speckle, fissures and a little lichen.
    Stone,
    /// A tree's bark: fine, long fissures running up the trunk, narrow ridges between them and fibres along them.
    Bark,
    /// Short pasture seen from above: blades in every direction, lighter and darker in broad patches, a little dry in
    /// places, thinning here and there to the soil beneath, lowest where it thins.
    Grass,
    /// Small stones packed together, each rounded and its own shade of grey or brown, grit and dark soil between them.
    Gravel,
    /// Soft cushions of moss, green to yellow-green, finely furred, dark in the crevices between them.
    Moss,
}

impl Surface {
    /// Every surface, in the order they were added.
    pub const ALL: [Surface; 6] = [
        Surface::Earth,
        Surface::Stone,
        Surface::Bark,
        Surface::Grass,
        Surface::Gravel,
        Surface::Moss,
    ];

    /// Its name, as its textures are named.
    pub fn name(self) -> &'static str {
        match self {
            Surface::Earth => "earth",
            Surface::Stone => "stone",
            Surface::Bark => "bark",
            Surface::Grass => "grass",
            Surface::Gravel => "gravel",
            Surface::Moss => "moss",
        }
    }

    /// Its height as its base colour's alpha holds it, from 0, the lowest, to 1, the highest.
    pub(crate) fn alpha(self, height: f32) -> f32 {
        height.clamp(0.0, 1.0)
    }

    /// How steeply its height bends its normals: the slope of a normal for a rise of its whole height over one texel of
    /// a 1,024 texel tile.
    pub(crate) fn relief(self) -> f32 {
        match self {
            Surface::Earth => 6.0,
            Surface::Stone => 6.0,
            Surface::Bark => 7.0,
            Surface::Grass => 5.0,
            Surface::Gravel => 8.0,
            Surface::Moss => 4.0,
        }
    }

    /// The texel at `(u, v)` of the tile, each from 0 to 1: its colour, linear RGB, and its height, from 0 to about 1.
    pub(crate) fn texel(self, u: f32, v: f32, seed: u32) -> ([f32; 3], f32) {
        match self {
            Surface::Earth => earth(u, v, seed),
            Surface::Stone => stone(u, v, seed),
            Surface::Bark => bark(u, v, seed),
            Surface::Grass => grass(u, v, seed),
            Surface::Gravel => gravel(u, v, seed),
            Surface::Moss => moss(u, v, seed),
        }
    }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|channel| a[channel] + (b[channel] - a[channel]) * t)
}

fn scale(color: [f32; 3], by: f32) -> [f32; 3] {
    color.map(|channel| channel * by)
}

/// Pebbles on a lattice of `cells`, about a `fill` of the cells holding one: how much of one covers `(u, v)`, from 0 to
/// 1, how high it stands there, and its own shade.
fn pebbles(u: f32, v: f32, cells_across: u32, fill: f32, seed: u32) -> (f32, f32, f32) {
    let near = cells(u, v, (cells_across, cells_across), seed);
    let size = unit(hash(near.id, 1, seed));
    if size > fill {
        return (0.0, 0.0, 0.0);
    }
    let radius = 0.22 + 0.2 * unit(hash(near.id, 2, seed));
    // Each pebble a little oval, turned its own way.
    let turn = unit(hash(near.id, 3, seed));
    let (ox, oy) = near.offset;
    let (along, across) = (
        ox * turn + oy * (1.0 - turn),
        (oy * turn - ox * (1.0 - turn)) * 1.35,
    );
    let distance = (along * along + across * across).sqrt() / radius;
    let cover = smoothstep(1.0, 0.82, distance);
    let dome = (1.0 - distance.min(1.0) * distance.min(1.0)).sqrt();
    (cover, dome * cover, unit(hash(near.id, 4, seed)))
}

/// Packed earth: brown, mottled darker and lighter over tens of centimetres, a little gritty, with a sparse scatter of
/// small pebbles of nearly its own colour pressed into it, and rare, faint dry cracks.
fn earth(u: f32, v: f32, seed: u32) -> ([f32; 3], f32) {
    let soil = [0.26, 0.17, 0.10];
    let dark = [0.19, 0.125, 0.075];
    let dusty = [0.31, 0.235, 0.16];
    let mottle = fractal(u, v, (4, 4), 5, 0.55, seed);
    let dust = fractal(u, v, (7, 7), 3, 0.5, seed ^ 0x11);
    let grit =
        value(u, v, (256, 256), seed ^ 0x22) * 0.6 + value(u, v, (128, 128), seed ^ 0x33) * 0.4;
    let mut color = mix(dark, soil, smoothstep(0.15, 0.85, mottle));
    color = mix(color, dusty, smoothstep(0.55, 0.85, dust) * 0.35);
    color = scale(color, 0.95 + 0.1 * grit);
    let mut height = 0.35 * mottle + 0.08 * grit;
    // Pebbles, few, larger then smaller, a shade paler and greyer than the earth, more felt than seen.
    for (cells_across, fill, lift, stone_seed) in [(24, 0.07, 0.4, 0x44), (60, 0.05, 0.2, 0x55)] {
        let (cover, dome, shade) = pebbles(u, v, cells_across, fill, seed ^ stone_seed);
        let pebble = mix([0.25, 0.20, 0.15], [0.29, 0.24, 0.18], shade);
        color = mix(color, pebble, cover * 0.4);
        height += dome * lift;
    }
    // Dry cracks, thin and wandering, only where the earth is broken.
    let wobble = (
        fractal(u, v, (12, 12), 3, 0.5, seed ^ 0x88) - 0.5,
        fractal(u, v, (12, 12), 3, 0.5, seed ^ 0x99) - 0.5,
    );
    let split = cells(
        u + 0.04 * wobble.0,
        v + 0.04 * wobble.1,
        (6, 6),
        seed ^ 0x66,
    );
    let edge = split.second - split.nearest;
    let broken = smoothstep(0.65, 0.85, fractal(u, v, (3, 3), 2, 0.5, seed ^ 0x77));
    let crack = smoothstep(0.02, 0.0, edge) * broken;
    color = scale(color, 1.0 - 0.12 * crack);
    height -= 0.2 * crack;
    (color, height)
}

/// Weathered grey rock: broad undulations, fine granular light and dark speckle, thin jagged fissures felt more in its
/// relief than seen in its colour, and soft patches of pale lichen.
fn stone(u: f32, v: f32, seed: u32) -> ([f32; 3], f32) {
    let grey = [0.27, 0.27, 0.26];
    let warm = [0.30, 0.28, 0.25];
    let cool = [0.22, 0.23, 0.24];
    let broad = fractal(u, v, (3, 3), 6, 0.55, seed);
    let tint = fractal(u, v, (5, 5), 3, 0.5, seed ^ 0x101);
    let speckle = value(u, v, (300, 300), seed ^ 0x202);
    let grain = value(u, v, (150, 150), seed ^ 0x303);
    let mut color = mix(cool, warm, smoothstep(0.3, 0.7, tint));
    color = mix(color, grey, 0.4);
    color = scale(color, 0.82 + 0.3 * broad);
    // Grains of light and dark minerals.
    color = scale(
        color,
        1.0 + 0.12 * smoothstep(0.75, 0.95, speckle) - 0.1 * smoothstep(0.3, 0.1, grain),
    );
    let fissure = smoothstep(0.95, 0.995, ridged(u, v, (4, 4), 6, 0.6, seed ^ 0x404));
    color = scale(color, 1.0 - 0.14 * fissure);
    // Lichen, in a few soft patches, pale green-grey, a little raised.
    let lichen = smoothstep(0.6, 0.72, fractal(u, v, (6, 6), 5, 0.55, seed ^ 0x505))
        * smoothstep(0.35, 0.65, fractal(u, v, (24, 24), 3, 0.5, seed ^ 0x606));
    color = mix(color, [0.32, 0.33, 0.27], lichen * 0.6);
    let height = 0.6 * broad + 0.08 * speckle + 0.06 * grain - 0.3 * fissure + 0.05 * lichen;
    (color, height)
}

/// Bark: fine, long fissures running up the trunk, `v` being up, a few centimetres apart and wandering a little, a
/// little darker and deeper than the narrow ridges between them, which split now and then, with fibres along them and
/// faint streaks of weathering, calm enough that a trunk reads as its colour from a few metres away.
fn bark(u: f32, v: f32, seed: u32) -> ([f32; 3], f32) {
    let brown = [0.15, 0.10, 0.07];
    let fissure_color = [0.095, 0.064, 0.047];
    let weathered = [0.185, 0.15, 0.12];
    // Fissures where noise across the trunk, hardly changing up it, crosses its middle, wandering sideways as it climbs.
    let wander = fractal(u, v, (5, 3), 3, 0.5, seed ^ 0x111) - 0.5;
    let ridges = ridged(u + 0.035 * wander, v, (26, 1), 3, 0.45, seed);
    // Each deep in places and shallow in others, along it.
    let depth = 0.45 + 0.55 * smoothstep(0.25, 0.7, value(u, v, (20, 5), seed ^ 0x777));
    let fissure = smoothstep(0.84, 0.98, ridges) * depth;
    // Finer cracks between them, shorter and fainter.
    let cracks = smoothstep(
        0.9,
        0.99,
        ridged(u + 0.015 * wander, v, (60, 3), 2, 0.4, seed ^ 0x222),
    ) * smoothstep(0.45, 0.7, value(u, v, (16, 6), seed ^ 0x333));
    let fibres =
        value(u, v, (240, 6), seed ^ 0x444) * 0.6 + value(u, v, (120, 3), seed ^ 0x555) * 0.4;
    // Weathering in long streaks, not patches.
    let streaks = fractal(u, v, (12, 1), 3, 0.5, seed ^ 0x666);
    let mut color = mix(
        brown,
        weathered,
        smoothstep(0.35, 0.75, streaks) * 0.45 * (1.0 - fissure),
    );
    color = scale(color, 0.93 + 0.14 * fibres);
    color = mix(
        color,
        fissure_color,
        (fissure + cracks * 0.5).min(1.0) * 0.6,
    );
    let height = 0.6 * (1.0 - fissure) - 0.2 * cracks + 0.1 * fibres + 0.06 * streaks;
    (color, height)
}

/// Strokes on a lattice of `across` cells a side that wraps, one about a point in each cell, each turned its own way,
/// up to `length` cells long either side of its point and `width` cells wide at its middle, tapering to its ends: how
/// much the strokes cover `(u, v)`, from 0 to 1, and the shade of the one that covers it most.
fn strokes(u: f32, v: f32, across: u32, length: f32, width: f32, seed: u32) -> (f32, f32) {
    let (x, y) = (u * across as f32, v * across as f32);
    let (column, row) = (x.floor(), y.floor());
    let mut found = (0.0f32, 0.0f32);
    for dy in -1i64..=1 {
        for dx in -1i64..=1 {
            let cell = |at: f32, step: i64| (at as i64 + step).rem_euclid(i64::from(across)) as u32;
            let id = hash(cell(column, dx), cell(row, dy), seed);
            let point = (
                column + dx as f32 + unit(id),
                row + dy as f32 + unit(hash(id, 1, seed)),
            );
            let way = (unit(hash(id, 2, seed)) - 0.5, unit(hash(id, 3, seed)) - 0.5);
            let norm = (way.0 * way.0 + way.1 * way.1).sqrt().max(1e-3);
            let way = (way.0 / norm, way.1 / norm);
            let (ox, oy) = (x - point.0, y - point.1);
            let along = ox * way.0 + oy * way.1;
            let aside = ox * way.1 - oy * way.0;
            let half = length * (0.6 + 0.4 * unit(hash(id, 4, seed)));
            let reach = (along / half).abs();
            let thick = width * (1.0 - 0.7 * reach.min(1.0));
            let cover = smoothstep(thick, thick * 0.35, aside.abs()) * smoothstep(1.0, 0.8, reach);
            if cover > found.0 {
                found = (cover, unit(hash(id, 5, seed)));
            }
        }
    }
    found
}

/// Short pasture from above: blades in every direction over a darker tangle beneath, lighter and darker in broad
/// patches, drier and yellower in places, and thinning here and there to the soil, lowest where it thins, so that at an
/// edge it gives way there first.
fn grass(u: f32, v: f32, seed: u32) -> ([f32; 3], f32) {
    let light = [0.13, 0.21, 0.075];
    let dark = [0.065, 0.12, 0.05];
    let dry = [0.19, 0.18, 0.085];
    let soil = [0.11, 0.08, 0.05];
    // Broad patches, faint, so that its tile's repeat is not seen across a field.
    let patch = fractal(u, v, (4, 4), 4, 0.55, seed);
    let dryness = fractal(u, v, (8, 8), 3, 0.5, seed ^ 0x10);
    let thin = smoothstep(0.64, 0.8, fractal(u, v, (16, 16), 3, 0.5, seed ^ 0x20));
    let mut color = mix(dark, light, 0.35 + 0.3 * smoothstep(0.2, 0.8, patch));
    color = mix(color, dry, smoothstep(0.55, 0.85, dryness) * 0.35);
    let (long, long_shade) = strokes(u, v, 90, 1.1, 0.16, seed ^ 0x30);
    let (short, short_shade) = strokes(u, v, 150, 0.9, 0.18, seed ^ 0x40);
    let (cover, shade) = if long >= short * 0.8 {
        (long, long_shade)
    } else {
        (short * 0.8, short_shade)
    };
    let blade = scale(color, 0.9 + 0.3 * shade);
    color = mix(scale(color, 0.6), blade, cover);
    color = mix(color, soil, thin * (1.0 - 0.6 * cover) * 0.5);
    let height = 0.3 + 0.15 * patch + 0.4 * cover - 0.25 * thin;
    (color, height)
}

/// Gravel: small rounded stones, packed but not touching, each its own size and shade of grey, some warmer, finely
/// speckled, with grit and dark soil between them, each stone highest in its middle.
fn gravel(u: f32, v: f32, seed: u32) -> ([f32; 3], f32) {
    let soil = [0.075, 0.065, 0.055];
    let grit_color = [0.15, 0.135, 0.12];
    let grey_dark = [0.17, 0.165, 0.155];
    let grey_light = [0.33, 0.315, 0.29];
    let warm = [0.30, 0.24, 0.18];
    // A stone of its own size about each point, rounded, a little oval, as far out as halfway to its neighbours at most.
    let round = |near: crate::noise::Cells, smallest: f32, seed: u32| {
        let size = smallest + (0.5 - smallest) * unit(hash(near.id, 4, seed));
        let squash = 0.75 + 0.25 * unit(hash(near.id, 5, seed));
        let (ox, oy) = near.offset;
        let distance = (ox * ox + (oy * squash) * (oy * squash)).sqrt() / size;
        let cover = smoothstep(1.0, 0.8, distance);
        let dome = (1.0 - distance.min(1.0) * distance.min(1.0)).sqrt();
        (cover, dome, size)
    };
    let stones = cells(u, v, (56, 56), seed);
    let (cover, dome, size) = round(stones, 0.36, seed);
    let grit = cells(u, v, (150, 150), seed ^ 0x55);
    let (grit_cover, grit_dome, _) = round(grit, 0.3, seed ^ 0x55);
    let shade = unit(hash(stones.id, 1, seed));
    let tint = unit(hash(stones.id, 2, seed));
    let mut pebble = mix(grey_dark, grey_light, shade);
    pebble = mix(pebble, warm, tint * 0.4);
    let speckle = value(u, v, (320, 320), seed ^ 0x66);
    pebble = scale(pebble, (0.9 + 0.2 * speckle) * (0.75 + 0.25 * dome));
    let between = mix(
        soil,
        scale(grit_color, 0.8 + 0.4 * unit(hash(grit.id, 1, seed))),
        grit_cover,
    );
    let color = mix(between, pebble, cover);
    let height = (0.1 + 0.2 * grit_dome * grit_cover).max(0.25 + 0.65 * dome * cover * size * 2.0);
    (color, height)
}

/// Moss: small soft cushions, green to yellow-green in broad, faint patches, finely furred, a little darker in the
/// crevices between them, each cushion highest in its middle, calm enough that a floor of it does not show its tile.
fn moss(u: f32, v: f32, seed: u32) -> ([f32; 3], f32) {
    let deep = [0.06, 0.1, 0.032];
    let bright = [0.12, 0.18, 0.045];
    let yellow = [0.16, 0.175, 0.06];
    let clumps = fractal(u, v, (6, 6), 5, 0.55, seed);
    let cushions = cells(u, v, (44, 44), seed ^ 0x11);
    let cushion = smoothstep(1.0, 0.2, cushions.nearest);
    let fuzz =
        value(u, v, (320, 320), seed ^ 0x22) * 0.6 + value(u, v, (160, 160), seed ^ 0x33) * 0.4;
    let mut color = mix(
        deep,
        bright,
        0.3 + 0.55 * smoothstep(0.15, 0.85, cushion * 0.35 + clumps * 0.65),
    );
    color = mix(
        color,
        yellow,
        smoothstep(0.6, 0.9, fractal(u, v, (9, 9), 3, 0.5, seed ^ 0x44)) * 0.25,
    );
    color = scale(color, 0.88 + 0.24 * fuzz);
    let height = 0.25 + 0.3 * cushion + 0.25 * clumps + 0.08 * fuzz;
    (color, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_surface_is_named_and_has_its_own_look() {
        assert_eq!(
            Surface::ALL.map(Surface::name),
            ["earth", "stone", "bark", "grass", "gravel", "moss"]
        );
        for surface in Surface::ALL {
            assert!(surface.relief() > 0.0);
            // Its texels vary, and differ from another seed's.
            let texels: Vec<_> = (0..64)
                .map(|step| surface.texel(step as f32 / 64.0, (step * 7 % 64) as f32 / 64.0, 1))
                .collect();
            let heights: Vec<f32> = texels.iter().map(|(_, height)| *height).collect();
            let low = heights.iter().copied().fold(f32::MAX, f32::min);
            let high = heights.iter().copied().fold(f32::MIN, f32::max);
            assert!(high - low > 0.1, "{surface:?}");
            assert_ne!(surface.texel(0.3, 0.3, 1), surface.texel(0.3, 0.3, 2));
            for (color, height) in texels {
                assert!(color.iter().all(|channel| (0.0..=1.0).contains(channel)));
                assert!((0.0..=1.0).contains(&surface.alpha(height)));
            }
        }
    }
}
