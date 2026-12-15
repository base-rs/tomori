// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The farmyard's earth, stone and bark as materials: each surface's base colour and normal map, generated and served
//! by its server (`tomori_environment_farmyard::textures`), read by its own coordinates. The ground's earth is laid
//! top-down, so that it runs on unbroken over faces and chunks; a rock's stone on each face's plane, upright, each
//! stone turned and shifted its own way, until the generator unwraps rocks into coordinates of their own; and a trunk's
//! bark by the coordinates its builder gives it, around the trunk and up it, so that its grain runs up every face. Each
//! base colour's factor is its texture's mean's reciprocal, so that the tiers that do not sample it, Low, and every tier
//! until it has arrived, draw each face's own colour exactly as before, and those that do vary it about itself. See
//! `design/farmyard.md` and `design/rendering.md`.
use glam::{Vec2, Vec3, Vec4};
use tomori_assets::AssetRef;
use tomori_environment_farmyard::textures::{self, Surface};
use tomori_render::models::Map;
use tomori_render::textures::Compression;
use tomori_render::world::Material;
use tomori_render::world::material::{
    Coordinates, Input, Surface as Layers, TextureInput, TextureReference, TextureTransform,
    Variation,
};

/// How strongly each surface's normal map bends its faces' normals.
const RELIEF: f32 = 1.0;

/// The coordinates `surface` is read by, a tile `metres` across, and how its tiles vary from piece to piece.
fn coordinates(surface: &Surface, metres: f32) -> (Coordinates, Variation) {
    match surface.name {
        "earth" => (Coordinates::TopDown, Variation::default()),
        "stone" => (
            Coordinates::FacePlane,
            Variation {
                turn: true,
                shift: true,
                stochastic: false,
            },
        ),
        _ => (
            Coordinates::Set {
                set: 0,
                transform: TextureTransform {
                    scale: Vec2::splat(1.0 / metres),
                    ..TextureTransform::default()
                },
            },
            Variation::default(),
        ),
    }
}

/// The factor a texture of mean `mean` is multiplied by so that the two make one exactly, as a tier that draws its
/// mean multiplies them: its reciprocal, or the nearest number to it that does.
pub(super) fn reciprocal(mean: f32) -> f32 {
    let nearest = (1.0 / mean).to_bits();
    (0..64u32)
        .map(|step| {
            let offset = step.div_ceil(2);
            f32::from_bits(if step % 2 == 1 {
                nearest + offset
            } else {
                nearest - offset
            })
        })
        .find(|factor| factor * mean == 1.0)
        .unwrap_or(1.0 / mean)
}

/// `material`, of `surface`, its textures in the compressed form `form`: its base colour and normal map read by the
/// surface's coordinates, a tile `metres` across, its base colour's factor taking its mean to white, its other parts as
/// they were.
pub(super) fn laid(
    mut material: Material,
    surface: &Surface,
    metres: f32,
    form: Compression,
) -> Material {
    let (coordinates, variation) = coordinates(surface, metres);
    let digest = |map| {
        surface
            .asset(map, form.name())
            .expect("a form the farmyard serves")
            .digest()
    };
    let mean = Vec3::from_array(surface.flat);
    let color = Input::Texture(TextureInput {
        texture: TextureReference::new(digest(textures::Map::Colour), mean.extend(surface.height)),
        coordinates,
        scale: metres,
        variation,
        factor: mean.map(reciprocal).extend(1.0),
    });
    let normal = Input::Texture(TextureInput {
        texture: TextureReference::new(
            digest(textures::Map::Normal),
            Vec4::new(0.5, 0.5, 1.0, 1.0),
        ),
        coordinates,
        scale: metres,
        variation,
        factor: RELIEF,
    });
    let layer = material.layer().with_base_color(color).with_normal(normal);
    material.surface = Layers::single(layer);
    material
}

/// The textures the farmyard's materials name, each of its map, in the form `form` a device samples.
pub(super) fn expected(form: Compression) -> impl Iterator<Item = (Map, AssetRef)> {
    textures::SURFACES.iter().flat_map(move |surface| {
        [
            (Map::Color, textures::Map::Colour),
            (Map::Normal, textures::Map::Normal),
        ]
        .map(|(map, texture)| {
            (
                map,
                surface
                    .asset(texture, form.name())
                    .expect("a form the farmyard serves"),
            )
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomori_render::world::{Shading, Tier};

    #[test]
    fn each_surface_is_read_by_its_own_coordinates_and_draws_its_faces_own_colour_where_unsampled()
    {
        let plain = Material::new(Shading::Stylised);
        for surface in &textures::SURFACES {
            let laid = laid(plain.clone(), surface, surface.metres, Compression::Astc);
            let layer = laid.layer();
            let color = layer.base_color.read().expect("a textured base colour");
            let normal = layer.normal.read().expect("a textured normal map");
            assert_eq!(color.coordinates, normal.coordinates);
            // Its mean times its factor exactly white, as Low draws it; its alpha its mean height.
            assert_eq!(color.texture.mean.w, surface.height);
            assert_eq!(
                (color.texture.mean * color.factor).truncate(),
                Vec3::ONE,
                "{}",
                surface.name
            );
            // Within High's budget, two reads, and none in Low.
            assert_eq!(laid.features(Tier::High).reads, 2);
            assert_eq!(laid.features(Tier::Low).reads, 0);
        }
        let by = |name: &str| {
            let (surface, metres) = textures::laid_as(name).unwrap();
            coordinates(surface, metres)
        };
        assert_eq!(by("earth").0, Coordinates::TopDown);
        assert_eq!(by("stone").0, Coordinates::FacePlane);
        assert!(by("stone").1.turn && by("stone").1.shift);
        // The cliffs as stone, on each face's plane, a larger tile.
        assert_eq!(by("cliff"), by("stone"));
        let cliff = laid(
            plain.clone(),
            &textures::SURFACES[1],
            textures::CLIFF_METRES,
            Compression::Bc7,
        );
        let cliff = cliff.layer().base_color.read().unwrap();
        assert_eq!(cliff.scale, textures::CLIFF_METRES);
        let stone = textures::SURFACES[1].asset(textures::Map::Colour, "bc7");
        assert_eq!(
            Some(cliff.texture.digest),
            stone.map(|stone| stone.digest())
        );
        assert!(matches!(by("bark").0, Coordinates::Set { set: 0, .. }));
        // Each texture expected in the form a device samples, base colours and normal maps.
        let expected: Vec<(Map, AssetRef)> = expected(Compression::Astc).collect();
        assert_eq!(expected.len(), 6);
        assert!(
            expected
                .iter()
                .all(|(_, asset)| asset.name().ends_with(".astc.ktx2"))
        );
        assert_eq!(expected[1].0, Map::Normal);
    }

    #[test]
    fn a_factor_takes_its_mean_to_exactly_one() {
        let means = textures::SURFACES
            .iter()
            .flat_map(|surface| surface.flat)
            .chain([1.0, 0.25]);
        for mean in means {
            assert_eq!(reciprocal(mean) * mean, 1.0, "{mean}");
        }
        // Where none does, its reciprocal.
        assert_eq!(reciprocal(0.0), f32::INFINITY);
    }
}
