// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The farmyard's surface textures: packed earth, stone for its rocks and stones, bark for the pines', cabbage trees'
//! and podocarps' trunks, and the ground's grass, gravel and moss, each a base colour, its alpha its height, and a normal
//! map made by `tomori-texture-generator` from a recipe here, 1,024 texels a side, so that each map's textures share one
//! texture array, in ASTC, which the Quest samples, and in BC7, which desktops do, as KTX2 with every mip level. Each is
//! named here by the digest of its bytes, so that a client looks for exactly what its server serves, and the materials
//! of the farmyard's models of the same names, [`crate::props::EARTH`], [`crate::props::STONE`] and
//! [`crate::props::BARK`], the foothills' cliffs, [`crate::props::CLIFF`], with stone's ([`laid_as`]), and the ground's
//! layers, [`crate::props::GROUND`], read them by their own coordinates where a client's tier samples them
//! ([`crate::materials`]). The server generates them, with the `side` feature, as it first reads them, [`bundle`], or
//! reads them from the folder that [`GENERATED_TEXTURES`] names, if it keeps them, as the test workflow's many processes
//! do. See `design/farmyard.md` and `design/rendering.md`.
use tomori_assets::{AssetRef, Digest};

/// One of the farmyard's surfaces: the material it is for, by name, the tile it is generated as, how many metres a tile
/// is across where it is laid, its base colour's mean and its mean height, its alpha's, and the digest of each of its
/// textures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    /// The material or the ground's layer it is for, `earth`, `stone`, `bark`, `grass`, `gravel` or `moss`, which names its
    /// recipe's surface too.
    pub name: &'static str,
    /// Its tile's texels a side, and the seed it is made from.
    pub size: u32,
    pub seed: u32,
    /// How many metres its tile is across, laid on faces.
    pub metres: f32,
    /// Its base colour's mean, linear RGB, and its height's, from 0 to 1, as generating it says.
    pub flat: [f32; 3],
    pub height: f32,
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
/// stone's 1.5 m, laid by each rock's unwrapped coordinates; bark's 1 m, laid by each trunk's own coordinates, around it
/// and up it; and the ground's grass, 2 m, its gravel, 1.5 m, and its moss, 2 m, each laid top-down as earth is.
pub const SURFACES: [Surface; 6] = [
    Surface {
        name: "earth",
        size: 1024,
        seed: 1,
        metres: 3.0,
        flat: [0.2290567, 0.15205649, 0.09152902],
        height: 0.22425401,
        digests: [
            "010097bfdaad63479e91ab9825ded2869a7b04b554f2a5d86990ccef9088ce90",
            "9324a6baa402982be9688c5465129c4cfcbdeb737630d07a9e4e77f08b59ec8e",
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
        height: 0.3516191,
        digests: [
            "b69d89c88966eae1c3eb3c4498ae1379772185520c3bb896fbfb4fc2e282f6e1",
            "28e64c174b85861385049e04cee7b6477ca292831828d6f635d2cab01d049127",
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
        height: 0.5922769,
        digests: [
            "7b05fab8f2e6ede535247b8f9095f36e9085325627cb858c3ae36535c732fb32",
            "ed7bf4c7ab9e891114634cdc45473d7f889c8d867718684c694d2efb34ae4031",
            "f437366c107f699d154d0fd1e328dfbd6765ab0a5b928349585f4ca985a6c35e",
            "976a6e1363b1bff32a8f55b18a4a71389f68eeba357a546f0cca820527f2058c",
        ],
    },
    Surface {
        name: "grass",
        size: 1024,
        seed: 4,
        metres: 2.0,
        flat: [0.07967997, 0.12651928, 0.048770297],
        height: 0.50524426,
        digests: [
            "a5ad376ef2becaa9fb91eaaacff9975471f1424aef04fea225f392f3f2dad1eb",
            "bd74df14f0d234082d78b8fa2b7915c654e854b50562e0a25c5785fa2f4c7004",
            "61f3528570548f7f77c95bcd5f9374eb63f6e5d6b9ea516b2a8d301571964fa6",
            "923823dd6b6e335a864a748708e110186baf752ae3331de22f2eeb58333c8d88",
        ],
    },
    Surface {
        name: "gravel",
        size: 1024,
        seed: 5,
        metres: 1.5,
        flat: [0.17271528, 0.15747109, 0.13933618],
        height: 0.46110034,
        digests: [
            "6fedad137cb9b831f0265910c12ea99b26fd5e9f62ce97a9084923e06dfd220e",
            "b4fd314c71680f7e7bf738309e4339d14b85c7edc5edac8b4e0446be66ae747e",
            "3219d25eefa71a89c040513e78017256ba020e35ce9839c3ffe98d5797f49440",
            "47c05e3042156608f55a29de3ad77623263a618e80bb9859d1c203d5f7d21cd8",
        ],
    },
    Surface {
        name: "moss",
        size: 1024,
        seed: 6,
        metres: 2.0,
        flat: [0.09966863, 0.15195389, 0.04070119],
        height: 0.63001674,
        digests: [
            "3dc7afe01f21e63c621040b3b44a45f8a3fca7b9e6d2cc0baadd1b186f1ec702",
            "181e009ba38c4126c7830af49e0010cc3cdc8cc4741eed15c1565a76d3a9872e",
            "9bc4f76ce12ac5b22c2ca9832a3de8e5fab207ac2f51facb45d52f64434ec8e6",
            "2c09a28c7dbba5a3620969ec50ae95cc07bbb0312862b133ee3344d1ae47740c",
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
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    use tomori_assets::{AssetRef, Digest, Library, Source};
    use tomori_texture_generator::{Format, Recipe};

    use super::{FORMS, Map, SURFACES, Surface};

    /// The environment variable naming a folder in which the farmyard's textures are kept once generated, each in a file
    /// named by its digest, so that another process reads them there rather than generating them again, as each of the
    /// test workflow's processes that serves the farmyard would.
    pub const GENERATED_TEXTURES: &str = "TOMORI_GENERATED_TEXTURES";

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

    /// A surface's textures, its base colour's mean and its mean height.
    pub(super) fn generate(surface: &Surface) -> (Vec<Texture>, [f32; 3], f32) {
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
        (textures, set.flat, set.height)
    }

    /// `surface`'s lock in `folder`, if there is one, held until it is dropped, so that one process at a time reads,
    /// or generates and keeps, its textures there, and another that asks for them meanwhile waits to read them.
    pub(super) fn locked(surface: &Surface, folder: Option<&Path>) -> Option<std::fs::File> {
        folder.and_then(|folder| {
            let _ = std::fs::create_dir_all(folder);
            std::fs::File::create(folder.join(format!("{}.lock", surface.name)))
                .and_then(|file| file.lock().map(|()| file))
                .ok()
        })
    }

    /// Keep `textures` in `folder`, if there is one, each in a file named by its digest, written beside it and then
    /// moved into place, so that another process reads it whole or not at all.
    pub(super) fn keep(folder: Option<&Path>, textures: &[Texture]) {
        folder.into_iter().for_each(|folder| {
            let _ = std::fs::create_dir_all(folder);
            for (_, _, bytes) in textures {
                let digest = Digest::of(bytes);
                let part = folder.join(format!("{digest}.{}.part", std::process::id()));
                let _ = std::fs::write(&part, bytes)
                    .and_then(|()| std::fs::rename(&part, folder.join(digest.to_string())));
            }
        });
    }

    /// `surface`'s textures, each by its digest: read from `folder` if it holds every one, each checked against its
    /// digest, or generated, and kept there, while holding its lock there.
    pub(super) fn kept(surface: &Surface, folder: Option<&Path>) -> Vec<(Digest, Vec<u8>)> {
        let _lock = locked(surface, folder);
        let digests: Vec<Digest> = [Map::Colour, Map::Normal]
            .into_iter()
            .flat_map(|map| FORMS.iter().map(move |form| (map, *form)))
            .filter_map(|(map, form)| surface.asset(map, form))
            .map(|asset| asset.digest())
            .collect();
        let read = folder.and_then(|folder| {
            digests
                .iter()
                .map(|digest| {
                    std::fs::read(folder.join(digest.to_string()))
                        .ok()
                        .filter(|bytes| Digest::of(bytes) == *digest)
                        .map(|bytes| (*digest, bytes))
                })
                .collect::<Option<Vec<_>>>()
        });
        read.unwrap_or_else(|| {
            let generated = generate(surface).0;
            keep(folder, &generated);
            generated
                .into_iter()
                .map(|(_, _, bytes)| (Digest::of(&bytes), bytes))
                .collect()
        })
    }

    /// The farmyard's textures, each by its digest, generated once, the first time they are asked for, or read from
    /// the folder [`GENERATED_TEXTURES`] names, if it keeps them, and the log says how long that took. Each process
    /// begins at a surface of its own, so that those that start together generate different ones first.
    pub fn textures() -> &'static [(Digest, Vec<u8>)] {
        static TEXTURES: OnceLock<Vec<(Digest, Vec<u8>)>> = OnceLock::new();
        TEXTURES.get_or_init(|| {
            let started = std::time::Instant::now();
            let folder = std::env::var_os(GENERATED_TEXTURES).map(PathBuf::from);
            let first = std::process::id() as usize % SURFACES.len();
            let textures: Vec<(Digest, Vec<u8>)> = (0..SURFACES.len())
                .flat_map(|step| {
                    kept(
                        &SURFACES[(first + step) % SURFACES.len()],
                        folder.as_deref(),
                    )
                })
                .collect();
            log::info!(
                "Generated or read the farmyard's {} textures, {} bytes, in {:.0} ms",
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
pub use generated::{GENERATED_TEXTURES, Generated, bundle, textures};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_material_of_a_surface_names_its_textures_in_each_form() {
        let names: Vec<String> = assets().map(|asset| asset.name().to_owned()).collect();
        assert_eq!(names.len(), 24);
        assert_eq!(names[0], "textures/earth-colour.astc.ktx2");
        assert_eq!(names[3], "textures/earth-normal.bc7.ktx2");
        assert_eq!(names[11], "textures/bark-normal.bc7.ktx2");
        assert_eq!(names[23], "textures/moss-normal.bc7.ktx2");
        // Each of its own bytes.
        let mut digests: Vec<Digest> = assets().map(|asset| asset.digest()).collect();
        digests.sort_by_key(|digest| digest.to_string());
        digests.dedup();
        assert_eq!(digests.len(), 24);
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
        }
        // The rest the ground's layers, and all of one size, as a texture array's are.
        let names: Vec<&str> = SURFACES.iter().map(|surface| surface.name).collect();
        assert_eq!(names[3..], crate::ground::LAYERS[1..]);
        assert_eq!(names[0], crate::ground::LAYERS[0]);
        assert!(
            SURFACES
                .iter()
                .all(|surface| surface.size == SURFACES[0].size)
        );
    }

    /// What the server generates of `surface` is exactly what the farmyard names, by digest, and its base colour's mean
    /// and its mean height are as said; kept, as generated, in the folder the test workflow names, for its other
    /// processes to read. Each surface is a test of its own, so that they are generated side by side.
    #[cfg(feature = "side")]
    fn generated_as_named(surface: &Surface) {
        log::set_max_level(log::LevelFilter::Trace);
        let folder = std::env::var_os(GENERATED_TEXTURES).map(std::path::PathBuf::from);
        let _lock = generated::locked(surface, folder.as_deref());
        let (textures, flat, height) = generated::generate(surface);
        generated::keep(folder.as_deref(), &textures);
        let mut found = Vec::new();
        for (map, form, bytes) in textures {
            let asset = surface.asset(map, form).unwrap();
            assert!(bytes.starts_with(&tomori_texture_generator::KTX2));
            assert!(bytes.len() as u64 <= tomori_protocol::ContentKind::Texture.most_bytes());
            found.push(format!("{} {}", asset.name(), Digest::of(&bytes)));
        }
        found.push(format!("{} flat {flat:?} height {height:?}", surface.name));
        let expected: Vec<String> = [Map::Colour, Map::Normal]
            .into_iter()
            .flat_map(|map| {
                FORMS.iter().map(move |form| {
                    let asset = surface.asset(map, form).unwrap();
                    format!("{} {}", asset.name(), asset.digest())
                })
            })
            .chain([format!(
                "{} flat {:?} height {:?}",
                surface.name, surface.flat, surface.height
            )])
            .collect();
        assert_eq!(found, expected, "{found:#?}");
    }

    #[cfg(feature = "side")]
    #[test]
    fn earth_is_generated_as_named() {
        generated_as_named(&SURFACES[0]);
    }

    #[cfg(feature = "side")]
    #[test]
    fn stone_is_generated_as_named() {
        generated_as_named(&SURFACES[1]);
    }

    #[cfg(feature = "side")]
    #[test]
    fn grass_is_generated_as_named() {
        generated_as_named(&SURFACES[3]);
    }

    #[cfg(feature = "side")]
    #[test]
    fn gravel_is_generated_as_named() {
        generated_as_named(&SURFACES[4]);
    }

    #[cfg(feature = "side")]
    #[test]
    fn moss_is_generated_as_named() {
        generated_as_named(&SURFACES[5]);
    }

    #[cfg(feature = "side")]
    #[test]
    fn bark_is_generated_as_named_and_read_by_the_library_once_bundled() {
        generated_as_named(&SURFACES[2]);
        bundle();
        let asset = SURFACES[2].asset(Map::Normal, "astc").unwrap();
        assert!(tomori_assets::Library::shared().bytes(&asset).is_ok());
    }

    /// Kept in a folder, a surface's textures are each written in a file named by its digest, one that is not its
    /// digest's bytes written over, and read back from there.
    #[cfg(feature = "side")]
    #[test]
    fn generated_textures_are_kept_by_digest_and_read_back() {
        let folder =
            std::env::temp_dir().join(format!("tomori-farmyard-kept-{}", std::process::id()));
        let surface = &SURFACES[2];
        let colour = surface.asset(Map::Colour, "astc").unwrap().digest();
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(colour.to_string()), b"not a texture").unwrap();
        let generated = generated::kept(surface, Some(&folder));
        assert_eq!(generated.len(), 4);
        let mut names: Vec<String> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .filter(|name| name != "bark.lock")
            .collect();
        names.sort();
        let mut digests: Vec<String> = generated
            .iter()
            .map(|(digest, _)| digest.to_string())
            .collect();
        digests.sort();
        assert_eq!(names, digests);
        for (digest, bytes) in &generated {
            assert_eq!(
                &std::fs::read(folder.join(digest.to_string())).unwrap(),
                bytes
            );
        }
        assert!(generated.iter().any(|(digest, _)| *digest == colour));
        // Read back, as another process would.
        assert_eq!(generated::kept(surface, Some(&folder)), generated);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
