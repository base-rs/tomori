// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The farmyard's surfaces as the material pipeline loads them: each surface's base colour and normal map, generated
//! and served by its server (`tomori_environment_farmyard::textures`), each into its map's texture array, in the form a
//! device samples, for its materials (`tomori_environment_farmyard::materials`): earth, stone and bark, and the ground's
//! grass, gravel and moss. See `design/farmyard.md` and `design/rendering.md`.
use tomori_assets::AssetRef;
use tomori_environment_farmyard::textures;
use tomori_render::models::Map;
use tomori_render::textures::Compression;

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

    #[test]
    fn each_texture_is_expected_in_the_form_a_device_samples() {
        let expected: Vec<(Map, AssetRef)> = expected(Compression::Astc).collect();
        assert_eq!(expected.len(), 12);
        assert!(
            expected
                .iter()
                .all(|(_, asset)| asset.name().ends_with(".astc.ktx2"))
        );
        assert_eq!(expected[1].0, Map::Normal);
        assert_eq!(expected[11].1.name(), "textures/moss-normal.astc.ktx2");
    }
}
