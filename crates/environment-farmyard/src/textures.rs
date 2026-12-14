// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The farmyard's surface textures: packed earth for the yard, the trail and the campsite's clearing, stone for its
//! rocks and stones, and bark for the pines', cabbage trees' and podocarps' trunks, each a base colour and a normal map
//! made by `tomori-texture-generator` from a recipe here, 1,024 texels a side, so that each map's textures share one
//! texture array, in ASTC, which the Quest samples, and in BC7, which desktops do, as KTX2 with every mip level. Each is
//! named here by the digest of its bytes, so that a client looks for exactly what its server serves, and the materials
//! of the farmyard's models of the same names, [`crate::props::EARTH`], [`crate::props::STONE`] and
//! [`crate::props::BARK`], and the foothills' cliffs, [`crate::props::CLIFF`], with stone's ([`laid_as`]), read them by
//! their own coordinates where a client's tier samples them. The server generates
//! them, with the `side` feature, as it first reads them, [`bundle`]. See `design/farmyard.md` and
//! `design/rendering.md`.
use tomori_assets::{AssetRef, Digest};

/// One of the farmyard's surfaces: the material it is for, by name, the tile it is generated as, how many metres a tile
/// is across where it is laid, its base colour's mean, and the digest of each of its textures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    /// The material it is for, `earth`, `stone` or `bark`, which names its recipe's surface too.
    pub name: &'static str,
    /// Its tile's texels a side, and the seed it is made from.
    pub size: u32,
    pub seed: u32,
    /// How many metres its tile is across, laid on faces.
    pub metres: f32,
    /// Its base colour's mean, linear RGB, as generating it says.
    pub flat: [f32; 3],
    /// The digests of its base colour in ASTC and in BC7, then of its normal map in ASTC and in BC7.
    digests: [&'static str; 4],
}

/// Which of a surface's textures.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Map {
    /// Its base colour, in sRGB.
    Colour,
    /// Its tangent-space normal map.
    Normal,
}

/// The compressed forms each texture is served in, by the names a texture's asset ends in: ASTC, which the Quest
/// samples, and BC7, which desktops do.
pub const FORMS: [&str; 2] = ["astc", "bc7"];

/// The farmyard's surfaces, each 1,024 texels a side. Earth's tile is 3 m across, about 3 mm a texel, laid top-down
/// alike on every chunk of the ground, so that they meet in it, large enough that its repeats are not seen at once;
/// stone's 1.5 m, laid on each face of a rock in its plane; bark's 1 m, laid by each trunk's own coordinates, around it
/// and up it.
pub const SURFACES: [Surface; 3] = [
    Surface {
        name: "earth",
        size: 1024,
        seed: 1,
        metres: 3.0,
        flat: [0.2290567, 0.15205649, 0.09152902],
        digests: [
            "8a0edcf1bbdf0425a02dd30d8f2123f9ef7e96d7c020719e96ea92b48a90bd9f",
            "b9a6ed418ed6b36ef759315f72c84ca0799af76d2a11300e3195fd0d7f7b34ac",
            "cf4fd41632a1d368f14862e69089f7a3e47c65ac660d729f5cf94ea89843c0be",
            "c66646744c773a5b76f33088b0facad9e9cd9a488c209bc68d796a168357c447",
        ],
    },
    Surface {
        name: "stone",
        size: 1024,
        seed: 2,
        metres: 1.5,
        flat: [0.25340748, 0.25104743, 0.24101554],
        digests: [
            "08daa63f8e1524494cdd06cdb2622cf950f2c4ff15781fd50176010e97abbbd0",
            "6d14d75047873760eac59e0d6bbb29258617314e492e12c4013efade3b9ef813",
            "9456aeba14987191c746e00584ff2d32853eb293e39be48540c51f50cb2be454",
            "d4285e13d4fbfb24a022d9f2f015de1373933a4590c5dbf4a5b4117e255c0a45",
        ],
    },
    Surface {
        name: "bark",
        size: 1024,
        seed: 3,
        metres: 1.0,
        flat: [0.14997306, 0.10365735, 0.07478139],
        digests: [
            "282c35caa40ce085554cd35f62e303db9f961f8d0ffa1a513d963de377735e39",
            "9e8d704d9acdd60bce622d6cbb7b0470430dd9910feba260c9a50a2270899c6a",
            "f437366c107f699d154d0fd1e328dfbd6765ab0a5b928349585f4ca985a6c35e",
            "976a6e1363b1bff32a8f55b18a4a71389f68eeba357a546f0cca820527f2058c",
        ],
    },
];

/// How many metres a tile of stone is across on the foothills' cliffs, [`crate::props::CLIFF`], faces many metres
/// high seen from across a pool, where stone's own 1.5 m would repeat as a fine, even grain.
pub const CLIFF_METRES: f32 = 4.0;

/// The surface the material named `name` is laid with, if any, and how many metres its tile is across on its faces:
/// each surface's own material at its own, and the cliffs', `cliff`, with stone's at [`CLIFF_METRES`].
pub fn laid_as(name: &str) -> Option<(&'static Surface, f32)> {
    match name {
        "cliff" => Some((&SURFACES[1], CLIFF_METRES)),
        _ => Surface::named(name).map(|surface| (surface, surface.metres)),
    }
}

impl Surface {
    /// The surface for the material named `name`, if it has one.
    pub fn named(name: &str) -> Option<&'static Surface> {
        SURFACES.iter().find(|surface| surface.name == name)
    }

    /// Its texture `map` in the compressed form `form`, `astc` or `bc7`, as the farmyard serves it, named
    /// `textures/NAME-MAP.FORM.ktx2`; none for another form.
    pub fn asset(&self, map: Map, form: &str) -> Option<AssetRef> {
        let at = FORMS.iter().position(|known| *known == form)?;
        let (index, map_name) = match map {
            Map::Colour => (at, "colour"),
            Map::Normal => (2 + at, "normal"),
        };
        Some(AssetRef::new(
            crate::ID,
            crate::VERSION,
            format!("textures/{}-{map_name}.{form}.ktx2", self.name),
            Digest::parse(self.digests[index]).expect("a surface's digest is written as one"),
        ))
    }
}

/// Every texture the farmyard serves, each surface's base colour and normal map in each form.
pub fn assets() -> impl Iterator<Item = AssetRef> {
    SURFACES.iter().flat_map(|surface| {
        [Map::Colour, Map::Normal].into_iter().flat_map(move |map| {
            FORMS
                .iter()
                .filter_map(move |form| surface.asset(map, form))
        })
    })
}

/// Generating the farmyard's textures, which only a server does.
#[cfg(feature = "side")]
mod generated {
    use std::sync::OnceLock;

    use tomori_assets::{AssetRef, Digest, Library, Source};
    use tomori_texture_generator::{Format, Recipe};

    use super::{Map, SURFACES, Surface};

    /// A surface's recipe.
    pub(super) fn recipe(surface: &Surface) -> Recipe {
        let kind = tomori_texture_generator::Surface::ALL
            .into_iter()
            .find(|kind| kind.name() == surface.name)
            .expect("each of the farmyard's surfaces is one the generator makes");
        Recipe::new(kind, surface.size, surface.seed)
    }

    /// One of a surface's textures: which, in which form, and its bytes.
    pub(super) type Texture = (Map, &'static str, Vec<u8>);

    /// A surface's textures, and its base colour's mean.
    pub(super) fn generate(surface: &Surface) -> (Vec<Texture>, [f32; 3]) {
        let set = recipe(surface).generate();
        let textures = [
            (Map::Colour, &set.color, true),
            (Map::Normal, &set.normal, false),
        ]
        .into_iter()
        .flat_map(|(map, chain, srgb)| {
            [(Format::Astc, "astc"), (Format::Bc7, "bc7")]
                .into_iter()
                .map(move |(format, form)| (map, form, chain.ktx2(format, srgb)))
        })
        .collect();
        (textures, set.flat)
    }

    /// The farmyard's textures, each by its digest, generated once, the first time they are asked for, and the log
    /// says how long that took.
    pub fn textures() -> &'static [(Digest, Vec<u8>)] {
        static TEXTURES: OnceLock<Vec<(Digest, Vec<u8>)>> = OnceLock::new();
        TEXTURES.get_or_init(|| {
            let started = std::time::Instant::now();
            let textures: Vec<(Digest, Vec<u8>)> = SURFACES
                .iter()
                .flat_map(|surface| generate(surface).0)
                .map(|(_, _, bytes)| (Digest::of(&bytes), bytes))
                .collect();
            log::info!(
                "Generated the farmyard's {} textures, {} bytes, in {:.0} ms",
                textures.len(),
                textures.iter().map(|(_, bytes)| bytes.len()).sum::<usize>(),
                started.elapsed().as_secs_f64() * 1e3
            );
            textures
        })
    }

    /// The farmyard's textures, as a source of assets.
    pub struct Generated;

    impl Source for Generated {
        fn read(&self, asset: &AssetRef, limit: usize) -> Option<Vec<u8>> {
            textures()
                .iter()
                .find(|(digest, _)| *digest == asset.digest())
                .map(|(_, bytes)| bytes[..bytes.len().min(limit)].to_vec())
        }
    }

    /// Add the farmyard's textures to the program's asset library, generated the first time one is read, as the server
    /// does as it registers the farmyard, so that its content store serves them.
    pub fn bundle() {
        static BUNDLED: OnceLock<()> = OnceLock::new();
        BUNDLED.get_or_init(|| Library::shared().add(Generated));
    }
}

#[cfg(feature = "side")]
pub use generated::{Generated, bundle, textures};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_material_of_a_surface_names_its_textures_in_each_form() {
        let names: Vec<String> = assets().map(|asset| asset.name().to_owned()).collect();
        assert_eq!(names.len(), 12);
        assert_eq!(names[0], "textures/earth-colour.astc.ktx2");
        assert_eq!(names[3], "textures/earth-normal.bc7.ktx2");
        assert_eq!(names[11], "textures/bark-normal.bc7.ktx2");
        // Each of its own bytes.
        let mut digests: Vec<Digest> = assets().map(|asset| asset.digest()).collect();
        digests.sort_by_key(|digest| digest.to_string());
        digests.dedup();
        assert_eq!(digests.len(), 12);
        assert_eq!(
            Surface::named("stone").map(|surface| surface.metres),
            Some(1.5)
        );
        assert_eq!(Surface::named("plain"), None);
        assert_eq!(laid_as("stone"), Some((&SURFACES[1], 1.5)));
        assert_eq!(laid_as("cliff"), Some((&SURFACES[1], CLIFF_METRES)));
        assert_eq!(laid_as("plain"), None);
        assert_eq!(SURFACES[0].asset(Map::Colour, "etc2"), None);
        // Each a material of the farmyard's models, of the same name, and of one size, as a texture array's are.
        let materials = crate::props::materials();
        for (surface, material) in
            SURFACES
                .iter()
                .zip([crate::props::EARTH, crate::props::STONE, crate::props::BARK])
        {
            assert_eq!(materials[material].name.as_deref(), Some(surface.name));
            assert_eq!(surface.size, SURFACES[0].size);
        }
    }

    /// What the server generates is exactly what the farmyard names, by digest, and its base colour's mean is as said.
    #[cfg(feature = "side")]
    #[test]
    fn the_textures_generated_are_those_their_digests_name() {
        log::set_max_level(log::LevelFilter::Trace);
        let mut found = Vec::new();
        for surface in &SURFACES {
            let (textures, flat) = generated::generate(surface);
            for (map, form, bytes) in textures {
                let asset = surface.asset(map, form).unwrap();
                assert!(bytes.starts_with(&tomori_texture_generator::KTX2));
                assert!(bytes.len() as u64 <= tomori_protocol::ContentKind::Texture.most_bytes());
                found.push(format!("{} {}", asset.name(), Digest::of(&bytes)));
            }
            found.push(format!("{} flat {flat:?}", surface.name));
        }
        let expected: Vec<String> = SURFACES
            .iter()
            .flat_map(|surface| {
                [Map::Colour, Map::Normal]
                    .into_iter()
                    .flat_map(move |map| {
                        FORMS.iter().map(move |form| {
                            let asset = surface.asset(map, form).unwrap();
                            format!("{} {}", asset.name(), asset.digest())
                        })
                    })
                    .chain([format!("{} flat {:?}", surface.name, surface.flat)])
            })
            .collect();
        assert_eq!(found, expected, "{found:#?}");
        // And the library reads them, once bundled.
        bundle();
        let asset = SURFACES[2].asset(Map::Normal, "astc").unwrap();
        assert!(tomori_assets::Library::shared().bytes(&asset).is_ok());
    }
}
