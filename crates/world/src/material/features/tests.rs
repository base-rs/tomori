// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Each tier's reduction of a material: what it samples, by which coordinates, what it computes, how many layers it
//! keeps, and how many reads a pixel costs.
use glam::{Vec3, Vec4};
use tomori_assets::Digest;

use super::*;
use crate::material::{
    Rule, TextureInput, TextureReference, TextureTransform, UniqueSet, UniqueTexture, Variation,
};

fn texture(name: &str) -> TextureReference {
    TextureReference::new(Digest::of(name.as_bytes()), Vec4::splat(0.5))
}

/// A layer of base colour and normal maps, top-down, and its height in the base colour's alpha.
fn tiled(name: &str) -> Layer {
    let colour = texture(name);
    Layer::DEFAULT
        .with_base_color(Input::texture(colour, Coordinates::TopDown, 2.0, Vec4::ONE))
        .with_normal(Input::texture(
            texture(&format!("{name} normals")),
            Coordinates::TopDown,
            2.0,
            1.0,
        ))
        .with_height(Input::texture(colour, Coordinates::TopDown, 2.0, 1.0))
}

#[test]
fn a_constant_material_is_one_variant_reading_nothing_in_every_tier() {
    let plain = Material::new(Shading::Stylised);
    let low = plain.features(Tier::Low);
    for tier in Tier::ALL {
        let features = plain.features(tier);
        assert_eq!(features, low, "{tier}");
        assert_eq!((features.reads, features.dropped), (0, 0));
    }
    assert_eq!(
        low.variant,
        Variant {
            shading: Shading::Stylised,
            alpha: Alpha::Opaque,
            hazed: true,
            lamps: true,
            layers: 1,
            ..Variant::default()
        }
    );
    // Its alpha and flags are its variant's.
    let blended = Material::new(Shading::Unlit)
        .with_alpha(Alpha::Blend)
        .with_haze(false)
        .features(Tier::High);
    assert_eq!(
        (
            blended.variant.shading,
            blended.variant.alpha,
            blended.variant.hazed,
            blended.variant.lamps
        ),
        (Shading::Unlit, Alpha::Blend, false, false)
    );
    // Low draws what is physically based as stylised; the others as declared.
    let physical = Material::new(Shading::PhysicallyBased);
    assert_eq!(
        physical.features(Tier::Low).variant.shading,
        Shading::Stylised
    );
    assert_eq!(
        physical.features(Tier::High).variant.shading,
        Shading::PhysicallyBased
    );
    assert_eq!(
        physical.features(Tier::Ultra).variant.shading,
        Shading::PhysicallyBased
    );
}

#[test]
fn low_samples_no_layer_high_its_main_maps_and_ultra_all_of_them() {
    let mut layer = tiled("bark")
        .with_occlusion_roughness_metalness(Input::texture(
            texture("bark surface"),
            Coordinates::Set {
                set: 0,
                transform: TextureTransform::default(),
            },
            1.0,
            Vec3::ONE,
        ))
        .with_emissive(Input::texture(
            texture("embers"),
            Coordinates::FacePlane,
            1.0,
            Vec3::ONE,
        ));
    let bark = Material::new(Shading::Stylised).with_surface(Surface::single(layer));
    let low = bark.features(Tier::Low);
    assert_eq!((low.reads, low.variant.sampled), (0, 0));
    assert_eq!(low.variant.maps, Maps::default());
    assert_eq!(low.variant.modes, Modes::default());
    let high = bark.features(Tier::High);
    assert_eq!((high.reads, high.variant.sampled), (3, 1));
    assert_eq!(
        high.variant.maps,
        Maps {
            base_color: true,
            normal: true,
            occlusion_roughness_metalness: true,
            ..Maps::default()
        }
    );
    assert_eq!(
        high.variant.modes,
        Modes {
            sets: 1,
            top_down: true,
            ..Modes::default()
        }
    );
    // Ultra adds its emission; its height is its base colour's alpha, read with it.
    let ultra = bark.features(Tier::Ultra);
    assert_eq!((ultra.reads, ultra.variant.sampled), (4, 1));
    assert!(ultra.variant.maps.emissive && !ultra.variant.maps.height);
    assert!(ultra.variant.modes.face_plane);
    // A height of its own is one more read, in Ultra alone.
    layer.height = Input::texture(texture("bark height"), Coordinates::TopDown, 2.0, 1.0);
    let bark = bark.with_surface(Surface::single(layer));
    assert_eq!(bark.features(Tier::High).reads, 3);
    let ultra = bark.features(Tier::Ultra);
    assert_eq!(ultra.reads, 5);
    assert!(ultra.variant.maps.height);
    // A set past the fourth is kept apart, in the last bit.
    layer.base_color = Input::texture(
        texture("decal"),
        Coordinates::Set {
            set: 9,
            transform: TextureTransform::default(),
        },
        1.0,
        Vec4::ONE,
    );
    let decal = bark.with_surface(Surface::single(layer));
    assert_eq!(decal.features(Tier::High).variant.modes.sets, 0b1000_0001);
}

#[test]
fn triplanar_and_stochastic_reads_cost_three_each_in_ultra_and_one_below() {
    let read = |coordinates, stochastic| {
        let base_color = Input::Texture(TextureInput {
            texture: texture("stone"),
            coordinates,
            scale: 1.5,
            variation: Variation {
                stochastic,
                ..Variation::default()
            },
            factor: Vec4::ONE,
        });
        Material::new(Shading::Stylised)
            .with_surface(Surface::single(Layer::DEFAULT.with_base_color(base_color)))
    };
    let triplanar = Coordinates::Triplanar { sharpness: 4.0 };
    // High draws triplanar as each face's plane, and tiles plainly.
    let high = read(triplanar, true).features(Tier::High);
    assert_eq!(high.reads, 1);
    assert!(high.variant.modes.face_plane && !high.variant.modes.triplanar);
    assert!(!high.variant.stochastic);
    let ultra = |coordinates, stochastic| read(coordinates, stochastic).features(Tier::Ultra);
    assert_eq!(ultra(Coordinates::Solid, false).reads, 1);
    assert!(ultra(Coordinates::Solid, false).variant.modes.solid);
    assert_eq!(ultra(triplanar, false).reads, 3);
    assert!(ultra(triplanar, false).variant.modes.triplanar);
    assert_eq!(ultra(Coordinates::TopDown, true).reads, 3);
    assert!(ultra(Coordinates::TopDown, true).variant.stochastic);
    assert_eq!(ultra(triplanar, true).reads, 9);
    // Turned and shifted pieces cost nothing more.
    assert_eq!(
        Variation {
            turn: true,
            shift: true,
            stochastic: false
        },
        Variation {
            turn: true,
            shift: true,
            ..Variation::default()
        }
    );
}

#[test]
fn each_tier_computes_the_functions_it_affords_and_draws_the_factor_of_the_rest() {
    let procedural = |function| Input::Procedural {
        function,
        parameters: Vec4::ONE,
        factor: Vec3::ZERO,
    };
    let water = Material::new(Shading::Custom(2)).with_surface(Surface::single(
        Layer::DEFAULT
            .with_emissive(procedural(Function::Ripples))
            .with_occlusion_roughness_metalness(procedural(Function::Wetness))
            .with_normal(Input::Procedural {
                function: Function::Noise,
                parameters: Vec4::ONE,
                factor: 1.0,
            }),
    ));
    let computed = |tier| water.features(tier).variant.procedural;
    assert_eq!(computed(Tier::Low), Functions::default());
    assert_eq!(
        computed(Tier::High),
        Functions {
            ripples: true,
            wetness: true,
            noise: false
        }
    );
    assert_eq!(
        computed(Tier::Ultra),
        Functions {
            ripples: true,
            wetness: true,
            noise: true
        }
    );
    for tier in Tier::ALL {
        assert_eq!(water.features(tier).reads, 0);
    }
    // Its colour too, by noise, in Ultra alone.
    let veined = Material::new(Shading::Stylised).with_surface(Surface::single(
        Layer::DEFAULT.with_base_color(Input::Procedural {
            function: Function::Noise,
            parameters: Vec4::ONE,
            factor: Vec4::ONE,
        }),
    ));
    assert!(!veined.features(Tier::High).variant.procedural.noise);
    assert!(veined.features(Tier::Ultra).variant.procedural.noise);
}

#[test]
fn a_tier_keeps_the_layers_its_budget_affords_dropping_the_faintest() {
    // Six layers, the second the costliest, each by vertex weights, the unique texture's and a rule, meeting by height.
    let mut layers: Vec<Layer> = ["earth", "grass", "gravel", "moss", "sand", "snow"]
        .into_iter()
        .map(tiled)
        .collect();
    layers[1].occlusion_roughness_metalness = Input::texture(
        texture("grass surface"),
        Coordinates::TopDown,
        2.0,
        Vec3::ONE,
    );
    let ground = Material::new(Shading::Stylised).with_surface(Surface::Layered {
        layers,
        weights: WeightSource::Product(vec![
            WeightSource::Vertex,
            WeightSource::Unique,
            WeightSource::Rule(vec![Rule::Slope {
                start: 0.7,
                end: 0.9,
            }]),
        ]),
        transition: Transition::Height { depth: 0.2 },
    });
    for tier in Tier::ALL {
        let features = ground.features(tier);
        assert_eq!(tier.budget().layers, 4);
        assert_eq!(
            (features.variant.layers, features.dropped),
            (4, 2),
            "{tier}"
        );
    }
    // Low blends the layers' means at each vertex, by its vertices' weights and rules; it reads no unique weights.
    let low = ground.features(Tier::Low).variant;
    assert_eq!(low.sampled, 0);
    assert_eq!(
        low.weights,
        Weights {
            vertex: true,
            unique: false,
            rules: true
        }
    );
    assert!(!low.height_transition);
    // High samples the two costliest at each pixel, by their heights.
    let high = ground.features(Tier::High);
    assert_eq!((high.variant.sampled, high.reads), (2, 5));
    assert!(high.variant.weights.unique && high.variant.height_transition);
    // Ultra samples every layer it keeps.
    let ultra = ground.features(Tier::Ultra);
    assert_eq!((ultra.variant.sampled, ultra.reads), (4, 9));
    // Within the budget, nothing is dropped; of one layer, there are no weights; cross-faded, no heights.
    let mut few = ground.clone();
    let Surface::Layered {
        layers, transition, ..
    } = &mut few.surface
    else {
        unreachable!()
    };
    layers.truncate(1);
    *transition = Transition::Blend;
    let one = few.features(Tier::High);
    assert_eq!((one.variant.layers, one.dropped, one.reads), (1, 0, 2));
    assert_eq!(one.variant.weights, Weights::default());
    let Surface::Layered { layers, .. } = &mut few.surface else {
        unreachable!()
    };
    layers.push(tiled("clay"));
    let two = few.features(Tier::High);
    assert_eq!((two.variant.layers, two.reads), (2, 4));
    assert!(!two.variant.height_transition && two.variant.weights.vertex);
    // Equal costs are taken in order: three alike in High read two of them.
    let Surface::Layered { layers, .. } = &mut few.surface else {
        unreachable!()
    };
    layers.push(tiled("silt"));
    assert_eq!(few.features(Tier::High).reads, 4);
}

#[test]
fn low_reads_a_unique_texture_s_macro_colour_and_occlusion_and_the_others_all_of_it() {
    let unique = |textures| {
        Material::new(Shading::Stylised).with_unique(UniqueTexture {
            set: UniqueSet(0),
            textures,
        })
    };
    let ground = unique(vec![
        [
            Channel::MacroRed,
            Channel::MacroGreen,
            Channel::MacroBlue,
            Channel::Occlusion,
        ],
        [
            Channel::Weight(0),
            Channel::Weight(1),
            Channel::Wetness,
            Channel::Wear,
        ],
        [Channel::Unused; 4],
    ]);
    let reads = |material: &Material, tier| {
        let features = material.features(tier);
        (
            features.variant.unique,
            features.reads,
            features.variant.modes.sets,
        )
    };
    assert_eq!(reads(&ground, Tier::Low), (1, 1, 0b10));
    assert_eq!(reads(&ground, Tier::High), (2, 2, 0b10));
    assert_eq!(reads(&ground, Tier::Ultra), (2, 2, 0b10));
    // Only weights: Low reads none of it.
    let weights = unique(vec![[
        Channel::Weight(0),
        Channel::Unused,
        Channel::Unused,
        Channel::Unused,
    ]]);
    assert_eq!(reads(&weights, Tier::Low), (0, 0, 0));
    assert_eq!(reads(&weights, Tier::High), (1, 1, 0b10));
    // Occlusion alone, as a rock's, or its macro colour's green, Low reads too.
    for channel in [
        Channel::Occlusion,
        Channel::MacroRed,
        Channel::MacroGreen,
        Channel::MacroBlue,
    ] {
        let one = unique(vec![[
            channel,
            Channel::Unused,
            Channel::Unused,
            Channel::Unused,
        ]]);
        assert_eq!(reads(&one, Tier::Low), (1, 1, 0b10), "{channel:?}");
    }
}

#[test]
fn a_variant_is_listed_by_what_it_samples_reads_by_and_computes() {
    let plain = Material::new(Shading::Unlit).with_haze(false);
    assert_eq!(
        plain.features(Tier::High).variant.to_string(),
        "Unlit, Opaque; 1 layers, 0 sampled"
    );
    // Everything at once, in Ultra.
    let mut layers: Vec<Layer> = ["earth", "grass"].into_iter().map(tiled).collect();
    layers[0].occlusion_roughness_metalness = Input::Texture(TextureInput {
        texture: texture("earth surface"),
        coordinates: Coordinates::Triplanar { sharpness: 2.0 },
        scale: 2.0,
        variation: Variation {
            stochastic: true,
            ..Variation::default()
        },
        factor: Vec3::ONE,
    });
    let set = |set| Coordinates::Set {
        set,
        transform: TextureTransform::default(),
    };
    layers[1].emissive = Input::texture(texture("glow"), set(0), 1.0, Vec3::ONE);
    layers[1].height = Input::texture(texture("height"), set(2), 1.0, 1.0);
    layers[1].normal = Input::texture(texture("bumps"), set(3), 1.0, 1.0);
    layers[1].base_color = Input::texture(texture("decal"), set(6), 1.0, Vec4::ONE);
    layers[1].occlusion_roughness_metalness = Input::Procedural {
        function: Function::Noise,
        parameters: Vec4::ONE,
        factor: Vec3::ONE,
    };
    let mut everything = Material::new(Shading::PhysicallyBased)
        .with_surface(Surface::Layered {
            layers,
            weights: WeightSource::Product(vec![
                WeightSource::Vertex,
                WeightSource::Unique,
                WeightSource::Rule(vec![Rule::Height {
                    start: 0.0,
                    end: 1.0,
                }]),
            ]),
            transition: Transition::Height { depth: 0.1 },
        })
        .with_alpha(Alpha::Mask)
        .with_unique(UniqueTexture {
            set: UniqueSet(3),
            textures: vec![[Channel::Occlusion; 4]],
        });
    everything.surface.layers_mut()[0].emissive = Input::Procedural {
        function: Function::Ripples,
        parameters: Vec4::ONE,
        factor: Vec3::ZERO,
    };
    everything.surface.layers_mut()[0].height = Input::Procedural {
        function: Function::Wetness,
        parameters: Vec4::ONE,
        factor: 0.5,
    };
    assert_eq!(
        everything.features(Tier::Ultra).variant.to_string(),
        "PhysicallyBased, Mask, hazed; 2 layers, 2 sampled; \
         maps base colour, normal, occlusion roughness metalness, emissive, height; \
         by set 0, set 1, set 2, set 3, a later set, top-down, triplanar; weighed by vertex, unique, rules; \
         with height transitions, stochastic tiling, a unique texture of 1 reads; computing ripples, wetness, noise"
    );
}
