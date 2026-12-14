// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The farmyard's ground as layers: earth, grass, gravel and moss, in that order, each a tiling texture its server
//! generates, weighed at each corner of the ground by where it stands, by the rules here, so that the ground's faces
//! blend from one to the next rather than meet at a hard edge: earth on the yard, the trail's track, its clearings,
//! the way out through the gate and the campsite's clearing; grass on the meadow and the trail's verges, giving way to
//! earth over a soft, uneven edge; gravel about the coop and along the trail's crests; and moss by the pool and the
//! waterfall, at the river's edge, and on the upper terrace's floor, but where it is worn to stone. Where the
//! ground stands is all a client needs to weigh it, so every client weighs it alike. See `design/farmyard.md`.
use glam::{Vec2, Vec3, Vec4};

use crate::layout::{self, TERRACE};
use crate::{campsite, props::palette, terrace, trail};

/// The ground's layers, by name, each a surface of [`crate::textures`], the most prominent first.
pub const LAYERS: [&str; 4] = ["earth", "grass", "gravel", "moss"];

/// Each layer's own colour, linear RGB, which a face drawn of it, all of its weight, is drawn as, varied a little face
/// by face, as before it was a layer: the yard's earth, the meadow's grass, the trail's stones' grey and the terrace's
/// moss.
pub const COLORS: [Vec3; 4] = [
    palette::EARTH,
    palette::GRASS,
    trail::colors::STONE,
    terrace::paints::MOSS,
];

/// How far either way of an edge between earth and grass it blends, in metres.
const SOFT: f32 = 0.35;

/// Value noise from 0 up to 1 over the ground, on a lattice `cell` metres across, the same at a place every time.
fn noise(point: Vec2, cell: f32, seed: u32) -> f32 {
    let scaled = point / cell;
    let (floor, fraction) = (scaled.floor(), scaled - scaled.floor());
    let corner = |x: f32, y: f32| {
        let (x, y) = ((floor.x + x) as i32 as u32, (floor.y + y) as i32 as u32);
        crate::props::scatter(x.wrapping_mul(7919) ^ y.wrapping_mul(104_729) ^ seed)
    };
    let ease = fraction * fraction * (Vec2::splat(3.0) - 2.0 * fraction);
    let top = corner(0.0, 0.0) + (corner(1.0, 0.0) - corner(0.0, 0.0)) * ease.x;
    let bottom = corner(0.0, 1.0) + (corner(1.0, 1.0) - corner(0.0, 1.0)) * ease.x;
    top + (bottom - top) * ease.y
}

/// Hermite's smooth step from `edge0` to `edge1`, either way round.
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// How far `point` is outside `footprint`, or, negative, inside it.
fn outside(footprint: &layout::Footprint, point: Vec2) -> f32 {
    let middle = (footprint.low + footprint.high) * 0.5;
    let half = (footprint.high - footprint.low) * 0.5;
    let offset = (point - middle).abs() - half;
    offset.max(Vec2::ZERO).length() + offset.x.max(offset.y).min(0.0)
}

/// How far `point` is from the segment from `from` to `to`.
fn from_segment(point: Vec2, from: Vec2, to: Vec2) -> f32 {
    let along = to - from;
    let t = ((point - from).dot(along) / along.length_squared()).clamp(0.0, 1.0);
    point.distance(from + along * t)
}

/// How far `point` is from the trail's middle, round its loop or out through the gate.
fn from_trail(point: Vec2) -> f32 {
    let [inside, loop_] = trail::GATEWAY;
    trail::from_middle(point).min(from_segment(point, inside, loop_))
}

/// How much of the ground at `point` is packed earth, from 0 to 1, its edges moved by `wander`, up to a third of a
/// metre either way: the yard inside the fence, its clearings and the campsite's, each blending to grass over a soft,
/// uneven edge; and the trail's track, grass reaching onto its crests and blending to grass down its verges, to their
/// foot, where the meadow meets it.
fn earth(point: Vec2, wander: f32) -> f32 {
    let clearing = |middle: Vec2, radius: f32| {
        smoothstep(SOFT, -SOFT, point.distance(middle) - radius - 0.15 + wander)
    };
    let track = smoothstep(
        trail::FOOT,
        trail::HALF - 0.1,
        from_trail(point) + wander * 0.1,
    );
    trail::clearings()
        .into_iter()
        .map(|(middle, radius)| clearing(middle, radius))
        .chain([
            track,
            smoothstep(SOFT, -SOFT, outside(&layout::FENCE, point) + wander),
            clearing(
                Vec2::new(campsite::FIRE.x, campsite::FIRE.z),
                campsite::CLEARING,
            ),
        ])
        .fold(0.0, f32::max)
}

/// The weights of the ground's layers, [`LAYERS`], at `point`, summing to one.
pub fn weights(point: Vec3) -> Vec4 {
    weighed(point, true)
}

/// The weights of the meadow's layers at `point`, as [`weights`] but of no earth, since the earth's surfaces, the
/// yard's, the trail's and the clearings', are drawn over it, each blending into grass at its own edge: so that what
/// lies beneath them weighs nothing of them into the meadow beside them.
pub fn meadow(point: Vec3) -> Vec4 {
    weighed(point, false)
}

/// The weights of the ground's layers at `point`, of its earth if `earthen`.
fn weighed(point: Vec3, earthen: bool) -> Vec4 {
    let flat = Vec2::new(point.x, point.z);
    // The upper terrace's floor: moss, worn to stone in patches.
    if point.y > TERRACE - 0.5 {
        let worn = smoothstep(0.7, 1.2, terrace::worn(flat));
        return Vec4::new(0.0, 0.0, worn, 1.0 - worn);
    }
    // An uneven edge between earth and grass, a little further one way, then the other.
    let wander = (noise(flat, 0.9, 11) - 0.5) * 0.5 + (noise(flat, 0.35, 12) - 0.5) * 0.2;
    let earth = if earthen { earth(flat, wander) } else { 0.0 };
    // Gravel about the coop and along the trail's crests, in patches.
    let patchy = noise(flat, 0.6, 13);
    let gravel = (smoothstep(1.4, 0.6, outside(&layout::COOP, flat)) * 0.85)
        .max(smoothstep(0.07, 0.02, (from_trail(flat) - trail::HALF).abs()) * 0.3)
        * (0.6 + 0.8 * patchy);
    // Moss where it is damp: by the pool and the waterfall, and at the river's edge.
    let pool = Vec2::new(layout::POOL.x, layout::POOL.z);
    let (_, river) = layout::nearest_river(flat);
    let moss = (smoothstep(7.5, 3.5, flat.distance(pool)) * 0.8)
        .max(smoothstep(1.6, 0.6, river) * 0.5)
        * (0.5 + noise(flat, 1.3, 14));
    let gravel = gravel.clamp(0.0, 1.0);
    let moss = moss.clamp(0.0, 1.0) * (1.0 - gravel);
    let grass = (1.0 - earth) * (1.0 - gravel) * (1.0 - moss);
    let earth = earth * (1.0 - gravel) * (1.0 - moss);
    let weights = Vec4::new(earth, grass, gravel, moss);
    weights / (weights.x + weights.y + weights.z + weights.w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ground_is_weighed_by_where_it_stands() {
        let at = |x: f32, z: f32| weights(Vec3::new(x, 0.0, z));
        let strongest = |weights: Vec4| {
            weights
                .to_array()
                .iter()
                .enumerate()
                .fold((0, f32::MIN), |best, (index, weight)| {
                    if *weight > best.1 {
                        (index, *weight)
                    } else {
                        best
                    }
                })
                .0
        };
        // Earth in the yard's middle, grass well beyond the fence, gravel beside the coop and moss by the pool.
        assert_eq!(strongest(at(0.5, -4.0)), 0);
        let meadow = (0..200)
            .map(|step| Vec2::new(-11.0 + step as f32 * 0.1, 3.5))
            .find(|point| {
                earth(*point, 0.4) == 0.0
                    && from_trail(*point) > 1.5
                    && layout::nearest_river(*point).1 > 3.0
                    && point.distance(Vec2::new(layout::POOL.x, layout::POOL.z)) > 8.0
            })
            .expect("meadow before the fence");
        assert_eq!(strongest(at(meadow.x, meadow.y)), 1);
        let coop = (layout::COOP.low + layout::COOP.high) * 0.5;
        assert_eq!(strongest(at(coop.x, layout::COOP.high.y + 0.4)), 2);
        let pool = layout::POOL;
        let bank = weights(Vec3::new(pool.x + 3.0, 0.0, pool.z + 2.5));
        assert!(bank.w > 0.2, "{bank}");
        // The terrace's floor all moss, but where worn to stone.
        let floor = weights(Vec3::new(
            layout::UPPER_FALLS.x,
            TERRACE,
            layout::UPPER_FALLS.z,
        ));
        assert_eq!(floor.x + floor.y, 0.0);
        // Earth on the trail's middle, grass off it, between them a blend over a soft edge.
        // Where nothing else of earth is near, as a clearing or the yard.
        let (point, _, outward) = (0..trail::centreline().len())
            .map(trail::frame)
            .find(|(point, _, outward)| earth(*point + *outward * 1.6, 0.4) == 0.0)
            .expect("the trail runs through the meadow");
        let across = |distance: f32| {
            let point = point + outward * distance;
            weights(Vec3::new(point.x, 0.0, point.y))
        };
        // Its track's corners earth, its crests' gravelly, the foot of its verges grass, and between them a blend.
        assert!(
            across(trail::HALF - 0.08).x > 0.95,
            "{}",
            across(trail::HALF - 0.08)
        );
        assert!(across(trail::HALF).z > 0.1, "{}", across(trail::HALF));
        assert!(across(trail::FOOT).y > 0.8, "{}", across(trail::FOOT));
        assert!(across(1.6).y > 0.6, "{}", across(1.6));
        assert!((0..=16).any(|step| {
            let blend = across(trail::HALF + step as f32 * 0.01);
            blend.x > 0.2 && blend.y > 0.2
        }));
        // Every weight within its bounds, summing to one, and the same each time.
        for step in 0..400 {
            let point = Vec3::new(
                (step % 20) as f32 * 1.7 - 16.0,
                0.0,
                (step / 20) as f32 * 1.9 - 28.0,
            );
            let weights = weights(point);
            assert!(weights.cmpge(Vec4::ZERO).all() && weights.cmple(Vec4::ONE).all());
            assert!((weights.element_sum() - 1.0).abs() < 1e-5, "{weights}");
            assert_eq!(weights, super::weights(point));
        }
        assert_eq!(LAYERS.len(), COLORS.len());
        // The meadow weighs no earth, even where it lies beneath the yard's.
        assert_eq!(super::meadow(Vec3::new(0.5, 0.0, -4.0)).x, 0.0);
        assert!(super::meadow(Vec3::new(0.5, 0.0, -4.0)).y > 0.9);
        assert!((0.0..1.0).contains(&noise(Vec2::new(-3.7, 12.2), 0.5, 1)));
    }
}
