// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The farmyard's textured materials as the material model describes them (`tomori_world::Material`), each surface's
//! base colour and normal map, served by its server ([`crate::textures`]), read by its own coordinates: a rock's stone
//! by the coordinates its builder unwraps it into ([`crate::unwrap`]), turned and shifted stone by stone, a metre and a
//! half a tile, and each face's plane for anything without them, as the foothills' cliffs, larger; a trunk's bark by
//! the coordinates its builder gives it, around the trunk and up it; and the ground of four layers, earth, grass, gravel
//! and moss, each laid top-down so that it runs on unbroken over faces and chunks, weighed by each corner's layer
//! weights ([`crate::ground`]) and meeting by their heights. Each base colour's factor takes its texture's mean to the
//! colour its faces were drawn in before it was textured, white for a surface of one layer, so that the tiers that do not
//! sample it, Low, and every tier until it has arrived, draw them as before, and those that do vary it about itself.
//! Its clients draw them, and its server declares them, so that it warns should a tier draw less of one than it says.
//! See `design/farmyard.md` and `design/rendering.md`.
use glam::{Vec2, Vec3, Vec4};
use tomori_world::material::{
    Coordinates, Input, Layer, Surface as Layers, TextureInput, TextureReference, TextureTransform,
    Transition, Variation, WeightSource,
};
use tomori_world::{Material, Shading};

use crate::textures::{self, Surface};

/// How strongly each surface's normal map bends its faces' normals.
const RELIEF: f32 = 1.0;

/// How far the ground's layers' heights reach into each other where they meet, as their base colours' alphas hold them.
pub const DEPTH: f32 = 0.2;

/// The coordinates the material named `name` reads `surface` by, and how its tiles vary from piece to piece: a rock's
/// stone by its own first set, unwrapped, turned and shifted stone by stone; the cliffs' by each face's plane, as
/// nothing unwraps them; a trunk's bark by its own first set; and the ground's layers top-down.
fn coordinates(name: &str, surface: &Surface, metres: f32) -> (Coordinates, Variation) {
    let set = Coordinates::Set {
        set: 0,
        transform: TextureTransform {
            scale: Vec2::splat(1.0 / metres),
            ..TextureTransform::default()
        },
    };
    let varied = Variation {
        turn: true,
        shift: true,
        stochastic: false,
    };
    match (name, surface.name) {
        ("cliff", _) => (Coordinates::FacePlane, varied),
        (_, "stone") => (set, varied),
        (_, "bark") => (set, Variation::default()),
        _ => (Coordinates::TopDown, Variation::default()),
    }
}

/// The factor `mean` is multiplied by to make `target` exactly, as a tier that draws a texture's mean multiplies them:
/// their quotient, or the nearest number to it that does.
pub fn factor(target: f32, mean: f32) -> f32 {
    let nearest = (target / mean).to_bits();
    (0..64u32)
        .map(|step| {
            let offset = step.div_ceil(2);
            f32::from_bits(if step % 2 == 1 {
                nearest + offset
            } else {
                nearest - offset
            })
        })
        .find(|factor| factor * mean == target)
        .unwrap_or(target / mean)
}

/// `layer`, of `surface`, its textures in the compressed form `form`, read as the material named `name` reads them, a
/// tile `metres` across, its base colour's factor taking its mean to `color`, its height its base colour's alpha.
fn surfaced(
    layer: Layer,
    name: &str,
    surface: &Surface,
    metres: f32,
    form: &str,
    color: Vec3,
) -> Layer {
    let (coordinates, variation) = coordinates(name, surface, metres);
    let digest = |map| {
        surface
            .asset(map, form)
            .expect("a form the farmyard serves")
            .digest()
    };
    let mean = Vec3::from_array(surface.flat);
    let base = TextureInput {
        texture: TextureReference::new(digest(textures::Map::Colour), mean.extend(surface.height)),
        coordinates,
        scale: metres,
        variation,
        factor: Vec3::new(
            factor(color.x, mean.x),
            factor(color.y, mean.y),
            factor(color.z, mean.z),
        )
        .extend(1.0),
    };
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
    layer
        .with_base_color(Input::Texture(base))
        .with_normal(normal)
        .with_height(Input::Texture(TextureInput {
            texture: base.texture,
            coordinates,
            scale: metres,
            variation,
            factor: 1.0,
        }))
}

/// `material`, named `name`, as the farmyard lays it with its textures in the compressed form `form`, `astc` or `bc7`,
/// if a device samples one: earth, stone, bark and the cliffs of one layer, each a white face's colour varied about
/// itself, as it is without a form; the ground of its four layers, weighed by its corners and meeting by their heights,
/// each of its own colour and mean height without a form; any other as it is.
pub fn laid(mut material: Material, name: &str, form: Option<&str>) -> Material {
    if name == "ground" {
        let layers = crate::ground::LAYERS
            .iter()
            .zip(crate::ground::COLORS)
            .map(|(layer, color)| {
                let surface =
                    Surface::named(layer).expect("each of the ground's layers is a surface");
                match form {
                    Some(form) => surfaced(
                        *material.layer(),
                        name,
                        surface,
                        surface.metres,
                        form,
                        color,
                    ),
                    None => material
                        .layer()
                        .with_base_color(Input::Constant(color.extend(1.0)))
                        .with_height(Input::Constant(surface.height)),
                }
            })
            .collect();
        material.surface = Layers::Layered {
            layers,
            weights: WeightSource::Vertex,
            transition: Transition::Height { depth: DEPTH },
        };
    } else if let Some(((surface, metres), form)) = textures::laid_as(name).zip(form) {
        let layer = surfaced(*material.layer(), name, surface, metres, form, Vec3::ONE);
        material.surface = Layers::single(layer);
    }
    material
}

/// The farmyard's textured materials, each by its name, with their textures in the compressed form `form`, as its
/// server declares them.
pub fn described(form: &str) -> Vec<(&'static str, Material)> {
    ["earth", "stone", "bark", "cliff", "ground"]
        .into_iter()
        .map(|name| {
            (
                name,
                laid(Material::new(Shading::Stylised), name, Some(form)),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomori_world::{Census, Tier};

    #[test]
    fn each_surface_is_read_by_its_own_coordinates_and_draws_its_faces_own_colour_where_unsampled()
    {
        for (name, material) in described("astc") {
            for layer in material.surface.layers() {
                let color = layer.base_color.read().expect("a textured base colour");
                let normal = layer.normal.read().expect("a textured normal map");
                assert_eq!(color.coordinates, normal.coordinates);
                // Its height its base colour's alpha, which costs no read.
                assert_eq!(
                    layer.height.read().map(|height| height.texture),
                    Some(color.texture)
                );
                assert!(color.texture.mean.w > 0.0 && color.texture.mean.w < 1.0);
                assert!(
                    name != "earth" || (color.texture.mean * color.factor).truncate() == Vec3::ONE
                );
            }
        }
        let by = |name: &str| {
            let laid = laid(Material::new(Shading::Stylised), name, Some("bc7"));
            let read = *laid.layer().base_color.read().unwrap();
            (read.coordinates, read.variation, read.scale)
        };
        assert!(matches!(by("stone").0, Coordinates::Set { set: 0, .. }));
        assert!(by("stone").1.turn && by("stone").1.shift);
        assert_eq!(by("cliff").0, Coordinates::FacePlane);
        assert_eq!(by("cliff").2, textures::CLIFF_METRES);
        assert!(matches!(by("bark").0, Coordinates::Set { set: 0, .. }));
        assert_eq!(by("earth").0, Coordinates::TopDown);
        // Anything else as it was.
        let plain = Material::new(Shading::Stylised);
        assert_eq!(laid(plain.clone(), "plain", Some("astc")), plain);
        // Without a form a device samples, earth, stone and bark as they are, the ground's layers by their colours.
        assert_eq!(laid(plain.clone(), "stone", None), plain);
        let colored = laid(plain.clone(), "ground", None);
        assert_eq!(colored.surface.layers().len(), 4);
        assert_eq!(
            colored.surface.layers()[1].base_color,
            Input::Constant(crate::ground::COLORS[1].extend(1.0))
        );
        assert_eq!(colored.features(Tier::Ultra).reads, 0);
        // The ground: its four layers, each top-down, each base colour's mean times its factor exactly its own colour,
        // as Low draws a face all of its weight, varied about it.
        let ground = laid(plain, "ground", Some("astc"));
        let Layers::Layered {
            layers,
            weights,
            transition,
        } = &ground.surface
        else {
            unreachable!("the ground is layered");
        };
        assert_eq!(layers.len(), 4);
        assert_eq!(
            (weights, *transition),
            (&WeightSource::Vertex, Transition::Height { depth: DEPTH })
        );
        for (layer, color) in layers.iter().zip(crate::ground::COLORS) {
            let read = layer.base_color.read().unwrap();
            assert_eq!(read.coordinates, Coordinates::TopDown);
            assert_eq!((read.texture.mean * read.factor).truncate(), color);
        }
        // Within every tier's budget: High samples the two strongest layers, Ultra all four.
        let materials: Vec<Material> = described("astc")
            .into_iter()
            .map(|(_, material)| material)
            .collect();
        let census = Census::of(&materials);
        assert_eq!(census.overruns(), [], "{census}");
        assert!(census.warnings(&[]).is_empty());
        assert_eq!(ground.features(Tier::High).reads, 4);
        assert_eq!(ground.features(Tier::Ultra).reads, 8);
        assert_eq!(ground.features(Tier::Low).reads, 0);
    }

    #[test]
    fn a_factor_takes_its_mean_to_its_target_exactly() {
        let means = textures::SURFACES
            .iter()
            .flat_map(|surface| surface.flat)
            .chain([1.0, 0.25]);
        for mean in means {
            assert_eq!(factor(1.0, mean) * mean, 1.0, "{mean}");
        }
        // Each of the ground's layers' own colour from its own texture's mean.
        for (layer, color) in crate::ground::LAYERS.iter().zip(crate::ground::COLORS) {
            let flat = Surface::named(layer).unwrap().flat;
            for (target, mean) in color.to_array().into_iter().zip(flat) {
                assert_eq!(
                    factor(target, mean) * mean,
                    target,
                    "{layer} {target} {mean}"
                );
            }
        }
        // Where none does, their quotient.
        assert_eq!(factor(1.0, 0.0), f32::INFINITY);
    }
}
