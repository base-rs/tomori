// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Unwrapping a faceted solid, such as a rock, into texture coordinates in metres, so that a tiling texture runs on
//! across its edges rather than starting again on each face: its faces gathered into charts, each grown from its
//! largest face across the edges it shares with its neighbours, each neighbour unfolded flat about the edge it shares,
//! so that every face keeps its own shape and size, a metre of it a metre of texture, and every edge within a chart is
//! continuous; a chart takes no face that turns too far from its first, nor one that would overlap it, and its seams
//! fall on its faces' edges, where the shading already breaks. Its charts are laid side by side, apart, so that no two
//! faces share coordinates. Deterministic, from the faces alone. See `docs/proposals/material-model.md`, decision 2.
use std::collections::{HashMap, VecDeque};

use glam::{Vec2, Vec3};

/// How far a face may turn from its chart's first and still join it: the cosine of the angle between their normals,
/// about 70°, so that a chart wraps over a rock's shoulder but not round it.
const TURN: f32 = 0.34;

/// How far apart charts are laid, in metres.
const GAP: f32 = 0.05;

/// How much each triangle is shrunk towards its middle before it is tested for overlap, so that neighbours sharing an
/// edge or a corner do not count as overlapping.
const INSET: f32 = 1e-4;

/// A face's normal, from its first three corners, wound anticlockwise seen from outside.
fn normal(corners: &[Vec3]) -> Vec3 {
    (corners[1] - corners[0])
        .cross(corners[2] - corners[0])
        .normalize_or_zero()
}

/// A face's area, its fan's.
fn area(corners: &[Vec3]) -> f32 {
    (1..corners.len() - 1)
        .map(|index| {
            (corners[index] - corners[0])
                .cross(corners[index + 1] - corners[0])
                .length()
                * 0.5
        })
        .sum()
}

/// The directions across and down a face of normal `normal`, upright where it stands, as the material pipeline lays a
/// face's own plane: level across it, or along x where it faces nearly straight up or down; and down it, turning
/// anticlockwise from across about the face's back, so that a face's coordinates wind as its corners do.
fn upright(normal: Vec3) -> (Vec3, Vec3) {
    let level = Vec3::Y.cross(normal);
    let across = if level.length_squared() > 0.0625 {
        level.normalize()
    } else {
        (Vec3::X - normal * normal.x).normalize()
    };
    (across, across.cross(normal))
}

/// A position, quantised, so that corners at one place are found as one, whichever face they are drawn for.
type Key = [i64; 3];

/// `point`, quantised.
fn key(point: Vec3) -> Key {
    point.to_array().map(|value| (value * 1e5).round() as i64)
}

/// Whether the triangles `a` and `b` overlap, each shrunk a little, by separating axes.
fn overlaps(a: [Vec2; 3], b: [Vec2; 3]) -> bool {
    let shrink = |triangle: [Vec2; 3]| {
        let middle = (triangle[0] + triangle[1] + triangle[2]) / 3.0;
        triangle.map(|corner| corner + (middle - corner).normalize_or_zero() * INSET)
    };
    let (a, b) = (shrink(a), shrink(b));
    let separated = |edges: [Vec2; 3]| {
        (0..3).any(|index| {
            let edge = edges[(index + 1) % 3] - edges[index];
            let axis = Vec2::new(-edge.y, edge.x);
            let span = |triangle: [Vec2; 3]| {
                triangle
                    .iter()
                    .map(|corner| corner.dot(axis))
                    .fold((f32::MAX, f32::MIN), |(low, high), at| {
                        (low.min(at), high.max(at))
                    })
            };
            let (low_a, high_a) = span(a);
            let (low_b, high_b) = span(b);
            high_a <= low_b || high_b <= low_a
        })
    };
    !(separated(a) || separated(b))
}

/// The triangles of a face's fan, in its coordinates.
fn fan(coordinates: &[Vec2]) -> impl Iterator<Item = [Vec2; 3]> + '_ {
    (1..coordinates.len() - 1)
        .map(|index| [coordinates[0], coordinates[index], coordinates[index + 1]])
}

/// The texture coordinates, in metres, of each corner of each of `faces`, flat convex polygons of one solid, each wound
/// anticlockwise seen from outside, and the chart each face is in, numbered from 0: as the module says.
pub fn unwrap(faces: &[Vec<Vec3>]) -> (Vec<Vec<Vec2>>, Vec<usize>) {
    let count = faces.len();
    // Each edge, by its corners' places either way round, and the faces it is an edge of, with its first corner there.
    let mut edges: HashMap<(Key, Key), Vec<(usize, usize)>> = HashMap::new();
    for (face, corners) in faces.iter().enumerate() {
        for corner in 0..corners.len() {
            let (from, to) = (
                key(corners[corner]),
                key(corners[(corner + 1) % corners.len()]),
            );
            edges
                .entry((from.min(to), from.max(to)))
                .or_default()
                .push((face, corner));
        }
    }
    let mut laid: Vec<Option<Vec<Vec2>>> = vec![None; count];
    let mut charts = vec![usize::MAX; count];
    // The largest first, then the first drawn.
    let mut order: Vec<usize> = (0..count).collect();
    order.sort_by(|a, b| area(&faces[*b]).total_cmp(&area(&faces[*a])).then(a.cmp(b)));
    let mut chart = 0;
    for seed in order {
        if laid[seed].is_some() || faces[seed].len() < 3 {
            continue;
        }
        let facing = normal(&faces[seed]);
        let (across, down) = upright(facing);
        let origin = faces[seed][0];
        let first: Vec<Vec2> = faces[seed]
            .iter()
            .map(|corner| Vec2::new((*corner - origin).dot(across), (*corner - origin).dot(down)))
            .collect();
        let mut triangles: Vec<[Vec2; 3]> = fan(&first).collect();
        laid[seed] = Some(first);
        charts[seed] = chart;
        let mut queue = VecDeque::from([seed]);
        while let Some(face) = queue.pop_front() {
            let corners = &faces[face];
            for corner in 0..corners.len() {
                let (from, to) = (
                    key(corners[corner]),
                    key(corners[(corner + 1) % corners.len()]),
                );
                for &(other, at) in &edges[&(from.min(to), from.max(to))] {
                    if laid[other].is_some() || normal(&faces[other]).dot(facing) < TURN {
                        continue;
                    }
                    // Unfolded about the edge they share, from where it lies in the chart, turning as the face does: its
                    // first corner there is this face's corner at either end of the edge.
                    let theirs = &faces[other];
                    let (start, end) = (theirs[at], theirs[(at + 1) % theirs.len()]);
                    let ours = laid[face].as_ref().expect("laid already");
                    let (here, next) = (ours[corner], ours[(corner + 1) % corners.len()]);
                    let (start_laid, end_laid) = if key(start) == from {
                        (here, next)
                    } else {
                        (next, here)
                    };
                    let along = (end - start).normalize();
                    let aside = along.cross(normal(theirs));
                    let along_laid = (end_laid - start_laid).normalize();
                    let aside_laid = Vec2::new(-along_laid.y, along_laid.x);
                    let unfolded: Vec<Vec2> = theirs
                        .iter()
                        .map(|corner| {
                            start_laid
                                + along_laid * (*corner - start).dot(along)
                                + aside_laid * (*corner - start).dot(aside)
                        })
                        .collect();
                    if fan(&unfolded)
                        .any(|triangle| triangles.iter().any(|placed| overlaps(triangle, *placed)))
                    {
                        continue;
                    }
                    triangles.extend(fan(&unfolded));
                    laid[other] = Some(unfolded);
                    charts[other] = chart;
                    queue.push_back(other);
                }
            }
        }
        chart += 1;
    }
    // Each chart laid beside the last, apart.
    let mut laid: Vec<Vec<Vec2>> = laid
        .into_iter()
        .map(|coordinates| coordinates.unwrap_or_default())
        .collect();
    let mut cursor = 0.0;
    for number in 0..chart {
        let members: Vec<usize> = (0..count).filter(|face| charts[*face] == number).collect();
        let (low, high) = members
            .iter()
            .flat_map(|face| &laid[*face])
            .fold((Vec2::MAX, Vec2::MIN), |(low, high), at| {
                (low.min(*at), high.max(*at))
            });
        let offset = Vec2::new(cursor - low.x, -low.y);
        for face in members {
            for at in &mut laid[face] {
                *at += offset;
            }
        }
        cursor += high.x - low.x + GAP;
    }
    (laid, charts)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A low-poly boulder: two rings of `sides` corners about a crown, and a base, every face wound anticlockwise seen
    /// from outside.
    fn boulder(sides: usize) -> Vec<Vec<Vec3>> {
        let ring = |height: f32, reach: f32, turn: f32| -> Vec<Vec3> {
            (0..sides)
                .map(|side| {
                    let yaw = (side as f32 + turn) / sides as f32 * std::f32::consts::TAU;
                    let reach = reach * (0.9 + 0.2 * ((side * 7 % 5) as f32 / 5.0));
                    Vec3::new(yaw.sin() * reach, height, yaw.cos() * reach)
                })
                .collect()
        };
        let (lower, upper, crown) = (
            ring(0.0, 0.5, 0.0),
            ring(0.3, 0.35, 0.5),
            Vec3::new(0.02, 0.45, 0.0),
        );
        let mut faces = Vec::new();
        for side in 0..sides {
            let next = (side + 1) % sides;
            faces.push(vec![lower[side], lower[next], upper[side]]);
            faces.push(vec![lower[next], upper[next], upper[side]]);
            faces.push(vec![upper[side], upper[next], crown]);
        }
        faces.push(lower.iter().rev().copied().collect());
        faces
    }

    #[test]
    fn every_face_of_a_rock_is_laid_at_its_own_size_continuous_within_a_chart_and_seamed_only_on_edges()
     {
        for sides in [5, 8] {
            let faces = boulder(sides);
            let (laid, charts) = unwrap(&faces);
            // Every corner of every face laid, every face in a chart, and fewer charts than faces.
            assert_eq!(laid.len(), faces.len());
            for (face, coordinates) in faces.iter().zip(&laid) {
                assert_eq!(coordinates.len(), face.len());
            }
            let count = charts.iter().max().unwrap() + 1;
            assert!(charts.iter().all(|chart| *chart < count));
            assert!(
                count * 3 <= faces.len(),
                "{count} charts of {}",
                faces.len()
            );
            // Each face laid at its own size and shape: every edge as long, so a metre of it is a metre of texture.
            for (face, coordinates) in faces.iter().zip(&laid) {
                for corner in 0..face.len() {
                    let next = (corner + 1) % face.len();
                    let length = face[corner].distance(face[next]);
                    let laid_length = coordinates[corner].distance(coordinates[next]);
                    assert!(
                        (length - laid_length).abs() < 1e-4,
                        "{length} {laid_length}"
                    );
                }
                // Wound as it is, not mirrored.
                let laid_area: f32 = fan(coordinates)
                    .map(|[a, b, c]| (b - a).perp_dot(c - a) * 0.5)
                    .sum();
                assert!((laid_area.abs() - area(face)).abs() < 1e-4);
            }
            // Within a chart, faces sharing an edge share its coordinates; a seam lies only between charts, on an edge.
            let mut continuous = 0;
            for (first, corners) in faces.iter().enumerate() {
                for (second, others) in faces.iter().enumerate().skip(first + 1) {
                    let shared: Vec<(usize, usize)> = (0..corners.len())
                        .filter_map(|corner| {
                            others
                                .iter()
                                .position(|other| key(*other) == key(corners[corner]))
                                .map(|other| (corner, other))
                        })
                        .collect();
                    if shared.len() == 2 && charts[first] == charts[second] {
                        for (corner, other) in &shared {
                            if laid[first][*corner].distance(laid[second][*other]) < 1e-4 {
                                continuous += 1;
                            }
                        }
                    }
                }
            }
            assert!(continuous >= faces.len(), "{continuous}");
            // No two faces overlap, within a chart or between them.
            let triangles: Vec<(usize, [Vec2; 3])> = laid
                .iter()
                .enumerate()
                .flat_map(|(face, coordinates)| {
                    fan(coordinates).map(move |triangle| (face, triangle))
                })
                .collect();
            for (index, (face, triangle)) in triangles.iter().enumerate() {
                for (other, placed) in &triangles[index + 1..] {
                    assert!(
                        face == other || !overlaps(*triangle, *placed),
                        "{face} {other}"
                    );
                }
            }
        }
    }

    #[test]
    fn faces_that_would_overlap_where_they_are_unfolded_begin_another_chart() {
        // Ten faces about a point, ruffled up and down, whose corners there come to more than a turn: unfolded about
        // their edges, the last would lie over the first.
        let ring: Vec<Vec3> = (0..10)
            .map(|step| {
                let angle = step as f32 / 10.0 * std::f32::consts::TAU;
                Vec3::new(
                    angle.cos(),
                    if step % 2 == 0 { 0.2 } else { -0.2 },
                    angle.sin(),
                )
            })
            .collect();
        let faces: Vec<Vec<Vec3>> = (0..10)
            .map(|step| vec![Vec3::ZERO, ring[(step + 1) % 10], ring[step]])
            .collect();
        // None turns too far from another to join its chart: only overlapping parts them.
        for face in &faces {
            assert!(
                faces
                    .iter()
                    .all(|other| normal(face).dot(normal(other)) >= TURN)
            );
        }
        let (laid, charts) = unwrap(&faces);
        assert!(charts.iter().max().unwrap() > &0, "{charts:?}");
        let triangles: Vec<[Vec2; 3]> = laid
            .iter()
            .map(|coordinates| [coordinates[0], coordinates[1], coordinates[2]])
            .collect();
        for (index, triangle) in triangles.iter().enumerate() {
            for other in &triangles[index + 1..] {
                assert!(!overlaps(*triangle, *other));
            }
        }
    }

    #[test]
    fn triangles_overlap_only_where_their_insides_meet() {
        let triangle = [Vec2::ZERO, Vec2::X, Vec2::Y];
        assert!(overlaps(triangle, triangle));
        assert!(overlaps(
            triangle,
            [Vec2::splat(0.2), Vec2::new(2.0, 0.2), Vec2::new(0.2, 2.0)]
        ));
        // Sharing an edge or a corner is not overlapping.
        assert!(!overlaps(triangle, [Vec2::X, Vec2::Y, Vec2::ONE]));
        assert!(!overlaps(
            triangle,
            [Vec2::X, Vec2::new(2.0, 0.0), Vec2::new(2.0, 1.0)]
        ));
        // A face facing straight up is laid along x.
        assert_eq!(upright(Vec3::Y).0, Vec3::X);
        assert_eq!(upright(Vec3::X).0, Vec3::new(0.0, 0.0, -1.0));
        // A face wound against its neighbour, along their edge the same way, unfolds onto it, and so begins a chart of
        // its own.
        let first = vec![Vec3::ZERO, Vec3::X, Vec3::new(0.0, 0.0, -1.0)];
        let against = vec![Vec3::ZERO, Vec3::X, Vec3::new(0.5, 0.0, -0.5)];
        let (_, charts) = unwrap(&[first, against]);
        assert_eq!(charts, [0, 1]);
        // A sliver of a face is left out of every chart.
        let (laid, charts) = unwrap(&[vec![Vec3::ZERO, Vec3::X]]);
        assert!(laid[0].is_empty() && charts[0] == usize::MAX);
    }
}
