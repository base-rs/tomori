// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! A frame of the material pipeline costs no allocation once its textures have arrived and its variants are compiled:
//! drawing each material as the world says it in its tier, one layer or several blended by their weights, looking for textures, lighting each piece and showing what
//! the eyes see allocate nothing on the frame's thread. Counted on the test's thread only, so that what wgpu and the test
//! harness allocate on their own threads meanwhile is not. See `design/rendering.md`.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::{Arc, Mutex};

use glam::{Vec3, Vec4};
use tomori_assets::{
    AssetRef, Digest, Instance, Library, Limits, Mesh, Model, Node, Primitive, Source, Transform,
};
use tomori_render::models::{Map, Renderer};
use tomori_render::test_gpu;
use tomori_render::world::material::{
    Coordinates, Input, Layer, Surface, TextureReference, Transition, WeightSource,
};
use tomori_render::world::{Material, Shading, Tier};

/// The system's allocator, counting what each thread allocates.
struct Counting;

thread_local! {
    static ALLOCATED: Cell<usize> = const { Cell::new(0) };
}

fn count() {
    // Without a thread's locals, as it ends, nothing is counted.
    let _ = ALLOCATED.try_with(|allocated| allocated.set(allocated.get() + 1));
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count();
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// A source of one texture, found by its digest.
struct Holding(Mutex<Vec<u8>>);

impl Source for Holding {
    fn read(&self, asset: &AssetRef, limit: usize) -> Option<Vec<u8>> {
        let bytes = self.0.lock().unwrap();
        asset
            .matches(&bytes)
            .then(|| bytes[..bytes.len().min(limit)].to_vec())
    }
}

/// A PNG of `size` square, mid-grey.
fn png(size: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    image::RgbaImage::from_pixel(size, size, image::Rgba([128, 128, 128, 255]))
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .unwrap();
    bytes
}

#[test]
fn a_frame_of_the_material_pipeline_allocates_nothing() {
    test_gpu::with(|test_gpu::Gpu { device, queue, .. }| {
        let texture = png(8);
        let library = Library::default();
        library.add(Arc::new(Holding(Mutex::new(texture.clone()))));
        let asset = AssetRef::new("garden", 1, "earth.png", Digest::of(&texture));
        let mut renderer = Renderer::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm, 1);
        renderer.expect_textures([(Map::Color, asset)]);
        let ground = Primitive::new(
            vec![Vec3::ZERO, Vec3::X, Vec3::new(1.0, 0.0, 1.0)],
            vec![Vec3::Y; 3],
            vec![0, 2, 1],
        )
        .with_material(0);
        let lawn = Primitive::new(
            vec![Vec3::ZERO, Vec3::X, Vec3::new(1.0, 0.0, -1.0)],
            vec![Vec3::Y; 3],
            vec![0, 1, 2],
        )
        .with_layer_weights(vec![vec![Vec4::X, Vec4::Y, Vec4::new(0.5, 0.5, 0.0, 0.0)]])
        .with_material(1);
        let model = Arc::new(
            Model::built(
                vec![Node::new("ground", Transform::IDENTITY).with_mesh(0)],
                vec![0],
                vec![Mesh::new("ground", vec![ground, lawn])],
                vec![
                    tomori_assets::Material::new("earth", Vec4::ONE),
                    tomori_assets::Material::new("lawn", Vec4::ONE),
                ],
                &Limits::default(),
            )
            .unwrap(),
        );
        let mut gpu = renderer.upload(&device, &queue, &model);
        let mut batch = renderer.batch(&device);
        renderer.place(&device, &queue, &gpu, &mut batch, &[Instance::new(model)]);
        let earth = Material::new(Shading::Stylised).with_surface(Surface::single(
            Layer::DEFAULT.with_base_color(Input::texture(
                TextureReference::new(Digest::of(&texture), Vec4::splat(0.2)),
                Coordinates::TopDown,
                2.0,
                Vec4::splat(5.0),
            )),
        ));
        let lawn = Material::new(Shading::Stylised).with_surface(Surface::Layered {
            layers: vec![earth.layer().to_owned(), Layer::DEFAULT],
            weights: WeightSource::Vertex,
            transition: Transition::Height { depth: 0.2 },
        });
        let materials = [earth.clone(), lawn.clone()];
        renderer.compile(&device, &gpu, &materials, Tier::High);
        let mut frame = |renderer: &mut Renderer| {
            renderer.poll_textures(&device, &queue, &library);
            renderer.set_material(&device, &queue, &mut gpu, 0, &earth, Tier::High);
            renderer.set_material(&device, &queue, &mut gpu, 1, &lawn, Tier::High);
            renderer.light(&mut batch, [[(0, 1.0)], [(0, 1.0)]]);
            renderer.show(&queue, &gpu, &mut batch, &[true, true]);
        };
        // Its texture arrives, and it is drawn with it.
        while !renderer.textures_settled() {
            frame(&mut renderer);
        }
        frame(&mut renderer);
        let before = ALLOCATED.with(Cell::get);
        for _ in 0..200 {
            frame(&mut renderer);
        }
        assert_eq!(ALLOCATED.with(Cell::get) - before, 0);
    });
}
