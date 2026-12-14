// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The material pipeline's materials, drawn on the shared test device: each coordinates mode lays a texture where its
//! points say, a normal map bends a face's normal along its tangent frame from derivatives, each tier samples what it
//! affords and draws its textures' means otherwise, as before they arrive, every variant is compiled as an environment
//! loads, textures are loaded into the environment's arrays as they arrive, and pieces vary what is laid on them.
use std::sync::Mutex;

use tomori_assets::Source;
use tomori_world::material::{
    Layer as MaterialLayer, Surface, TextureReference, TextureTransform, Variation,
};

use super::*;

/// A KTX2 texture of one level of RGBA, `width` by `height`, linear or, `srgb`, in sRGB, each texel `texel(x, y)`.
pub(super) fn ktx2(
    width: u32,
    height: u32,
    srgb: bool,
    texel: impl Fn(u32, u32) -> [u8; 4],
) -> Vec<u8> {
    let level: Vec<u8> = (0..width * height)
        .flat_map(|index| texel(index % width, index / width))
        .collect();
    // VK_FORMAT_R8G8B8A8_SRGB or _UNORM.
    container(if srgb { 43 } else { 37 }, width, height, &[level])
}

/// A KTX2 texture of the Vulkan format `vk_format`, `width` by `height`, of `levels`, the largest first: one 2D image,
/// one byte a texel's channel or block's byte, nothing more, its levels in order after its index of them.
fn container(vk_format: u32, width: u32, height: u32, levels: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = vec![
        0xAB, b'K', b'T', b'X', b' ', b'2', b'0', 0xBB, b'\r', b'\n', 0x1A, b'\n',
    ];
    for word in [
        vk_format,
        1,
        width,
        height,
        0,
        0,
        1,
        levels.len() as u32,
        0,
        0,
        0,
        0,
        0,
    ] {
        bytes.extend(u32::to_le_bytes(word));
    }
    bytes.extend([0; 16]);
    let mut offset = 80 + 24 * levels.len() as u64;
    for level in levels {
        for word in [offset, level.len() as u64, level.len() as u64] {
            bytes.extend(word.to_le_bytes());
        }
        offset += level.len() as u64;
    }
    for level in levels {
        bytes.extend(level);
    }
    bytes
}

/// A block of BC7's mode 6, every texel of it `color`, each channel's top seven bits, its lowest bit set.
fn bc7(color: [u8; 4]) -> [u8; 16] {
    // Mode 6 by its seventh bit, then each channel's two endpoints, alike, of seven bits each, then each endpoint's
    // lowest bit; the texels' indices, all 0, choose the first.
    let mut bits = 1u128 << 6;
    for (index, value) in color.iter().flat_map(|value| [value, value]).enumerate() {
        bits |= u128::from(value >> 1) << (7 + 7 * index);
    }
    bits |= 0b11 << 63;
    bits.to_le_bytes()
}

/// A source holding textures as they arrive, each found by its digest.
#[derive(Default)]
struct Arriving(Mutex<Vec<Vec<u8>>>);

impl Source for Arriving {
    fn read(&self, asset: &AssetRef, limit: usize) -> Option<Vec<u8>> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .find(|bytes| asset.matches(bytes))
            .map(|bytes| bytes[..bytes.len().min(limit)].to_vec())
    }
}

/// A library holding `textures`, and each one's asset.
pub(super) fn library(textures: &[&[u8]]) -> (Library, Vec<AssetRef>) {
    let arriving = Arc::new(Arriving::default());
    arriving
        .0
        .lock()
        .unwrap()
        .extend(textures.iter().map(|bytes| bytes.to_vec()));
    let library = Library::default();
    library.add(arriving);
    let assets = textures
        .iter()
        .enumerate()
        .map(|(index, bytes)| {
            AssetRef::new(
                "garden",
                1,
                format!("texture-{index}.ktx2"),
                Digest::of(bytes),
            )
        })
        .collect();
    (library, assets)
}

/// Poll `renderer`'s textures until each has arrived or been refused.
pub(super) fn settle(
    renderer: &mut Renderer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    library: &Library,
) {
    for _ in 0..16 {
        renderer.poll_textures(device, queue, library);
    }
    assert!(renderer.textures_settled());
}

/// A square a metre across, from `corner` along `across` and `down`, facing `normal`, drawn on both sides, its first
/// texture coordinate set its place across and down it, in metres, as one model of one white material.
fn square(corner: Vec3, across: Vec3, down: Vec3, normal: Vec3) -> Arc<Model> {
    let primitive = tomori_assets::Primitive::new(
        vec![
            corner,
            corner + across,
            corner + across + down,
            corner + down,
        ],
        vec![normal; 4],
        // Its face towards `normal` first, which is drawn where both lie at one depth.
        if across.cross(down).dot(normal) > 0.0 {
            vec![0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2]
        } else {
            vec![0, 2, 1, 0, 3, 2, 0, 1, 2, 0, 2, 3]
        },
    )
    .with_texture_coordinates(0, vec![Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y])
    .with_material(0);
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

/// A box, closed, and a card beside it, open, of one white material, and a triangle of none.
fn boxed() -> Arc<Model> {
    let cube =
        tomori_assets::testing::cuboid(Vec3::splat(-0.5), Vec3::splat(0.5), true).with_material(0);
    let card = tomori_assets::Primitive::new(
        vec![
            Vec3::new(0.7, -0.4, 0.0),
            Vec3::new(1.3, -0.4, 0.0),
            Vec3::new(1.3, 0.4, 0.0),
        ],
        Vec::new(),
        vec![0, 1, 2],
    );
    Arc::new(
        Model::built(
            vec![tomori_assets::Node::new("box", Transform::IDENTITY).with_mesh(0)],
            vec![0],
            vec![tomori_assets::Mesh::new(
                "box",
                vec![cube, card.clone().with_material(0), card],
            )],
            vec![tomori_assets::Material::new("plain", Vec4::ONE)],
            &tomori_assets::Limits::default(),
        )
        .unwrap(),
    )
}

/// A stylised material of one layer, its base colour `color` and its normal `normal`.
pub(super) fn material(color: Input<Vec4>, normal: Input<f32>) -> Material {
    Material::new(tomori_world::Shading::Stylised).with_surface(Surface::single(
        MaterialLayer::DEFAULT
            .with_base_color(color)
            .with_normal(normal),
    ))
}

/// What `renderer` draws of `gpu`'s `batch` through an orthographic eye a metre across, 2 m from `middle` along
/// `normal`, upright unless it looks nearly straight down or up.
pub(super) fn seen(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &Renderer,
    (gpu, batch): (&GpuModel, &Batch),
    middle: Vec3,
    normal: Vec3,
) -> (Vec<u8>, Mat4) {
    let view_projection =
        glam::camera::rh::proj::directx::orthographic(-0.5, 0.5, -0.5, 0.5, 0.1, 10.0)
            * glam::camera::rh::view::look_at_mat4(
                middle + normal * 2.0,
                middle,
                if normal.y.abs() > 0.9 {
                    -Vec3::Z
                } else {
                    Vec3::Y
                },
            );
    renderer.prepare(queue, 0, view_projection, middle + normal * 2.0);
    let pixels = render(device, queue, 1, |pass| renderer.draw(pass, 0, gpu, batch));
    (pixels, view_projection)
}

/// Where each pixel's middle lies in the scene, on a plane through the view's middle facing the eye.
fn under(view_projection: Mat4, index: usize) -> Vec3 {
    let (x, y) = (index as u32 % SIZE, index as u32 / SIZE);
    view_projection.inverse().project_point3(Vec3::new(
        (x as f32 + 0.5) / SIZE as f32 * 2.0 - 1.0,
        1.0 - (y as f32 + 0.5) / SIZE as f32 * 2.0,
        0.5,
    ))
}

/// The ramp: each texel's red and green its place across and down a tile of 16 texels, linear.
fn ramp() -> Vec<u8> {
    ktx2(16, 16, false, |x, y| {
        [(x * 16 + 8) as u8, (y * 16 + 8) as u8, 0, 255]
    })
}

#[test]
fn each_coordinates_mode_lays_a_texture_where_its_points_say() {
    test_gpu::with(|test_gpu::Gpu { device, queue, .. }| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let ramp = ramp();
        let (library, assets) = library(&[&ramp]);
        let mut renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 1);
        renderer.set_back_faces_culled(false);
        renderer.set_lighting(&queue, &even());
        renderer.expect_textures([(Map::Color, assets[0].clone())]);
        settle(&mut renderer, &device, &queue, &library);
        let reference = TextureReference::new(Digest::of(&ramp), Vec4::splat(0.5));
        let laid = |coordinates| {
            material(
                Input::texture(reference, coordinates, 2.0, Vec4::ONE),
                Input::Constant(1.0),
            )
        };
        let transform = |rotation, scale, offset| Coordinates::Set {
            set: 0,
            transform: TextureTransform {
                offset,
                rotation,
                scale,
            },
        };
        type Sampled = fn(Vec3, Vec2) -> Vec2;
        // Each square, how its texture is laid, and where a point of it, in the scene and along the square, samples it.
        let (sine, cosine) = 10f32.to_radians().sin_cos();
        let (steep_sine, steep_cosine) = 20f32.to_radians().sin_cos();
        let cases: [(Vec3, Vec3, Vec3, Coordinates, Sampled); 12] = [
            (Vec3::X, Vec3::Z, Vec3::Y, Coordinates::TopDown, |at, _| {
                Vec2::new(at.x, at.z) / 2.0
            }),
            (
                Vec3::X,
                Vec3::Z,
                Vec3::Y,
                Coordinates::FacePlane,
                |at, _| Vec2::new(at.x, at.z) / 2.0,
            ),
            // Upright on a wall, across it level and down it.
            (
                Vec3::X,
                Vec3::Y,
                Vec3::Z,
                Coordinates::FacePlane,
                |at, _| Vec2::new(at.x, -at.y) / 2.0,
            ),
            (
                Vec3::Z,
                Vec3::Y,
                Vec3::X,
                Coordinates::FacePlane,
                |at, _| Vec2::new(-at.z, -at.y) / 2.0,
            ),
            // Down a slope.
            (
                Vec3::Z,
                Vec3::new(1.0, -1.0, 0.0).normalize(),
                Vec3::new(1.0, 1.0, 0.0).normalize(),
                Coordinates::FacePlane,
                |at, _| Vec2::new(-at.z, (at.x - at.y) * std::f32::consts::FRAC_1_SQRT_2) / 2.0,
            ),
            // Facing down, as a ceiling or an overhang's underside: along x, and against z, so that it is not mirrored
            // seen from below.
            (
                Vec3::X,
                Vec3::Z,
                -Vec3::Y,
                Coordinates::FacePlane,
                |at, _| Vec2::new(at.x, -at.z) / 2.0,
            ),
            // An overhang leaning out 30° from upright, facing south and down: level across it and down it.
            (
                Vec3::X,
                Vec3::new(0.0, -0.75f32.sqrt(), -0.5),
                Vec3::new(0.0, -0.5, 0.75f32.sqrt()),
                Coordinates::FacePlane,
                |at, _| Vec2::new(at.x, -0.75f32.sqrt() * at.y - 0.5 * at.z) / 2.0,
            ),
            // Ground tilted 10° towards the east, nearly level: along x as it runs in the face, and z, as top-down.
            (
                Vec3::new(cosine, -sine, 0.0),
                Vec3::Z,
                Vec3::new(sine, cosine, 0.0),
                Coordinates::FacePlane,
                |at, _| {
                    let (sine, cosine) = 10f32.to_radians().sin_cos();
                    Vec2::new(cosine * at.x - sine * at.y, at.z) / 2.0
                },
            ),
            // Tilted 20°, steep enough to stand upright on: level across it, northwards, and down its slope, east.
            (
                Vec3::Z,
                Vec3::new(steep_cosine, -steep_sine, 0.0),
                Vec3::new(steep_sine, steep_cosine, 0.0),
                Coordinates::FacePlane,
                |at, _| {
                    let (sine, cosine) = 20f32.to_radians().sin_cos();
                    Vec2::new(-at.z, cosine * at.x - sine * at.y) / 2.0
                },
            ),
            // Top-down on a slope of 20°, by its x and z alone.
            (
                Vec3::Z,
                Vec3::new(steep_cosine, -steep_sine, 0.0),
                Vec3::new(steep_sine, steep_cosine, 0.0),
                Coordinates::TopDown,
                |at, _| Vec2::new(at.x, at.z) / 2.0,
            ),
            // By the mesh's own set, scaled and offset, or turned a quarter.
            (
                Vec3::X,
                Vec3::Z,
                Vec3::Y,
                transform(0.0, Vec2::new(0.5, 0.25), Vec2::new(0.1, 0.2)),
                |_, along| Vec2::new(0.5 * along.x + 0.1, 0.25 * along.y + 0.2),
            ),
            (
                Vec3::X,
                Vec3::Z,
                Vec3::Y,
                transform(std::f32::consts::FRAC_PI_2, Vec2::splat(0.5), Vec2::ZERO),
                |_, along| Vec2::new(-along.y, along.x) * 0.5,
            ),
        ];
        for (across, down, normal, coordinates, sampled) in cases {
            let corner = Vec3::ZERO;
            let model = square(corner, across, down, normal);
            let mut gpu = renderer.upload(&device, &queue, &model);
            let mut batch = renderer.batch(&device);
            renderer.place(
                &device,
                &queue,
                &gpu,
                &mut batch,
                &[Instance::new(model.clone())],
            );
            assert!(renderer.set_material(
                &device,
                &queue,
                &mut gpu,
                0,
                &laid(coordinates),
                Tier::High
            ));
            let middle = corner + (across + down) * 0.5;
            let (pixels, view_projection) =
                seen(&device, &queue, &renderer, (&gpu, &batch), middle, normal);
            let mut checked = 0;
            for (index, pixel) in pixels.chunks(4).enumerate() {
                // On the square's plane, which the eye looks straight at.
                let at = under(view_projection, index);
                let at = at - normal * (at - corner).dot(normal);
                let along = Vec2::new((at - corner).dot(across), (at - corner).dot(down));
                let uv = sampled(at, along);
                let uv = Vec2::new(uv.x.rem_euclid(1.0), uv.y.rem_euclid(1.0));
                // On the square, away from the tile's edge, where the texels wrap.
                if !(0.02..0.98).contains(&along.x)
                    || !(0.02..0.98).contains(&along.y)
                    || !(0.04..0.96).contains(&uv.x)
                    || !(0.04..0.96).contains(&uv.y)
                {
                    continue;
                }
                let read = Vec2::new(f32::from(pixel[0]), f32::from(pixel[1])) / 256.0;
                assert!(
                    (read - uv).abs().max_element() < 0.015,
                    "{coordinates:?} facing {normal}: at {at}, {read} for {uv}"
                );
                checked += 1;
            }
            assert!(
                checked > (SIZE * SIZE / 4) as usize,
                "{coordinates:?}: {checked}"
            );
        }
        assert!(pollster::block_on(scope.pop()).is_none());
    });
}

#[test]
fn a_normal_map_bends_each_face_s_normal_along_its_tangent_frame_from_derivatives() {
    test_gpu::with(|test_gpu::Gpu { device, queue, .. }| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        // Normals leaning along the texture's `u`, 45°.
        let leaning = ktx2(1, 1, false, |_, _| [218, 128, 218, 255]);
        let (library, assets) = library(&[&leaning]);
        let mut renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 1);
        // The moon low in the east, along the ground, with no other light: the ground facing up, and a wall facing
        // south, are unlit by it.
        renderer.set_lighting(
            &queue,
            &Lighting::new(Vec3::X, Vec3::ONE, Vec3::ZERO, Vec3::ZERO),
        );
        renderer.expect_textures([(Map::Normal, assets[0].clone())]);
        settle(&mut renderer, &device, &queue, &library);
        let reference = TextureReference::new(Digest::of(&leaning), Vec4::ONE);
        let flipped = Coordinates::Set {
            set: 0,
            transform: TextureTransform {
                scale: Vec2::new(-1.0, 1.0),
                ..TextureTransform::default()
            },
        };
        // The ground and a wall facing south, each lit as its normal leans by each mode, `u` east or west, and as much
        // as each lean is scaled.
        let cases = [
            (Vec3::Z, Vec3::Y, Coordinates::TopDown, 1.0, 0.707),
            (Vec3::Z, Vec3::Y, Coordinates::FacePlane, 1.0, 0.707),
            (Vec3::Z, Vec3::Y, Coordinates::default(), 0.0, 0.0),
            (
                Vec3::Z,
                Vec3::Y,
                Coordinates::Set {
                    set: 0,
                    transform: TextureTransform::default(),
                },
                1.0,
                0.707,
            ),
            (Vec3::Z, Vec3::Y, flipped, 1.0, 0.0),
            (Vec3::Y, Vec3::Z, Coordinates::FacePlane, 1.0, 0.707),
        ];
        for (down, normal, coordinates, scale, lit) in cases {
            let model = square(Vec3::ZERO, Vec3::X, down, normal);
            let mut gpu = renderer.upload(&device, &queue, &model);
            let mut batch = renderer.batch(&device);
            renderer.place(
                &device,
                &queue,
                &gpu,
                &mut batch,
                &[Instance::new(model.clone())],
            );
            let laid = material(
                Input::Constant(Vec4::ONE),
                Input::texture(reference, coordinates, 1.0, scale),
            );
            renderer.set_material(&device, &queue, &mut gpu, 0, &laid, Tier::High);
            let middle = (Vec3::X + down) * 0.5;
            let (pixels, _) = seen(&device, &queue, &renderer, (&gpu, &batch), middle, normal);
            let mean = pixels
                .chunks(4)
                .map(|pixel| f32::from(pixel[0]))
                .sum::<f32>()
                / (SIZE * SIZE) as f32;
            assert!(
                (mean - 255.0 * lit).abs() < 6.0,
                "{coordinates:?} facing {normal}, scaled {scale}: {mean}"
            );
        }
        assert!(pollster::block_on(scope.pop()).is_none());
    });
}

#[test]
fn a_normal_map_s_green_leans_a_face_s_normal_down_its_texels_by_each_mode() {
    test_gpu::with(|test_gpu::Gpu { device, queue, .. }| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        // Normals leaning along the texture's `v`, down its texels, 45°, as `tomori-texture-generator` makes a slope
        // that rises up them.
        let leaning = ktx2(1, 1, false, |_, _| [128, 218, 218, 255]);
        let (library, assets) = library(&[&leaning]);
        let mut renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 1);
        renderer.expect_textures([(Map::Normal, assets[0].clone())]);
        settle(&mut renderer, &device, &queue, &library);
        let reference = TextureReference::new(Digest::of(&leaning), Vec4::ONE);
        let set = |scale| Coordinates::Set {
            set: 0,
            transform: TextureTransform {
                scale,
                ..TextureTransform::default()
            },
        };
        // Each square, along and down it as its set runs, facing its normal; how its normal map is laid; and the light,
        // from along where `v` grows, so that the face is lit only if its normal leans that way, and as much as it does.
        let cases = [
            // The ground: `v` grows south by world z, by its plane and by its set, and north by its set mirrored.
            (
                Vec3::X,
                Vec3::Z,
                Vec3::Y,
                Coordinates::TopDown,
                Vec3::Z,
                0.707,
            ),
            (
                Vec3::X,
                Vec3::Z,
                Vec3::Y,
                Coordinates::FacePlane,
                Vec3::Z,
                0.707,
            ),
            (Vec3::X, Vec3::Z, Vec3::Y, set(Vec2::ONE), Vec3::Z, 0.707),
            (
                Vec3::X,
                Vec3::Z,
                Vec3::Y,
                set(Vec2::new(1.0, -1.0)),
                Vec3::Z,
                0.0,
            ),
            // Its set laid the other way round, `u` south and `v` east.
            (Vec3::Z, Vec3::X, Vec3::Y, set(Vec2::ONE), Vec3::X, 0.707),
            // A wall facing south: `v` grows down it by its plane, and by its set.
            (
                Vec3::X,
                -Vec3::Y,
                Vec3::Z,
                Coordinates::FacePlane,
                -Vec3::Y,
                0.707,
            ),
            (Vec3::X, -Vec3::Y, Vec3::Z, set(Vec2::ONE), -Vec3::Y, 0.707),
            // A ceiling: `v` grows north by its plane, and south by its set.
            (
                Vec3::X,
                Vec3::Z,
                -Vec3::Y,
                Coordinates::FacePlane,
                -Vec3::Z,
                0.707,
            ),
            (Vec3::X, Vec3::Z, -Vec3::Y, set(Vec2::ONE), Vec3::Z, 0.707),
        ];
        for (across, down, normal, coordinates, light, lit) in cases {
            renderer.set_lighting(
                &queue,
                &Lighting::new(light, Vec3::ONE, Vec3::ZERO, Vec3::ZERO),
            );
            let model = square(Vec3::ZERO, across, down, normal);
            let mut gpu = renderer.upload(&device, &queue, &model);
            let mut batch = renderer.batch(&device);
            renderer.place(
                &device,
                &queue,
                &gpu,
                &mut batch,
                &[Instance::new(model.clone())],
            );
            let laid = material(
                Input::Constant(Vec4::ONE),
                Input::texture(reference, coordinates, 1.0, 1.0),
            );
            renderer.set_material(&device, &queue, &mut gpu, 0, &laid, Tier::High);
            let middle = (across + down) * 0.5;
            let (pixels, _) = seen(&device, &queue, &renderer, (&gpu, &batch), middle, normal);
            let mean = pixels
                .chunks(4)
                .map(|pixel| f32::from(pixel[0]))
                .sum::<f32>()
                / (SIZE * SIZE) as f32;
            assert!(
                (mean - 255.0 * lit).abs() < 6.0,
                "{coordinates:?} facing {normal}, lit from {light}: {mean}"
            );
        }
        assert!(pollster::block_on(scope.pop()).is_none());
    });
}

#[test]
fn each_tier_samples_what_it_affords_and_draws_its_textures_means_otherwise_as_before_they_arrive()
{
    test_gpu::with(|test_gpu::Gpu { device, queue, .. }| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        // A grey texture, its mean said to be a half, which its factor, 2, takes to white.
        let grey = ktx2(4, 4, false, |_, _| [64, 64, 64, 255]);
        let (library, assets) = library(&[&grey]);
        let model = square(Vec3::ZERO, Vec3::X, Vec3::Z, Vec3::Y);
        let reference = TextureReference::new(Digest::of(&grey), Vec4::splat(0.5));
        let textured = material(
            Input::texture(reference, Coordinates::TopDown, 1.0, Vec4::splat(2.0)),
            Input::Constant(1.0),
        );
        let plain = material(Input::Constant(Vec4::ONE), Input::Constant(1.0));
        let draw = |tier: Tier, material: &Material, arrived: bool| {
            let mut renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 1);
            renderer.set_lighting(&queue, &even());
            renderer.expect_textures([(Map::Color, assets[0].clone())]);
            if arrived {
                settle(&mut renderer, &device, &queue, &library);
            }
            let mut gpu = renderer.upload(&device, &queue, &model);
            let mut batch = renderer.batch(&device);
            renderer.place(
                &device,
                &queue,
                &gpu,
                &mut batch,
                &[Instance::new(model.clone())],
            );
            renderer.set_material(&device, &queue, &mut gpu, 0, material, tier);
            let shader = gpu.shaders().next().unwrap();
            let middle = Vec3::new(0.5, 0.0, 0.5);
            (
                seen(&device, &queue, &renderer, (&gpu, &batch), middle, Vec3::Y).0,
                shader,
            )
        };
        let (before, _) = draw(Tier::High, &plain, true);
        assert!(before.chunks(4).all(|pixel| pixel[..3] == [255; 3]));
        // Low draws its mean, times its factor, as a constant: exactly as before.
        let (low, shader) = draw(Tier::Low, &textured, true);
        assert_eq!(shader, Shader::default());
        assert!(low == before);
        // High and Ultra, before it arrives, the same; once it has, they sample it, alike.
        let (waiting, shader) = draw(Tier::High, &textured, false);
        assert_eq!(shader, Shader::default());
        assert!(waiting == before);
        let (high, shader) = draw(Tier::High, &textured, true);
        assert_eq!(shader.color, Some(Mode::TopDown));
        assert!(
            high.chunks(4)
                .all(|pixel| (pixel[0] as i32 - 128).abs() <= 2)
        );
        assert_eq!(draw(Tier::Ultra, &textured, true).0, high);
        // Coordinates no texture is read by yet, solid, draw its mean.
        let solid = material(
            Input::texture(reference, Coordinates::Solid, 1.0, Vec4::splat(2.0)),
            Input::Constant(1.0),
        );
        assert!(draw(Tier::High, &solid, true).0 == before);
        assert!(pollster::block_on(scope.pop()).is_none());
    });
}

#[test]
fn every_variant_is_compiled_as_its_environment_loads_and_kept_in_the_pipeline_cache() {
    test_gpu::with(
        |test_gpu::Gpu {
             device,
             queue,
             adapter,
         }| {
            let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let directory =
                std::env::temp_dir().join(format!("tomori-model-pipelines-{}", std::process::id()));
            let colour = ktx2(4, 4, true, |_, _| [200, 150, 100, 255]);
            let normal = ktx2(4, 4, false, |_, _| [128, 128, 255, 255]);
            let (library, assets) = library(&[&colour, &normal]);
            let mut renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 4);
            let cache = PipelineCache::open(&device, &adapter.get_info(), &directory).map(Arc::new);
            renderer.set_pipeline_cache(cache);
            renderer.expect_textures([
                (Map::Color, assets[0].clone()),
                (Map::Normal, assets[1].clone()),
            ]);
            // A box, closed, and a card, open, of one material, and a triangle of none.
            let model = boxed();
            let mut gpu = renderer.upload(&device, &queue, &model);
            let uploaded = renderer.compiled();
            assert!(uploaded > 0);
            let laid = material(
                Input::texture(
                    TextureReference::new(Digest::of(&colour), Vec4::splat(0.5)),
                    Coordinates::FacePlane,
                    1.5,
                    Vec4::splat(3.0),
                ),
                Input::texture(
                    TextureReference::new(Digest::of(&normal), Vec4::ONE),
                    Coordinates::FacePlane,
                    1.5,
                    1.0,
                ),
            );
            // As it loads in High, the variants its textures need, as the cached ones before them are already.
            assert!(renderer.compile(&device, &gpu, std::slice::from_ref(&laid), Tier::High) > 0);
            assert!(directory.read_dir().unwrap().next().is_some());
            let compiled = renderer.compiled();
            assert_eq!(
                renderer.compile(&device, &gpu, std::slice::from_ref(&laid), Tier::High),
                0
            );
            // Drawn before and after they arrive, nothing more is compiled.
            assert!(renderer.set_material(&device, &queue, &mut gpu, 0, &laid, Tier::High));
            settle(&mut renderer, &device, &queue, &library);
            assert!(renderer.set_material(&device, &queue, &mut gpu, 0, &laid, Tier::High));
            assert_eq!(
                gpu.shaders().next(),
                Some(Shader {
                    own: false,
                    color: Some(Mode::FacePlane),
                    normal: Some(Mode::FacePlane),
                    shared: true,
                    ..Shader::default()
                })
            );
            assert_eq!(renderer.compiled(), compiled);
            // A variant not compiled as it loaded, top-down, is compiled as it is first drawn, and the log says so.
            let other = material(
                Input::texture(
                    TextureReference::new(Digest::of(&colour), Vec4::splat(0.5)),
                    Coordinates::TopDown,
                    1.5,
                    Vec4::ONE,
                ),
                Input::Constant(1.0),
            );
            assert!(renderer.set_material(&device, &queue, &mut gpu, 0, &other, Tier::High));
            assert!(renderer.compiled() > compiled);
            // A material it does not describe, or does not draw, compiles nothing.
            assert_eq!(renderer.compile(&device, &gpu, &[], Tier::Low), 0);
            let unlit = Material::new(tomori_world::Shading::Unlit);
            assert_eq!(renderer.compile(&device, &gpu, &[unlit], Tier::Low), 0);
            let mut batch = renderer.batch(&device);
            renderer.place(&device, &queue, &gpu, &mut batch, &[Instance::new(model)]);
            renderer.prepare(&queue, 0, camera(), Vec3::Z * 5.0);
            render(&device, &queue, 4, |pass| {
                renderer.draw(pass, 0, &gpu, &batch)
            });
            std::fs::remove_dir_all(&directory).unwrap();
            assert!(pollster::block_on(scope.pop()).is_none());
        },
    );
}

#[test]
fn textures_are_loaded_into_their_map_s_array_as_they_arrive_one_a_frame() {
    log::set_max_level(log::LevelFilter::Trace);
    test_gpu::with(|test_gpu::Gpu { device, queue, .. }| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let red = ktx2(8, 8, true, |_, _| [255, 0, 0, 255]);
        let blue = ktx2(8, 8, true, |_, _| [0, 0, 255, 255]);
        let small = ktx2(4, 4, true, |_, _| [0, 255, 0, 255]);
        let flat = ktx2(8, 8, false, |_, _| [128, 128, 255, 255]);
        let (library, assets) = library(&[&red, &blue, &small, &flat]);
        let mut renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 1);
        renderer.set_lighting(&queue, &even());
        let missing = AssetRef::new("garden", 1, "missing.ktx2", Digest::of(b"not yet"));
        renderer.expect_textures([
            (Map::Color, assets[0].clone()),
            (Map::Color, assets[1].clone()),
            (Map::Color, assets[2].clone()),
            (Map::Normal, assets[3].clone()),
            (Map::Normal, missing),
        ]);
        // One a frame: the red, the blue, the small one refused, as it is not of the others' size, the flat normal, and
        // the missing one waited for.
        let loaded: Vec<bool> = (0..5)
            .map(|_| renderer.poll_textures(&device, &queue, &library))
            .collect();
        assert_eq!(loaded, [true, true, false, true, false]);
        assert!(!renderer.textures_settled());
        assert_eq!(renderer.resident(Digest::of(&blue), Map::Color), Some(1));
        assert_eq!(renderer.resident(Digest::of(&blue), Map::Normal), None);
        assert_eq!(renderer.resident(Digest::of(&small), Map::Color), None);
        assert_eq!(renderer.resident(Digest::of(&flat), Map::Normal), Some(0));
        // Each material drawn from its own layer.
        let model = square(Vec3::ZERO, Vec3::X, Vec3::Z, Vec3::Y);
        let mut gpu = renderer.upload(&device, &queue, &model);
        let mut batch = renderer.batch(&device);
        renderer.place(
            &device,
            &queue,
            &gpu,
            &mut batch,
            &[Instance::new(model.clone())],
        );
        for (texture, expected) in [(&red, [255, 0, 0]), (&blue, [0, 0, 255])] {
            let laid = material(
                Input::texture(
                    TextureReference::new(Digest::of(texture), Vec4::ONE),
                    Coordinates::TopDown,
                    1.0,
                    Vec4::ONE,
                ),
                Input::Constant(1.0),
            );
            renderer.set_material(&device, &queue, &mut gpu, 0, &laid, Tier::High);
            let (pixels, _) = seen(
                &device,
                &queue,
                &renderer,
                (&gpu, &batch),
                Vec3::new(0.5, 0.0, 0.5),
                Vec3::Y,
            );
            assert!(pixels.chunks(4).all(|pixel| pixel[..3] == expected));
        }
        assert!(pollster::block_on(scope.pop()).is_none());
    });
}

#[test]
fn an_environment_s_textures_fill_at_most_the_layers_its_device_s_arrays_hold() {
    test_gpu::with(|test_gpu::Gpu { device, queue, .. }| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let limit = device.limits().max_texture_array_layers;
        // One texture more than an array holds, each of its own texel.
        let textures: Vec<Vec<u8>> = (0..=limit)
            .map(|index| ktx2(1, 1, true, |_, _| [index as u8, (index >> 8) as u8, 0, 255]))
            .collect();
        let (library, assets) = library(&textures.iter().map(Vec::as_slice).collect::<Vec<_>>());
        let mut renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 1);
        renderer.expect_textures(assets.iter().map(|asset| (Map::Color, asset.clone())));
        // Each loaded, one a frame, until the array is full, and the last refused.
        let loaded = (0..=limit)
            .filter(|_| renderer.poll_textures(&device, &queue, &library))
            .count();
        assert_eq!(loaded, limit as usize);
        assert!(renderer.textures_settled());
        let last = limit as usize;
        assert_eq!(
            renderer.resident(Digest::of(&textures[last - 1]), Map::Color),
            Some(limit - 1)
        );
        assert_eq!(
            renderer.resident(Digest::of(&textures[last]), Map::Color),
            None
        );
        assert!(pollster::block_on(scope.pop()).is_none());
    });
}

#[test]
fn a_compressed_texture_is_loaded_into_its_array_with_each_of_its_levels_as_the_log_says() {
    test_gpu::with(|test_gpu::Gpu { device, queue, .. }| {
        assert!(
            device
                .features()
                .contains(wgpu::Features::TEXTURE_COMPRESSION_BC),
            "the test device samples BC7, as lavapipe and desktop GPUs do"
        );
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        // BC7 in sRGB, 8×8, red at each of its levels, the last two smaller than a block, each one block of 16 bytes.
        let block = bc7([255, 0, 0, 255]);
        let levels = [
            block.repeat(4),
            block.to_vec(),
            block.to_vec(),
            block.to_vec(),
        ];
        // VK_FORMAT_BC7_SRGB_BLOCK.
        let red = container(146, 8, 8, &levels);
        let (library, assets) = library(&[&red]);
        let decoded = textures::decode(&red, device.features()).unwrap();
        assert_eq!(
            loaded(
                &assets[0],
                &decoded,
                Layer {
                    map: Map::Color,
                    index: 0
                }
            ),
            format!(
                "Uploaded a texture of BC7 in sRGB, 8×8, 4 mip levels, 112 bytes, texture {} into layer 0 of the \
                 environment's colour textures",
                assets[0].path()
            )
        );
        let mut renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 1);
        renderer.set_lighting(&queue, &even());
        renderer.expect_textures([(Map::Color, assets[0].clone())]);
        settle(&mut renderer, &device, &queue, &library);
        let model = square(Vec3::ZERO, Vec3::X, Vec3::Z, Vec3::Y);
        let mut gpu = renderer.upload(&device, &queue, &model);
        let mut batch = renderer.batch(&device);
        renderer.place(
            &device,
            &queue,
            &gpu,
            &mut batch,
            &[Instance::new(model.clone())],
        );
        // Read from its largest level, a metre a tile, and from its smallest, a hundredth.
        for metres in [1.0, 0.01] {
            let laid = material(
                Input::texture(
                    TextureReference::new(Digest::of(&red), Vec4::ONE),
                    Coordinates::TopDown,
                    metres,
                    Vec4::ONE,
                ),
                Input::Constant(1.0),
            );
            renderer.set_material(&device, &queue, &mut gpu, 0, &laid, Tier::High);
            let (pixels, _) = seen(
                &device,
                &queue,
                &renderer,
                (&gpu, &batch),
                Vec3::new(0.5, 0.0, 0.5),
                Vec3::Y,
            );
            assert!(
                pixels.chunks(4).all(|pixel| pixel[..3] == [255, 0, 0]),
                "{metres} m a tile: {:?}",
                &pixels[..4]
            );
        }
        assert!(pollster::block_on(scope.pop()).is_none());
    });
}

#[test]
fn each_piece_turns_and_shifts_what_is_laid_on_it_where_its_material_varies_it() {
    test_gpu::with(|test_gpu::Gpu { device, queue, .. }| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let ramp = ramp();
        let (library, assets) = library(&[&ramp]);
        let mut renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 1);
        renderer.set_lighting(&queue, &even());
        renderer.expect_textures([(Map::Color, assets[0].clone())]);
        settle(&mut renderer, &device, &queue, &library);
        // Two squares, each half the view, read by their own set, so that unvaried they are drawn alike.
        let model = square(Vec3::ZERO, Vec3::X, Vec3::Z, Vec3::Y);
        let mut gpu = renderer.upload(&device, &queue, &model);
        let mut batch = renderer.batch(&device);
        let instances: Vec<Instance> = [Vec3::new(-0.25, 0.0, 0.0), Vec3::new(0.25, 0.0, 0.0)]
            .into_iter()
            .map(|at| {
                let mut instance = Instance::new(model.clone());
                instance.transform =
                    Mat4::from_translation(at) * Mat4::from_scale(Vec3::new(0.5, 1.0, 1.0));
                instance
            })
            .collect();
        renderer.place(&device, &queue, &gpu, &mut batch, &instances);
        let halves = |renderer: &Renderer, gpu: &GpuModel| {
            let (pixels, _) = seen(
                &device,
                &queue,
                renderer,
                (gpu, &batch),
                Vec3::new(0.25, 0.0, 0.5),
                Vec3::Y,
            );
            let half = |left: bool| -> Vec<u8> {
                pixels
                    .chunks(4 * SIZE as usize)
                    .flat_map(|row| {
                        let (a, b) = row.split_at(row.len() / 2);
                        if left { a } else { b }.to_vec()
                    })
                    .collect()
            };
            (half(true), half(false))
        };
        for (variation, alike) in [
            (Variation::default(), true),
            (
                Variation {
                    turn: true,
                    ..Variation::default()
                },
                false,
            ),
            (
                Variation {
                    shift: true,
                    ..Variation::default()
                },
                false,
            ),
        ] {
            let laid = material(
                Input::Texture(tomori_world::material::TextureInput {
                    texture: TextureReference::new(Digest::of(&ramp), Vec4::splat(0.5)),
                    coordinates: Coordinates::Set {
                        set: 0,
                        transform: TextureTransform::default(),
                    },
                    scale: 1.0,
                    variation,
                    factor: Vec4::ONE,
                }),
                Input::Constant(1.0),
            );
            renderer.set_material(&device, &queue, &mut gpu, 0, &laid, Tier::High);
            let (left, right) = halves(&renderer, &gpu);
            assert_eq!(left == right, alike, "{variation:?}");
        }
        assert!(pollster::block_on(scope.pop()).is_none());
    });
}

#[test]
fn a_set_a_primitive_lacks_is_laid_on_each_face_s_plane_and_each_mode_numbered_for_the_shader() {
    let by_set = Shader {
        own: true,
        color: Some(Mode::Set),
        normal: Some(Mode::Set),
        shared: false,
        ..Shader::default()
    };
    // Sets 0 and 2, the colour read by set 0 and the normal map by set 1.
    assert_eq!(
        by_set.for_sets(0b101, [0, 1]),
        Shader {
            normal: Some(Mode::FacePlane),
            ..by_set
        }
    );
    assert_eq!(by_set.for_sets(0b11, [0, 1]), by_set);
    assert!(by_set.reads_sets() && !Shader::default().reads_sets());
    assert_eq!(
        [
            Coordinates::Set {
                set: 2,
                transform: TextureTransform::default()
            },
            Coordinates::TopDown,
            Coordinates::FacePlane,
            Coordinates::Triplanar { sharpness: 4.0 },
            Coordinates::Solid,
        ]
        .map(Mode::of),
        [
            Some(Mode::Set),
            Some(Mode::TopDown),
            Some(Mode::FacePlane),
            Some(Mode::FacePlane),
            None
        ]
    );
    assert_eq!(
        [
            None,
            Some(Mode::Set),
            Some(Mode::TopDown),
            Some(Mode::FacePlane)
        ]
        .map(Mode::number),
        [0.0, 1.0, 2.0, 3.0]
    );
    assert_eq!(
        [Map::Color.name(), Map::Normal.name()],
        ["colour", "normal"]
    );
}

#[test]
fn the_environment_s_materials_grow_past_what_its_buffer_first_holds() {
    test_gpu::with(|test_gpu::Gpu { device, queue, .. }| {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let mut renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 1);
        renderer.set_lighting(&queue, &even());
        let model = square(Vec3::ZERO, Vec3::X, Vec3::Z, Vec3::Y);
        // Each upload adds the model's material and the plain white, past the buffer's first 64.
        let mut uploaded: Vec<GpuModel> = (0..40)
            .map(|_| renderer.upload(&device, &queue, &model))
            .collect();
        let gpu = uploaded.last_mut().unwrap();
        let red = material(
            Input::Constant(Vec4::new(1.0, 0.0, 0.0, 1.0)),
            Input::Constant(1.0),
        );
        renderer.set_material(&device, &queue, gpu, 0, &red, Tier::High);
        let mut batch = renderer.batch(&device);
        renderer.place(&device, &queue, gpu, &mut batch, &[Instance::new(model)]);
        let (pixels, _) = seen(
            &device,
            &queue,
            &renderer,
            (gpu, &batch),
            Vec3::new(0.5, 0.0, 0.5),
            Vec3::Y,
        );
        assert!(pixels.chunks(4).all(|pixel| pixel[..3] == [255, 0, 0]));
        assert!(pollster::block_on(scope.pop()).is_none());
    });
}
