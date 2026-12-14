// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Layered surfaces, drawn on the shared test device: Low blends each layer's mean by the weights at each vertex,
//! exactly as one layer where they are all its; above it each pixel samples its strongest layers, meeting by their
//! heights, each layer's normal map bending the light where it is sampled; until their textures arrive, every tier
//! draws as Low; a mesh without weights draws the first layer; and no tier keeps more layers than the pipeline blends.
use tomori_world::material::{
    Layer as MaterialLayer, Surface, TextureReference, Transition, WeightSource,
};

use super::materials::{ktx2, library, material, seen, settle};
use super::*;

/// A square a metre across, level, facing up, drawn on both sides, each of its corners, from the origin along x, then
/// along z, then back along x, of the layer weights `weights`, as one model of one white material.
fn weighted(weights: Option<[Vec4; 4]>) -> Arc<Model> {
    let mut primitive = tomori_assets::Primitive::new(
        vec![Vec3::ZERO, Vec3::X, Vec3::new(1.0, 0.0, 1.0), Vec3::Z],
        vec![Vec3::Y; 4],
        vec![0, 2, 1, 0, 3, 2, 0, 1, 2, 0, 2, 3],
    )
    .with_material(0);
    if let Some(weights) = weights {
        primitive = primitive.with_layer_weights(vec![weights.to_vec()]);
    }
    Arc::new(
        Model::built(
            vec![tomori_assets::Node::new("square", Transform::IDENTITY).with_mesh(0)],
            vec![0],
            vec![tomori_assets::Mesh::new("square", vec![primitive])],
            vec![tomori_assets::Material::new("plain", Vec4::ONE)],
            &tomori_assets::Limits::default(),
        )
        .unwrap(),
    )
}

/// A layer of base colour `color`, a constant, or a texture `digest` of mean `mean` laid top-down a metre a tile.
fn layer(color: Vec4, texture: Option<(Digest, Vec4)>) -> MaterialLayer {
    MaterialLayer::DEFAULT.with_base_color(match texture {
        Some((digest, mean)) => Input::texture(
            TextureReference::new(digest, mean),
            Coordinates::TopDown,
            1.0,
            color,
        ),
        None => Input::Constant(color),
    })
}

/// A stylised material of `layers`, weighted by the mesh's weights, meeting as `transition` says.
fn layered(layers: Vec<MaterialLayer>, transition: Transition) -> Material {
    Material::new(tomori_world::Shading::Stylised).with_surface(Surface::Layered {
        layers,
        weights: WeightSource::Vertex,
        transition,
    })
}

/// What `model`'s first material, drawn as `material` in `tier`, looks like from above, with `textures` expected, of
/// `library`, and arrived if `arrived`; and its variant.
fn drawn(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    textures: (&Library, &[AssetRef]),
    model: &Arc<Model>,
    material: &Material,
    tier: Tier,
    arrived: bool,
) -> (Vec<u8>, Shader) {
    let mut renderer = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8Unorm, 1);
    renderer.set_lighting(queue, &even());
    renderer.expect_textures(textures.1.iter().map(|asset| (Map::Color, asset.clone())));
    if arrived {
        settle(&mut renderer, device, queue, textures.0);
    }
    let mut gpu = renderer.upload(device, queue, model);
    let mut batch = renderer.batch(device);
    renderer.place(
        device,
        queue,
        &gpu,
        &mut batch,
        &[Instance::new(model.clone())],
    );
    renderer.set_material(device, queue, &mut gpu, 0, material, tier);
    let shader = gpu.shaders().next().unwrap();
    let middle = Vec3::new(0.5, 0.0, 0.5);
    (
        seen(device, queue, &renderer, (&gpu, &batch), middle, Vec3::Y).0,
        shader,
    )
}

/// The pixel `x` across and `y` down.
fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 3] {
    let at = ((y * SIZE + x) * 4) as usize;
    [pixels[at], pixels[at + 1], pixels[at + 2]]
}

const RED: Vec4 = Vec4::new(1.0, 0.0, 0.0, 1.0);
const BLUE: Vec4 = Vec4::new(0.0, 0.0, 1.0, 1.0);
const GREEN: Vec4 = Vec4::new(0.0, 1.0, 0.0, 1.0);

#[test]
fn low_blends_each_layer_s_mean_by_the_weights_at_each_vertex_and_one_layer_s_exactly() {
    test_gpu::with(|test_gpu::Gpu { device, queue, .. }| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let (library, assets) = library(&[]);
        let textures = (&library, assets.as_slice());
        // Red along its first edge, blue along its last.
        let model = weighted(Some([Vec4::X, Vec4::Y, Vec4::Y, Vec4::X]));
        let ground = layered(
            vec![layer(RED, None), layer(BLUE, None)],
            Transition::Height { depth: 0.2 },
        );
        let (low, shader) = drawn(&device, &queue, textures, &model, &ground, Tier::Low, true);
        assert_eq!((shader.layers, shader.sampled), (2, 0));
        // Red to blue across it, evenly, the same down it.
        let middle = SIZE / 2;
        let [left, centre, right] = [4, middle, SIZE - 5].map(|x| pixel(&low, x, middle));
        assert!(left[0] > 240 && left[2] < 15, "{left:?}");
        assert!(right[2] > 240 && right[0] < 15, "{right:?}");
        assert!((i32::from(centre[0]) - 128).abs() <= 3 && (i32::from(centre[2]) - 128).abs() <= 3);
        assert_eq!(pixel(&low, middle, 4), centre);
        // Every vertex all one layer's: exactly that layer alone, as a material of one layer draws it, whatever the
        // layers after it, a textured one drawn by its factor times its mean.
        let digest = Digest::of(b"grey");
        let textured = layer(
            Vec4::splat(2.0),
            Some((digest, Vec4::new(0.25, 0.5, 0.125, 0.4))),
        );
        let one = weighted(Some([Vec4::X; 4]));
        let (alone, _) = drawn(
            &device,
            &queue,
            textures,
            &one,
            &material(textured.base_color, Input::Constant(1.0)),
            Tier::Low,
            true,
        );
        let (first, _) = drawn(
            &device,
            &queue,
            textures,
            &one,
            &layered(vec![textured, layer(BLUE, None)], Transition::Blend),
            Tier::Low,
            true,
        );
        assert!(alone == first);
        let [red, green, blue] = pixel(&alone, middle, middle);
        assert!(red.abs_diff(128) <= 1 && green == 255 && blue.abs_diff(64) <= 1);
        assert!(pollster::block_on(scope.pop()).is_none());
    });
}

#[test]
fn above_low_each_pixel_samples_its_strongest_layers_meeting_by_their_heights() {
    test_gpu::with(|test_gpu::Gpu { device, queue, .. }| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        // White standing high on its first half across and low on its second; and white at half height.
        let stepped = ktx2(16, 16, false, |x, _| {
            [255, 255, 255, if x < 8 { 255 } else { 0 }]
        });
        let even_height = ktx2(16, 16, false, |_, _| [255, 255, 255, 128]);
        let (library, assets) = library(&[&stepped, &even_height]);
        let textures = (&library, assets.as_slice());
        let mean = Vec4::new(1.0, 1.0, 1.0, 0.5);
        let red = layer(RED, Some((Digest::of(&stepped), mean)));
        let blue = layer(BLUE, Some((Digest::of(&even_height), mean)));
        let halves = weighted(Some([Vec4::new(0.5, 0.5, 0.0, 0.0); 4]));
        let ground = layered(vec![red, blue], Transition::Height { depth: 0.1 });
        let (high, shader) = drawn(
            &device,
            &queue,
            textures,
            &halves,
            &ground,
            Tier::High,
            true,
        );
        assert_eq!(
            (shader.layers, shader.sampled, shader.heights),
            (2, 2, true)
        );
        // Where the red stands higher than the blue, red; where lower, blue: no cross-fade between them.
        let middle = SIZE / 2;
        let (west, east) = (
            pixel(&high, SIZE / 4, middle),
            pixel(&high, SIZE * 3 / 4, middle),
        );
        assert!(west[0] > 240 && west[2] < 15, "{west:?}");
        assert!(east[2] > 240 && east[0] < 15, "{east:?}");
        // Cross-faded, they are purple everywhere.
        let faded = layered(
            vec![
                layer(RED, Some((Digest::of(&stepped), mean))),
                layer(BLUE, Some((Digest::of(&even_height), mean))),
            ],
            Transition::Blend,
        );
        let (blend, shader) = drawn(&device, &queue, textures, &halves, &faded, Tier::High, true);
        assert!(!shader.heights);
        for x in [SIZE / 4, SIZE * 3 / 4] {
            let purple = pixel(&blend, x, middle);
            assert!(
                (i32::from(purple[0]) - 128).abs() <= 3 && (i32::from(purple[2]) - 128).abs() <= 3,
                "{purple:?}"
            );
        }
        // Before their textures arrive, every tier draws as Low does.
        let (waiting, shader) = drawn(
            &device,
            &queue,
            textures,
            &halves,
            &ground,
            Tier::High,
            false,
        );
        assert_eq!((shader.layers, shader.sampled), (2, 0));
        let (low, _) = drawn(&device, &queue, textures, &halves, &ground, Tier::Low, true);
        assert!(waiting == low);
        // Of three, High samples the strongest two, Ultra all three.
        let three = weighted(Some([Vec4::new(0.45, 0.35, 0.2, 0.0); 4]));
        let green = layer(GREEN, Some((Digest::of(&even_height), mean)));
        let mixed = layered(
            vec![
                layer(RED, Some((Digest::of(&even_height), mean))),
                layer(BLUE, Some((Digest::of(&even_height), mean))),
                green,
            ],
            Transition::Blend,
        );
        let (high, shader) = drawn(&device, &queue, textures, &three, &mixed, Tier::High, true);
        assert_eq!((shader.layers, shader.sampled), (3, 2));
        let seen = pixel(&high, middle, middle);
        assert!(seen[1] < 3 && seen[0] > seen[2], "{seen:?}");
        let (ultra, shader) = drawn(&device, &queue, textures, &three, &mixed, Tier::Ultra, true);
        assert_eq!((shader.layers, shader.sampled), (3, 3));
        let seen = pixel(&ultra, middle, middle);
        assert!(
            (i32::from(seen[1]) - 51).abs() <= 3 && seen[0] > seen[2],
            "{seen:?}"
        );
        assert!(pollster::block_on(scope.pop()).is_none());
    });
}

#[test]
fn each_layer_s_normal_map_bends_the_light_where_it_is_sampled() {
    test_gpu::with(|test_gpu::Gpu { device, queue, .. }| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        // White, and normals leaning east, 45°, along a top-down `u`.
        let white = ktx2(1, 1, true, |_, _| [255, 255, 255, 255]);
        let leaning = ktx2(1, 1, false, |_, _| [218, 128, 218, 255]);
        let (library, assets) = library(&[&white, &leaning]);
        let (white, leaning) = (
            Digest::of(&white),
            TextureReference::new(Digest::of(&leaning), Vec4::ONE),
        );
        // The first layer leans, the second is level; the ground is all the first's.
        let bent = layer(Vec4::ONE, Some((white, Vec4::ONE))).with_normal(Input::texture(
            leaning,
            Coordinates::TopDown,
            1.0,
            1.0,
        ));
        let level = layer(Vec4::ONE, Some((white, Vec4::ONE)));
        let model = weighted(Some([Vec4::X; 4]));
        let mut renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 1);
        // The moon low in the east, along the ground, with no other light: level ground is unlit by it.
        renderer.set_lighting(
            &queue,
            &Lighting::new(Vec3::X, Vec3::ONE, Vec3::ZERO, Vec3::ZERO),
        );
        renderer.expect_textures([
            (Map::Color, assets[0].clone()),
            (Map::Normal, assets[1].clone()),
        ]);
        settle(&mut renderer, &device, &queue, &library);
        let mut gpu = renderer.upload(&device, &queue, &model);
        let mut batch = renderer.batch(&device);
        renderer.place(
            &device,
            &queue,
            &gpu,
            &mut batch,
            &[Instance::new(model.clone())],
        );
        let middle = Vec3::new(0.5, 0.0, 0.5);
        for (layers, lit) in [(vec![bent, level], 0.707), (vec![level, bent], 0.0)] {
            let ground = layered(layers, Transition::Blend);
            renderer.set_material(&device, &queue, &mut gpu, 0, &ground, Tier::High);
            let (pixels, _) = seen(&device, &queue, &renderer, (&gpu, &batch), middle, Vec3::Y);
            let seen = pixel(&pixels, SIZE / 2, SIZE / 2);
            assert!(
                (f32::from(seen[0]) - 255.0 * lit).abs() < 6.0,
                "{seen:?}, {lit}"
            );
        }
        assert!(pollster::block_on(scope.pop()).is_none());
    });
}

#[test]
fn a_mesh_without_weights_draws_a_layered_surface_s_first_layer() {
    test_gpu::with(|test_gpu::Gpu { device, queue, .. }| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let (library, assets) = library(&[]);
        let ground = layered(vec![layer(RED, None), layer(BLUE, None)], Transition::Blend);
        for tier in Tier::ALL {
            let (pixels, _) = drawn(
                &device,
                &queue,
                (&library, &assets),
                &weighted(None),
                &ground,
                tier,
                true,
            );
            assert_eq!(pixel(&pixels, SIZE / 2, SIZE / 2), [255, 0, 0], "{tier}");
        }
        // Its variant so: of one layer, by its mean, without the weights' stream.
        let shader = Shader {
            layers: 2,
            sampled: 2,
            heights: true,
            layer_sets: true,
            ..Shader::default()
        };
        assert_eq!(
            shader.for_weights(false),
            Shader {
                layers: 1,
                ..Shader::default()
            }
        );
        assert_eq!(shader.for_weights(true), shader);
        assert!(shader.reads_weights() && shader.reads_sets());
        assert!(!shader.for_weights(false).reads_weights());
        // A layer read by a set a mesh lacks is read by each face's plane.
        assert!(!shader.for_sets(0b100, [0; 2]).layer_sets);
        assert!(shader.for_sets(0b10, [0; 2]).layer_sets);
        assert!(pollster::block_on(scope.pop()).is_none());
    });
}

#[test]
fn no_tier_keeps_more_layers_than_the_pipeline_blends() {
    for tier in Tier::ALL {
        assert!(tier.budget().layers <= LAYERS, "{tier}");
    }
    // The shader's limit is the same.
    assert!(include_str!("../../model.wgsl").contains(&format!("const LAYERS: u32 = {LAYERS}u;")));
}
