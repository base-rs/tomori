// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Materials described, from a model's and by hand, kept with their roots, painted on instances and lighting them.
use glam::{Mat4, Vec2, Vec3, Vec4};

use super::*;
use crate::material;
use crate::view::tests::both;
use crate::{Aabb, Item, Layer, Light, Mobility, World};

#[test]
fn a_material_is_one_white_rough_layer_opaque_and_hazed_until_said_otherwise() {
    let stylised = Material::new(Shading::Stylised);
    assert_eq!(stylised.surface, Surface::single(material::Layer::DEFAULT));
    assert_eq!(Surface::default(), stylised.surface);
    let layer = stylised.layer();
    assert_eq!(layer.base_color, Input::Constant(Vec4::ONE));
    assert_eq!(layer.normal, Input::Constant(1.0));
    assert_eq!(
        layer.occlusion_roughness_metalness,
        Input::Constant(Vec3::new(1.0, 1.0, 0.0))
    );
    assert_eq!(layer.emissive, Input::Constant(Vec3::ZERO));
    assert_eq!(layer.height, Input::Constant(0.5));
    assert_eq!(material::Layer::default(), material::Layer::DEFAULT);
    assert_eq!((stylised.unique.as_ref(), stylised.glow), (None, 0.0));
    assert_eq!(stylised.alpha, Alpha::Opaque);
    // Only what is lit by its environment is lit by its root's lights by default.
    assert!(stylised.hazed && stylised.lamps);
    for shading in [
        Shading::PhysicallyBased,
        Shading::Own,
        Shading::Unlit,
        Shading::Custom(3),
    ] {
        let material = Material::new(shading);
        assert!(material.hazed && !material.lamps, "{shading:?}");
    }
    assert_eq!(Shading::default(), Shading::Stylised);
    assert_eq!(Alpha::default(), Alpha::Opaque);
    // Every part can be said: its first layer's colour and light keep the textures they are read from.
    let grain = TextureReference::new(Digest::of(b"grain"), Vec4::new(0.4, 0.3, 0.2, 1.0));
    let bumps = TextureReference::new(Digest::of(b"bumps"), Vec4::new(0.5, 0.5, 1.0, 1.0));
    let textured = material::Layer::DEFAULT
        .with_base_color(Input::texture(grain, Coordinates::TopDown, 2.0, Vec4::ONE))
        .with_normal(Input::texture(bumps, Coordinates::default(), 2.0, 0.8))
        .with_occlusion_roughness_metalness(Input::Constant(Vec3::new(1.0, 0.4, 0.9)))
        .with_emissive(Input::Procedural {
            function: Function::Ripples,
            parameters: Vec4::ONE,
            factor: Vec3::ZERO,
        })
        .with_height(Input::texture(grain, Coordinates::TopDown, 2.0, 1.0));
    let unique = UniqueTexture {
        set: UniqueSet(2),
        textures: vec![[
            Channel::MacroRed,
            Channel::MacroGreen,
            Channel::MacroBlue,
            Channel::Occlusion,
        ]],
    };
    let painted = Material::new(Shading::Custom(1))
        .with_surface(Surface::single(textured))
        .with_base_color(Vec4::new(0.5, 0.25, 0.125, 0.75))
        .with_emissive(Vec3::new(1.0, 0.5, 0.0))
        .with_unique(unique.clone())
        .with_glow(0.3)
        .with_alpha(Alpha::Blend)
        .with_lamps(true)
        .with_haze(false);
    let mut expected = textured;
    expected.base_color = Input::Texture(TextureInput {
        texture: grain,
        coordinates: Coordinates::TopDown,
        scale: 2.0,
        variation: Variation::default(),
        factor: Vec4::new(0.5, 0.25, 0.125, 0.75),
    });
    *expected.emissive.factor_mut() = Vec3::new(1.0, 0.5, 0.0);
    assert_eq!(
        painted,
        Material {
            shading: Shading::Custom(1),
            surface: Surface::single(expected),
            unique: Some(unique),
            glow: 0.3,
            alpha: Alpha::Blend,
            hazed: false,
            lamps: true,
        }
    );
    assert_eq!(painted.layer().base_color.read().unwrap().texture, grain);
    assert_eq!(
        painted.layer().base_color.factor(),
        Vec4::new(0.5, 0.25, 0.125, 0.75)
    );
    assert_eq!(painted.layer().emissive.read(), None);
    assert_eq!(painted.layer().emissive.factor(), Vec3::new(1.0, 0.5, 0.0));
    // Whatever it is, an input's factor is read and changed alike.
    let reference = TextureReference::new(Digest::of(b"height"), Vec4::splat(0.5));
    for input in [
        Input::Constant(0.25f32),
        Input::texture(reference, Coordinates::FacePlane, 1.0, 0.25),
        Input::Procedural {
            function: Function::Ripples,
            parameters: Vec4::ONE,
            factor: 0.25,
        },
    ] {
        assert_eq!(input.factor(), 0.25);
        assert_eq!(input.with_factor(0.5).factor(), 0.5);
        assert_eq!(input.read().is_some(), matches!(input, Input::Texture(_)));
    }
}

#[test]
fn a_layered_material_keeps_its_layers_in_order_and_a_surface_of_none_draws_the_default() {
    let earth =
        material::Layer::DEFAULT.with_base_color(Input::Constant(Vec4::new(0.4, 0.3, 0.2, 1.0)));
    let grass =
        material::Layer::DEFAULT.with_base_color(Input::Constant(Vec4::new(0.2, 0.5, 0.1, 1.0)));
    let mut ground = Material::new(Shading::Stylised).with_surface(Surface::Layered {
        layers: vec![earth, grass],
        weights: WeightSource::Vertex,
        transition: Transition::default(),
    });
    assert_eq!(Transition::default(), Transition::Blend);
    assert_eq!(ground.surface.layers(), [earth, grass]);
    assert_eq!(ground.layer(), &earth);
    ground.surface.layers_mut()[1].height = Input::Constant(0.9);
    assert_eq!(ground.surface.layers()[1].height.factor(), 0.9);
    // Said of its first layer.
    let ground = ground.with_base_color(Vec4::ONE).with_emissive(Vec3::X);
    assert_eq!(ground.layer().base_color.factor(), Vec4::ONE);
    assert_eq!(ground.layer().emissive.factor(), Vec3::X);
    assert_eq!(ground.surface.layers()[1].base_color, grass.base_color);
    // Of none, it is drawn as the default layer, and nothing is said of a layer it does not have.
    let mut bare = Material::new(Shading::Stylised)
        .with_surface(Surface::Layered {
            layers: Vec::new(),
            weights: WeightSource::Vertex,
            transition: Transition::Blend,
        })
        .with_base_color(Vec4::ZERO)
        .with_emissive(Vec3::ONE);
    assert_eq!(bare.layer(), &material::Layer::DEFAULT);
    assert!(bare.layer_mut().is_none());
    // A transform is none until said, and each function is computed from its tier.
    assert_eq!(
        TextureTransform::default(),
        TextureTransform {
            offset: Vec2::ZERO,
            rotation: 0.0,
            scale: Vec2::ONE,
        }
    );
    assert_eq!(Coordinates::default(), Coordinates::FacePlane);
    assert_eq!(Channel::default(), Channel::Unused);
    assert_eq!(Function::Ripples.tier(), crate::Tier::High);
    assert_eq!(Function::Wetness.tier(), crate::Tier::High);
    assert_eq!(Function::Noise.tier(), crate::Tier::Ultra);
}

#[test]
fn a_model_s_material_is_stylised_of_its_colour_and_light_cut_out_if_masked() {
    let glass = tomori_assets::Material::new("glass", Vec4::new(0.9, 0.8, 0.4, 1.0))
        .with_emissive(Vec3::new(2.0, 1.5, 0.5));
    let material = Material::from(&glass);
    assert_eq!(
        material,
        Material::new(Shading::Stylised)
            .with_base_color(glass.base_color)
            .with_emissive(glass.emissive)
    );
    let mut leaf = tomori_assets::Material::new("leaf", Vec4::ONE);
    leaf.masked = true;
    assert_eq!(Material::from(&leaf).alpha, Alpha::Mask);
}

#[test]
fn materials_are_kept_with_their_roots_and_painted_on_instances() {
    let mut world = World::new();
    let scenery = world.add_root();
    let space = world.add_root();
    let stone = world.add_material(scenery, Material::new(Shading::Stylised));
    let moss = world.add_material(
        scenery,
        Material::new(Shading::Stylised).with_base_color(Vec4::new(0.2, 0.5, 0.1, 1.0)),
    );
    let card = world.add_material(space, Material::new(Shading::Unlit));
    assert_eq!(
        world.material(stone),
        Some(&Material::new(Shading::Stylised))
    );
    // Changed, it is drawn so.
    world
        .material_mut(stone)
        .unwrap()
        .layer_mut()
        .unwrap()
        .occlusion_roughness_metalness = Input::Constant(Vec3::new(1.0, 0.5, 0.0));
    assert_eq!(
        world
            .material(stone)
            .unwrap()
            .layer()
            .occlusion_roughness_metalness,
        Input::Constant(Vec3::new(1.0, 0.5, 0.0))
    );
    // Each root's are listed as its own.
    assert_eq!(world.materials(scenery).count(), 2);
    assert_eq!(
        world.materials(space).collect::<Vec<_>>(),
        [&Material::new(Shading::Unlit)]
    );
    // An item's instances are drawn with its material, but where they are painted with their own.
    let item = world.add(Item::new(scenery, Layer::Opaque, Mobility::Static).with_material(stone));
    let bare = world.add(Item::new(scenery, Layer::Opaque, Mobility::Static));
    world.place(item, [None, None, None]);
    assert_eq!(world.instance_material(item, 0), world.material(stone));
    world.paint(item, [None, Some(moss)]);
    assert_eq!(world.instance_material(item, 0), world.material(stone));
    assert_eq!(world.instance_material(item, 1), world.material(moss));
    assert_eq!(world.instance_material(item, 2), world.material(stone));
    // Placed again, it keeps its painting until it is painted again.
    world.place(item, [None, None]);
    assert_eq!(world.instance_material(item, 1), world.material(moss));
    world.paint(item, []);
    assert_eq!(world.instance_material(item, 1), world.material(stone));
    // An item naming none, or not here, has none.
    world.place(bare, [None]);
    assert_eq!(world.instance_material(bare, 0), None);
    world.remove(bare);
    assert_eq!(world.instance_material(bare, 0), None);
    // Removed, a material is gone, and what names it is drawn as though it named none.
    assert!(world.remove_material(moss));
    assert!(!world.remove_material(moss));
    assert_eq!(world.material(moss), None);
    assert!(world.material_mut(moss).is_none());
    world.paint(item, [Some(moss)]);
    assert_eq!(world.instance_material(item, 0), None);
    // Clearing a root takes its materials, and leaves the others'.
    world.clear(scenery);
    assert_eq!(world.material(stone), None);
    assert_eq!(world.material(card), Some(&Material::new(Shading::Unlit)));
    let next = world.add_material(scenery, Material::new(Shading::Own));
    assert_ne!(next, stone);
}

#[test]
fn only_what_its_material_says_is_lit_by_lamps_is_lit_by_its_root_s_lights() {
    let mut world = World::new();
    let root = world.add_root();
    world.set_views(&both(Vec3::new(0.0, 1.6, 0.0), 0.0));
    world.add_light(Light::new(root, Vec3::new(0.0, 1.0, -3.0), 4.0, Vec3::ONE));
    let lit = world.add_material(root, Material::new(Shading::Stylised));
    let glowing = world.add_material(root, Material::new(Shading::Own));
    let near = Some(Aabb::new(
        Vec3::new(-0.5, 0.5, -3.5),
        Vec3::new(0.5, 1.5, -2.5),
    ));
    // An item of each, one of both painted, and one naming a material since removed, which is lit as before.
    let models = world.add(Item::new(root, Layer::Opaque, Mobility::Static).with_material(lit));
    let cubes = world.add(Item::new(root, Layer::Opaque, Mobility::Dynamic).with_material(glowing));
    let parts = world.add(Item::new(root, Layer::Opaque, Mobility::Static).with_material(lit));
    let gone = world.add_material(root, Material::new(Shading::Own));
    let orphan = world.add(Item::new(root, Layer::Opaque, Mobility::Dynamic).with_material(gone));
    let plain = world.add(Item::new(root, Layer::Opaque, Mobility::Dynamic));
    world.remove_material(gone);
    for item in [models, cubes, parts, orphan, plain] {
        world.place(item, [near, near]);
    }
    world.paint(parts, [Some(glowing)]);
    world.set_transform(root, Mat4::IDENTITY);
    world.cull();
    let counts = |item| world.lit(item).map(<[_]>::len).collect::<Vec<_>>();
    assert_eq!(counts(models), [1, 1]);
    assert_eq!(counts(cubes), [0, 0]);
    assert_eq!(counts(parts), [0, 1]);
    assert_eq!(counts(orphan), [1, 1]);
    assert_eq!(counts(plain), [1, 1]);
}
