// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! A frame costs no allocation: once what is placed stops growing, giving the world its views, placing what moves and
//! painting its parts, changing a material and reducing it to what its tier samples, culling and lighting each instance
//! by its material allocate nothing, so that the indirection costs the headset's frame no time in
//! the allocator. Counted on the test's thread only, as the world uses no other, so that what the test harness
//! allocates on its own threads meanwhile is not, with an allocator of its own, in a binary of its own.
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

use glam::{Mat4, Quat, Vec3, Vec4};
use tomori_world::{
    Aabb, Coordinates, Digest, Input, Item, Layer, Light, Material, Mobility, Shading, Surface,
    TextureReference, UniqueTexture, World, material,
};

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

/// Both eyes at `middle`, turned `heading`.
fn eyes(middle: Vec3, heading: f32) -> [Mat4; 2] {
    let facing = Quat::from_rotation_y(heading);
    let projection = glam::camera::rh::proj::directx::perspective(
        std::f32::consts::FRAC_PI_2,
        1.0,
        0.05,
        2_000.0,
    );
    [-0.032, 0.032].map(|across| {
        projection
            * Mat4::from_rotation_translation(facing, middle + facing * Vec3::X * across).inverse()
    })
}

#[test]
fn a_frame_allocates_nothing_once_what_is_placed_stops_growing() {
    let mut world = World::new();
    let space = world.add_root();
    let scenery = world.add_root();
    // The scenery's static models, 600 instances, and its hens, which move.
    let static_item = world.add(Item::new(scenery, Layer::Opaque, Mobility::Static));
    world.place(
        static_item,
        (0..600).map(|index| {
            let at = Vec3::new(
                (index % 30) as f32 * 2.0 - 30.0,
                0.0,
                (index / 30) as f32 * 2.0 - 20.0,
            );
            Some(Aabb::new(at - 0.4, at + 0.4))
        }),
    );
    // The hens' feathers and comb, their parts painted each frame as they are placed, and Tomori's cubes, which are lit
    // by no lamp.
    let feathers = world.add_material(scenery, Material::new(Shading::Stylised));
    // The comb layered, of textures and a unique texture, so that reducing it to its features is counted too.
    let tiled = |name: &str| {
        material::Layer::DEFAULT.with_base_color(Input::texture(
            TextureReference::new(Digest::of(name.as_bytes()), Vec4::ONE),
            Coordinates::TopDown,
            0.1,
            Vec4::ONE,
        ))
    };
    let comb = world.add_material(
        scenery,
        Material::new(Shading::Stylised)
            .with_surface(Surface::Layered {
                layers: ["red", "pink", "dark", "pale", "spotted"]
                    .into_iter()
                    .map(tiled)
                    .collect(),
                weights: material::WeightSource::Product(vec![
                    material::WeightSource::Vertex,
                    material::WeightSource::Unique,
                ]),
                transition: material::Transition::Height { depth: 0.1 },
            })
            .with_unique(UniqueTexture {
                set: material::UniqueSet(0),
                textures: vec![[material::Channel::Occlusion; 4]],
            }),
    );
    let hens =
        world.add(Item::new(scenery, Layer::Opaque, Mobility::Dynamic).with_material(feathers));
    let own = world.add_material(space, Material::new(Shading::Own));
    let cubes = world.add(Item::new(space, Layer::Opaque, Mobility::Dynamic).with_material(own));
    let lamp = world.add_light(Light::new(
        scenery,
        Vec3::new(0.0, 2.0, -3.0),
        4.0,
        Vec3::ONE,
    ));
    // And a dozen lanterns about the hens, more than light any one of them.
    for index in 0..12 {
        world.add_light(Light::new(
            scenery,
            Vec3::new(index as f32 * 0.5 - 3.0, 1.0, -2.5),
            3.0,
            Vec3::splat(0.5),
        ));
    }
    let frame = |world: &mut World, step: usize| {
        let turned = step as f32 * 0.05;
        world.set_views(&eyes(Vec3::new(0.0, 1.6, 0.0), turned));
        world.set_transform(scenery, Mat4::from_translation(Vec3::new(0.0, 0.0, turned)));
        world.place(
            hens,
            (0..5).map(|hen| {
                let at = Vec3::new(hen as f32 + turned.sin(), 0.2, -2.0);
                Some(Aabb::new(at - 0.2, at + 0.2))
            }),
        );
        world.paint(hens, (0..5).map(|hen| (hen % 2 == 0).then_some(comb)));
        world.place(
            cubes,
            (0..200).map(|cube| {
                let at = Vec3::new((cube as f32 * 0.37 + turned).sin() * 2.0, 1.5, -1.0);
                Some(Aabb::new(at - 0.01, at + 0.01))
            }),
        );
        world.light_mut(lamp).unwrap().intensity = 1.0 + turned.sin() * 0.1;
        world
            .material_mut(comb)
            .unwrap()
            .layer_mut()
            .unwrap()
            .emissive
            .factor_mut()
            .x = turned.sin().abs();
        world.cull();
        // What the tier samples of a material, though a renderer reduces it when it changes rather than each frame.
        let features = world.material(comb).unwrap().features(world.tier());
        world.seen(static_item).iter().filter(|seen| **seen).count()
            + features.reads
            + world.lit(static_item).map(<[_]>::len).sum::<usize>()
            + usize::from(world.instance_material(hens, 2).is_some())
    };
    // The first frames grow what the world keeps, and build the hierarchy.
    for step in 0..3 {
        frame(&mut world, step);
    }
    // Facing them, the hens are lit by as many lanterns as light one.
    frame(&mut world, 0);
    assert_eq!(
        world.lit(hens).map(<[_]>::len).max(),
        Some(tomori_world::LIGHTS_PER_INSTANCE)
    );
    assert_eq!(world.lit(cubes).map(<[_]>::len).max(), Some(0));
    let before = ALLOCATED.with(Cell::get);
    let mut seen = 0;
    for step in 3..200 {
        seen += frame(&mut world, step);
    }
    assert_eq!(ALLOCATED.with(Cell::get) - before, 0);
    assert!(seen > 0);
}
