// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The census of a set of materials: its variants in each tier, each material's reads and the layers it drops, and
//! what is over each tier's budget.
use glam::Vec4;

use super::*;
use crate::material::{Layer, Transition, WeightSource};
use crate::{Coordinates, Digest, Input, Shading, Surface, TextureReference};

/// A layer of a base colour texture alone.
fn tiled(name: &str) -> Layer {
    Layer::DEFAULT.with_base_color(Input::texture(
        TextureReference::new(Digest::of(name.as_bytes()), Vec4::ONE),
        Coordinates::TopDown,
        2.0,
        Vec4::ONE,
    ))
}

#[test]
fn a_census_counts_each_tier_s_variants_and_reads_and_the_layers_dropped() {
    let plain = Material::new(Shading::Stylised);
    let tinted = Material::new(Shading::Stylised).with_base_color(Vec4::new(0.5, 0.5, 0.5, 1.0));
    let ground = Material::new(Shading::Stylised).with_surface(Surface::Layered {
        layers: ["earth", "grass", "gravel", "moss", "sand"]
            .into_iter()
            .map(tiled)
            .collect(),
        weights: WeightSource::Vertex,
        transition: Transition::Blend,
    });
    let materials = [plain.clone(), tinted, ground.clone()];
    let census = Census::of(&materials);
    assert_eq!(census.tiers.len(), 3);
    for (census, tier) in census.tiers.iter().zip(Tier::ALL) {
        assert_eq!((census.tier, census.budget), (tier, tier.budget()));
        // The plain and the tinted share a variant: only their factors differ.
        assert_eq!(census.variants.len(), 2, "{tier}");
        assert_eq!(census.variants[0], (plain.features(tier).variant, 2));
        assert_eq!(census.variants[1], (ground.features(tier).variant, 1));
        assert_eq!(census.dropped, [0, 0, 1]);
    }
    assert_eq!(census.tiers[0].reads, [0, 0, 0]);
    assert_eq!(census.tiers[1].reads, [0, 0, 2]);
    assert_eq!(census.tiers[2].reads, [0, 0, 4]);
    assert_eq!(census.tiers[2].most_reads(), 4);
    assert_eq!(Census::of(&[]).tiers[0].most_reads(), 0);
    assert_eq!(census.overruns(), []);
    // Listed, tier by tier.
    let listed = census.to_string();
    assert!(
        listed.starts_with(
            "low: 2 variants, of 16; at most 0 reads a pixel, of 1\n  \
             2 × Stylised, Opaque, hazed, lamps; 1 layers, 0 sampled\n  \
             1 × Stylised, Opaque, hazed, lamps; 4 layers, 0 sampled; weighed by vertex\n"
        ),
        "{listed}"
    );
    assert!(listed.contains("\nhigh: 2 variants, of 32; at most 2 reads a pixel, of 6\n"));
    assert!(listed.contains("\nultra: 2 variants, of 64; at most 4 reads a pixel, of 16\n"));
    assert_eq!(
        listed
            .matches("  material 2 drops 1 past 4 layers\n")
            .count(),
        3
    );
}

#[test]
fn a_census_finds_a_tier_with_too_many_variants_or_a_material_reading_too_much() {
    // Seventeen custom pipelines are more than Low affords an environment.
    let customs: Vec<Material> = (0..17)
        .map(|pipeline| Material::new(Shading::Custom(pipeline)))
        .collect();
    let overruns = Census::of(&customs).overruns();
    assert_eq!(
        overruns,
        [Overrun::Variants {
            tier: Tier::Low,
            variants: 17,
            budget: 16
        }]
    );
    assert_eq!(
        overruns[0].to_string(),
        "low needs 17 variants, past its budget of 16"
    );
    // Four layers each of four maps, three of them sampled in High: twice its six reads, and two more for the unique
    // texture in Low.
    let heavy = |name: &str| {
        tiled(name)
            .with_normal(Input::texture(
                TextureReference::new(Digest::of(b"normals"), Vec4::ONE),
                Coordinates::TopDown,
                2.0,
                1.0,
            ))
            .with_occlusion_roughness_metalness(Input::texture(
                TextureReference::new(Digest::of(b"surface"), Vec4::ONE),
                Coordinates::TopDown,
                2.0,
                glam::Vec3::ONE,
            ))
    };
    let unique = crate::UniqueTexture {
        set: crate::material::UniqueSet(1),
        textures: vec![
            [crate::material::Channel::MacroRed; 4],
            [crate::material::Channel::Occlusion; 4],
        ],
    };
    let ground = Material::new(Shading::Stylised)
        .with_surface(Surface::Layered {
            layers: ["earth", "grass", "gravel", "moss"]
                .into_iter()
                .map(heavy)
                .collect(),
            weights: WeightSource::Vertex,
            transition: Transition::Blend,
        })
        .with_unique(unique);
    let overruns = Census::of(&[Material::new(Shading::Own), ground]).overruns();
    assert_eq!(
        overruns,
        [
            Overrun::Reads {
                tier: Tier::Low,
                material: 1,
                reads: 2,
                budget: 1
            },
            Overrun::Reads {
                tier: Tier::High,
                material: 1,
                reads: 8,
                budget: 6
            }
        ]
    );
    assert_eq!(
        overruns[1].to_string(),
        "high reads material 1 8 times a pixel, past its budget of 6"
    );
}

#[test]
fn a_server_is_told_of_each_material_dropping_layers_and_of_what_is_over_a_budget() {
    let layered = |names: &[&str]| {
        Material::new(Shading::Stylised).with_surface(Surface::Layered {
            layers: names.iter().copied().map(tiled).collect(),
            weights: WeightSource::Vertex,
            transition: Transition::Height { depth: 0.2 },
        })
    };
    let ground = layered(&["earth", "grass", "gravel", "moss", "sand", "snow"]);
    let shore = layered(&["sand", "shingle", "stone", "moss", "weed"]);
    let fitting = layered(&["earth", "grass"]);
    let census = Census::of(&[ground, shore, fitting]);
    let warnings = census.warnings(&["ground", "shore"]);
    // Each tier's, the faintest named by their places.
    assert_eq!(warnings.len(), 6, "{warnings:#?}");
    assert_eq!(
        warnings[0],
        "the material ground drops its faintest layers 5 and 6 in low, past the tier's budget of 4 layers"
    );
    assert_eq!(
        warnings[1],
        "the material shore drops its faintest layer 5 in low, past the tier's budget of 4 layers"
    );
    assert!(warnings[5].ends_with("in ultra, past the tier's budget of 4 layers"));
    assert_eq!(listed([5, 6, 7].into_iter()), "5, 6 and 7");
    assert_eq!(listed(std::iter::empty()), "");
    // What is over a budget, by name, or by place without one.
    let customs: Vec<Material> = (0..17)
        .map(|pipeline| Material::new(Shading::Custom(pipeline)))
        .collect();
    assert_eq!(
        Census::of(&customs).warnings(&[]),
        ["low needs 17 variants, past its budget of 16"]
    );
    let unique = crate::UniqueTexture {
        set: crate::material::UniqueSet(1),
        textures: vec![
            [crate::material::Channel::MacroRed; 4],
            [crate::material::Channel::Occlusion; 4],
        ],
    };
    let reading = Material::new(Shading::Stylised).with_unique(unique);
    assert_eq!(
        Census::of(std::slice::from_ref(&reading)).warnings(&["mural"]),
        ["low reads the material mural 2 times a pixel, past its budget of 1"]
    );
    assert_eq!(
        Census::of(&[reading]).warnings(&[]),
        ["low reads material 0 2 times a pixel, past its budget of 1"]
    );
}
