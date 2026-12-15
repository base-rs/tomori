// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Pictures of the farmyard's surfaces for review: the arrival, the trail's third station, the campsite, the upper
//! terrace, the waterfall rock and the meadow before the gate, wide, each through a Quest 3's left eye at a little over
//! half its size, and close-ups of the yard's earth, the waterfall rock, the campsite's clearing by the fire, a
//! podocarp's trunk and the trail's edge where it meets the meadow, drawn in the tier
//! `TOMORI_TIER` names, High by default, with its clock held still; only those `TOMORI_PREVIEWS` names, separated by
//! commas, if it names any. Run on a desktop GPU, not on CI's lavapipe, with what each picture's path starts with and,
//! optionally, what its name is followed by; each picture is written as the two about its name, then `.png`.
//!
//! ```sh
//! cargo run --release -p tomori-environment-farmyard-client --example material_previews -- ~/.cache/farmyard- -after
//! ```
use glam::{Mat4, Quat, Vec3};
use tomori_assets::Library;
use tomori_environment_farmyard::{backdrop, campsite, layout, terrace, trail};
use tomori_environment_farmyard_client::coop::Coop;
use tomori_environment_farmyard_client::scenery::{Clock, Farmyard};
use tomori_render::graphics::Renderer;
use tomori_render::scenery::Sceneries;
use tomori_render::test_gpu;
use tomori_render::tiers::Tier;
use tomori_scene::environment::Environment;
use tomori_scene::scene::headset::{Fov, View, view_projection};

const FARMYARD: Environment = Environment::new(tomori_environment_farmyard_client::ID)
    .with_version(tomori_environment_farmyard_client::VERSION);
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const VIEW: (u32, u32) = (960, 1006);
const CLOSE: (u32, u32) = (720, 720);

/// A Quest 3's left eye at `middle`, facing `heading`, looking 10° down.
fn left_eye(middle: Vec3, heading: f32) -> Mat4 {
    let facing = Quat::from_rotation_y(heading) * Quat::from_rotation_x(-10f32.to_radians());
    view_projection(&View {
        pose: tomori_scene::controller::Pose {
            position: (middle - facing * Vec3::X * 0.032).to_array(),
            orientation: facing.to_array(),
        },
        fov: Fov {
            left: (-52f32).to_radians(),
            right: 41f32.to_radians(),
            down: (-50f32).to_radians(),
            up: 40f32.to_radians(),
        },
    })
}

fn heading(from: Vec3, to: Vec3) -> f32 {
    let way = to - from;
    (-way.x).atan2(-way.z)
}

/// The viewpoints, each its name, where the eyes are and which way they face.
fn viewpoints() -> Vec<(&'static str, Vec3, f32)> {
    let at = |point: glam::Vec2, y: f32| Vec3::new(point.x, y, point.y);
    let arrival = layout::ARRIVAL + Vec3::Y * 1.6;
    let station = trail::STATIONS[2];
    let (_, along, _) = trail::frame(station.at);
    let clearing = at(station.clearing(), 1.6);
    let (middle, seat_along, length, _) = trail::seat();
    let seat = middle + Vec3::new(seat_along.x, 0.0, seat_along.y) * length * 0.35 + Vec3::Y * 1.15;
    let fire = campsite::FIRE;
    let terrace = terrace::arrival() + Vec3::Y * 1.6;
    let rock = layout::WATERFALL_ROCK;
    let pool_edge = Vec3::new(rock.x + 2.6, rock.y + 1.3, rock.z + 2.2);
    vec![
        ("arrival", arrival, heading(arrival, layout::ARRIVAL_FACING)),
        (
            "trail",
            clearing,
            heading(clearing, clearing + Vec3::new(along.x, 0.0, along.y)),
        ),
        (
            "campsite",
            seat,
            heading(seat, Vec3::new(fire.x - 0.5, 0.4, fire.z - 0.05)),
        ),
        ("terrace", terrace, heading(terrace, layout::UPPER_FALLS)),
        ("waterfall-rock", pool_edge, heading(pool_edge, rock)),
        // Across the meadow in front of the gate, along the trail, to judge the ground's repeats from 10 m and more.
        (
            "wide",
            Vec3::new(-1.5, 1.6, 4.2),
            heading(Vec3::new(-1.5, 1.6, 4.2), Vec3::new(10.0, 0.0, 9.0)),
        ),
    ]
}

/// The close-ups, each its name, where the eye is and what it looks at: the yard's earth before the arrival, looking
/// down; the waterfall rock; the campsite's clearing beside the fire; the podocarp with the most room before it towards
/// the yard; and the trail's edge where it meets the meadow, away from the yard and its clearings.
fn close_ups() -> Vec<(&'static str, Vec3, Vec3)> {
    let (edge_point, _, outward) = (0..trail::centreline().len())
        .map(trail::frame)
        .find(|(point, _, outward)| {
            let beside = *point + *outward * 2.0;
            layout::FENCE.distance(beside) > 2.5
                && trail::clearings()
                    .iter()
                    .all(|(middle, radius)| beside.distance(*middle) > radius + 3.0)
                && layout::nearest_river(beside).1 > 4.0
        })
        .expect("the trail's edge beside the meadow");
    let on_ground = |point: glam::Vec2, height: f32| Vec3::new(point.x, height, point.y);
    let arrival = Vec3::new(layout::ARRIVAL.x, 0.0, layout::ARRIVAL.z);
    let rock = layout::WATERFALL_ROCK;
    let fire = campsite::FIRE;
    let plants = backdrop::plants();
    let (trunk, target) = plants
        .iter()
        .filter(|plant| plant.kind == backdrop::Kind::Podocarp)
        .map(|plant| {
            let way = (-plant.at * Vec3::new(1.0, 0.0, 1.0)).normalize();
            let eye = plant.at + way * 2.2 + Vec3::Y * 1.6;
            let room = plants
                .iter()
                .filter(|other| other.at != plant.at)
                .map(|other| other.at.distance(eye))
                .fold(f32::MAX, f32::min);
            (room, eye, plant.at + Vec3::Y * 1.6)
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, eye, target)| (eye, target))
        .expect("a podocarp");
    vec![
        (
            "close-ground",
            arrival + Vec3::new(0.0, 1.1, 0.9),
            arrival + Vec3::new(0.0, 0.0, -0.3),
        ),
        ("close-rock", rock + Vec3::new(1.6, 0.9, 1.4), rock),
        (
            "close-fire",
            fire + Vec3::new(1.5, 1.3, 1.2),
            fire + Vec3::new(0.2, 0.0, 0.1),
        ),
        ("close-trunk", trunk, target),
        (
            "close-edge",
            on_ground(edge_point + outward * 1.9, 1.1),
            on_ground(edge_point + outward * 0.55, 0.0),
        ),
    ]
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("what the pictures' paths start with");
    let suffix = std::env::args().nth(2).unwrap_or_default();
    let tier = match std::env::var("TOMORI_TIER").as_deref() {
        Ok("low") => Tier::Low,
        Ok("ultra") => Tier::Ultra,
        _ => Tier::High,
    };
    // The farmyard's surfaces' textures, generated as its server generates them, as a client fetches them.
    tomori_environment_farmyard::textures::bundle();
    test_gpu::with(|gpu| {
        let test_gpu::Gpu { device, queue, .. } = &gpu;
        let mut sceneries = Sceneries::empty();
        sceneries.register_versioned(
            tomori_environment_farmyard_client::ID,
            tomori_environment_farmyard_client::VERSION,
            |target| {
                Box::new(Farmyard::with_clock(
                    target,
                    &Coop::Built,
                    Library::shared(),
                    Clock::Held(2.0),
                ))
            },
        );
        let renderer = |(width, height): (u32, u32)| {
            let mut renderer =
                Renderer::with_sceneries(device, queue, FORMAT, width, height, 4, &sceneries);
            renderer.set_environment(FARMYARD);
            renderer.set_tier(tier);
            renderer
        };
        let mut pictures: Vec<(&str, (u32, u32), Mat4)> = viewpoints()
            .into_iter()
            .map(|(name, eyes, facing)| (name, VIEW, left_eye(eyes, facing)))
            .collect();
        pictures.extend(close_ups().into_iter().map(|(name, eye, target)| {
            (
                name,
                CLOSE,
                glam::camera::rh::proj::directx::perspective(1.0, 1.0, 0.05, 400.0)
                    * glam::camera::rh::view::look_at_mat4(eye, target, Vec3::Y),
            )
        }));
        let mut view = renderer(VIEW);
        let mut close = renderer(CLOSE);
        // Only those `TOMORI_PREVIEWS` names, if it names any.
        let only = std::env::var("TOMORI_PREVIEWS").unwrap_or_default();
        pictures.retain(|(name, ..)| only.is_empty() || only.split(',').any(|only| only == *name));
        for (name, size, clip) in pictures {
            let renderer = if size == VIEW { &mut view } else { &mut close };
            // A few frames, so that its textures, which arrive one a frame, have.
            let mut eyes = Vec::new();
            for _ in 0..12 {
                eyes =
                    test_gpu::draw_eyes(&gpu, renderer, size, FORMAT, &[clip], Mat4::IDENTITY, &[]);
            }
            let image = image::RgbaImage::from_raw(size.0, size.1, eyes.remove(0))
                .expect("a picture of its size");
            let file = format!("{path}{name}{suffix}.png");
            image.save(&file).expect("the picture is saved");
            eprintln!("{file}");
        }
    });
}
