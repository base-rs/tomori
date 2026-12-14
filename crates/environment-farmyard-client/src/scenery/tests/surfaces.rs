// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The farmyard's earth, stone and bark, laid with the textures its server serves, each by its own coordinates: from
//! the census's viewpoints, the upper terrace and the waterfall rock, through a Quest 3's eyes, High and Ultra draw them
//! alike, each viewpoint about as bright as before on the whole, while Low draws exactly what any tier draws before the
//! textures have arrived. See `design/rendering.md` and `design/farmyard.md`.
use std::sync::OnceLock;

use super::culling::{quest_eyes, viewpoints};
use super::*;
use tomori_environment_farmyard::textures as farmyard_textures;
use tomori_render::graphics::Renderer;
use tomori_render::scenery::Sceneries;
use tomori_render::tiers::Tier;
use tomori_scene::environment::Environment;

const FARMYARD: Environment = Environment::new(crate::ID).with_version(crate::VERSION);
const SIZE: (u32, u32) = (224, 212);
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// A library holding the farmyard's textures, as a client's cache does once it has fetched them; or holding nothing, as
/// a client's does before.
fn library(served: bool) -> &'static Library {
    static SERVED: OnceLock<&'static Library> = OnceLock::new();
    static EMPTY: OnceLock<&'static Library> = OnceLock::new();
    if served {
        SERVED.get_or_init(|| {
            let library: &'static Library = Box::leak(Box::default());
            library.add(farmyard_textures::Generated);
            library
        })
    } else {
        EMPTY.get_or_init(|| Box::leak(Box::default()))
    }
}

/// A renderer drawing the farmyard in `tier`, its textures read from `library`, its clock held still.
fn renderer(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    tier: Tier,
    library: &'static Library,
) -> Renderer {
    let mut sceneries = Sceneries::empty();
    sceneries.register_versioned(crate::ID, crate::VERSION, move |target| {
        Box::new(
            Farmyard::with_clock(target, &Coop::Built, Library::shared(), Clock::Held(2.0))
                .with_textures_from(library),
        )
    });
    let mut renderer =
        Renderer::with_sceneries(device, queue, FORMAT, SIZE.0, SIZE.1, 4, &sceneries);
    renderer.set_environment(FARMYARD);
    renderer.set_tier(tier);
    renderer
}

/// What `renderer` draws through `clips` once its textures have had the frames to arrive, one a frame.
fn settled(gpu: &test_gpu::Gpu, renderer: &mut Renderer, clips: &[Mat4]) -> Vec<Vec<u8>> {
    let mut eyes = Vec::new();
    for _ in 0..farmyard_textures::SURFACES.len() * 2 + 2 {
        eyes = test_gpu::draw_eyes(gpu, renderer, SIZE, FORMAT, clips, Mat4::IDENTITY, &[]);
    }
    eyes
}

/// The mean luminance of `pixels`, sRGB, as their bytes' mean.
fn luminance(pixels: &[u8]) -> f32 {
    let sum: f32 = pixels
        .chunks(4)
        .map(|pixel| {
            0.2126 * f32::from(pixel[0])
                + 0.7152 * f32::from(pixel[1])
                + 0.0722 * f32::from(pixel[2])
        })
        .sum();
    sum / (pixels.len() / 4) as f32
}

/// The census's viewpoints, the upper terrace from where it is arrived at, facing the upper falls, and the waterfall rock
/// from the pool's edge.
fn every_viewpoint() -> Vec<(String, Vec3, f32)> {
    let heading = |from: Vec3, to: Vec3| {
        let way = to - from;
        (-way.x).atan2(-way.z)
    };
    let terrace = terrace::arrival() + Vec3::Y * 1.6;
    let rock = layout::WATERFALL_ROCK;
    let pool_edge = Vec3::new(rock.x + 2.6, rock.y + 1.3, rock.z + 2.2);
    viewpoints()
        .into_iter()
        .map(|(name, eyes, facing)| (name.to_owned(), eyes, facing))
        .chain([
            (
                "Upper terrace".to_owned(),
                terrace,
                heading(terrace, layout::UPPER_FALLS),
            ),
            (
                "Waterfall rock".to_owned(),
                pool_edge,
                heading(pool_edge, rock),
            ),
        ])
        .collect()
}

#[test]
fn earth_stone_and_bark_are_laid_with_their_textures_in_high_and_ultra_and_drawn_as_before_in_low_and_until_they_arrive()
 {
    test_gpu::with(|gpu| {
        let test_gpu::Gpu { device, queue, .. } = &gpu;
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut before = renderer(device, queue, Tier::High, library(false));
        let mut low = renderer(device, queue, Tier::Low, library(true));
        let mut high = renderer(device, queue, Tier::High, library(true));
        let mut ultra = renderer(device, queue, Tier::Ultra, library(true));
        for (name, eyes, facing) in every_viewpoint() {
            let clips = quest_eyes(eyes, facing);
            let [before, low, high, ultra] = [&mut before, &mut low, &mut high, &mut ultra]
                .map(|renderer| settled(&gpu, renderer, &clips));
            // In Low, with them, as in High without them.
            assert!(low == before, "{name}: Low drew otherwise than before");
            // High and Ultra alike but where the ground's third and fourth layers show, which Ultra samples and High
            // does not, otherwise than before wherever earth, stone, bark or the ground is seen, little of it from the
            // terrace, whose stones alone are, but about as bright on the whole.
            for (ultra, high) in ultra.iter().zip(&high) {
                let apart = ultra
                    .chunks(4)
                    .zip(high.chunks(4))
                    .filter(|(ultra, high)| {
                        ultra.iter().zip(*high).any(|(a, b)| a.abs_diff(*b) > 12)
                    })
                    .count();
                assert!(
                    apart * 20 < ultra.len() / 4,
                    "{name}: Ultra drew otherwise than High in {apart} pixels"
                );
                assert!((luminance(ultra) - luminance(high)).abs() < 1.5, "{name}");
            }
            let least = if name == "Upper terrace" {
                100
            } else {
                high[0].len() / 4 / 100
            };
            for (eye, (high, before)) in high.iter().zip(&before).enumerate() {
                let changed = high
                    .chunks(4)
                    .zip(before.chunks(4))
                    .filter(|(a, b)| a != b)
                    .count();
                assert!(
                    changed > least,
                    "{name}, eye {eye}: {changed} pixels changed"
                );
                let (now, was) = (luminance(high), luminance(before));
                assert!(
                    (now / was - 1.0).abs() < 0.08,
                    "{name}, eye {eye}: {now} where {was}"
                );
            }
        }
        assert!(pollster::block_on(scope.pop()).is_none());
    });
}
