// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! A material reduced to what a tier samples and computes: the key of the shader variant that draws it, and how many
//! texture reads a pixel of it costs. See `docs/proposals/material-model.md`, section 2.
use super::{Alpha, Channel, Coordinates, Function, Input, Layer, Material, Shading, Surface};
use super::{Transition, WeightSource};
use crate::Tier;

/// Which of a layer's parts a variant samples from textures; the rest are drawn by their factors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Maps {
    pub base_color: bool,
    pub normal: bool,
    pub occlusion_roughness_metalness: bool,
    pub emissive: bool,
    /// A height texture of its own, rather than the base colour's alpha.
    pub height: bool,
}

/// Which coordinates a variant reads its textures by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modes {
    /// The mesh's sets, set `n` by bit `n`: the unique texture's is set 1.
    pub sets: u8,
    pub top_down: bool,
    pub face_plane: bool,
    pub triplanar: bool,
    pub solid: bool,
}

impl Modes {
    fn insert(&mut self, coordinates: Coordinates) {
        match coordinates {
            Coordinates::Set { set, .. } => self.sets |= 1 << set.min(7),
            Coordinates::TopDown => self.top_down = true,
            Coordinates::FacePlane => self.face_plane = true,
            Coordinates::Triplanar { .. } => self.triplanar = true,
            Coordinates::Solid => self.solid = true,
        }
    }
}

/// Which procedural functions a variant computes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Functions {
    pub ripples: bool,
    pub wetness: bool,
    pub noise: bool,
}

impl Functions {
    fn insert(&mut self, function: Function) {
        match function {
            Function::Ripples => self.ripples = true,
            Function::Wetness => self.wetness = true,
            Function::Noise => self.noise = true,
        }
    }
}

/// Where a variant's layer weights come from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Weights {
    pub vertex: bool,
    pub unique: bool,
    pub rules: bool,
}

/// The key of a shader variant: everything about a material, in a tier, that changes the shader or its bindings.
/// Materials of one variant differ only in what the material buffer and the textures bound hold. The mesh's vertex
/// streams and the pass complete a pipeline's key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Variant {
    /// The shading model drawn, which is not always the one declared: Low draws [`Shading::PhysicallyBased`] as
    /// [`Shading::Stylised`].
    pub shading: Shading,
    pub alpha: Alpha,
    pub hazed: bool,
    pub lamps: bool,
    /// How many layers it keeps, at most the tier's budget.
    pub layers: usize,
    /// How many of them each pixel samples, the strongest: none where each layer is drawn by its factors and its
    /// textures' means, blended by the weights at each vertex, as in Low.
    pub sampled: usize,
    pub maps: Maps,
    pub modes: Modes,
    /// Where its weights come from, for more than one layer.
    pub weights: Weights,
    /// Whether layers meet by their heights.
    pub height_transition: bool,
    /// Whether tiles are blended stochastically, three reads for one.
    pub stochastic: bool,
    /// How many of its unique textures it reads.
    pub unique: usize,
    pub procedural: Functions,
}

/// Write `label` and the names in `names` that are set, separated by commas, if any are.
fn named<const N: usize>(
    formatter: &mut std::fmt::Formatter<'_>,
    label: &str,
    names: [(bool, &str); N],
) -> std::fmt::Result {
    let mut set = names.iter().filter(|(on, _)| *on).map(|(_, name)| *name);
    if let Some(first) = set.next() {
        write!(formatter, "; {label} {first}")?;
        for name in set {
            write!(formatter, ", {name}")?;
        }
    }
    Ok(())
}

/// Briefly, as the census lists it: its shading model, alpha and flags, its layers, and only what it samples, reads by
/// and computes.
impl std::fmt::Display for Variant {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:?}, {:?}", self.shading, self.alpha)?;
        if self.hazed {
            write!(formatter, ", hazed")?;
        }
        if self.lamps {
            write!(formatter, ", lamps")?;
        }
        write!(
            formatter,
            "; {} layers, {} sampled",
            self.layers, self.sampled
        )?;
        let maps = &self.maps;
        named(
            formatter,
            "maps",
            [
                (maps.base_color, "base colour"),
                (maps.normal, "normal"),
                (
                    maps.occlusion_roughness_metalness,
                    "occlusion roughness metalness",
                ),
                (maps.emissive, "emissive"),
                (maps.height, "height"),
            ],
        )?;
        let modes = &self.modes;
        let set = |set: u8| modes.sets & (1 << set) != 0;
        named(
            formatter,
            "by",
            [
                (set(0), "set 0"),
                (set(1), "set 1"),
                (set(2), "set 2"),
                (set(3), "set 3"),
                (modes.sets >> 4 != 0, "a later set"),
                (modes.top_down, "top-down"),
                (modes.face_plane, "face plane"),
                (modes.triplanar, "triplanar"),
                (modes.solid, "solid"),
            ],
        )?;
        let weights = &self.weights;
        named(
            formatter,
            "weighed by",
            [
                (weights.vertex, "vertex"),
                (weights.unique, "unique"),
                (weights.rules, "rules"),
            ],
        )?;
        named(
            formatter,
            "with",
            [
                (self.height_transition, "height transitions"),
                (self.stochastic, "stochastic tiling"),
                (self.unique > 0, "a unique texture"),
            ],
        )?;
        if self.unique > 0 {
            write!(formatter, " of {} reads", self.unique)?;
        }
        let procedural = &self.procedural;
        named(
            formatter,
            "computing",
            [
                (procedural.ripples, "ripples"),
                (procedural.wetness, "wetness"),
                (procedural.noise, "noise"),
            ],
        )
    }
}

/// A material as a tier draws it: its variant, and how many texture reads a pixel of it costs at most; and how many of
/// its faintest layers the tier dropped, past its budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Features {
    pub variant: Variant,
    pub reads: usize,
    pub dropped: usize,
}

/// A part of a layer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Map {
    BaseColor,
    Normal,
    OcclusionRoughnessMetalness,
    Emissive,
    Height,
}

impl Map {
    /// Whether `tier` samples this part where it is a texture: none in Low, which draws each texture's mean; base colour,
    /// normal, and occlusion, roughness and metalness in High; all in Ultra.
    fn sampled(self, tier: Tier) -> bool {
        match tier {
            Tier::Low => false,
            Tier::High => matches!(
                self,
                Map::BaseColor | Map::Normal | Map::OcclusionRoughnessMetalness
            ),
            Tier::Ultra => true,
        }
    }

    fn insert(self, maps: &mut Maps) {
        match self {
            Map::BaseColor => maps.base_color = true,
            Map::Normal => maps.normal = true,
            Map::OcclusionRoughnessMetalness => maps.occlusion_roughness_metalness = true,
            Map::Emissive => maps.emissive = true,
            Map::Height => maps.height = true,
        }
    }
}

/// Record in `variant` what `tier` samples or computes of `input`, the part `map` of a layer, and say how many reads it
/// costs: none for a constant or a function, one for a texture, three by triplanar coordinates or stochastic tiling in
/// Ultra, nine by both.
fn input<T>(variant: &mut Variant, tier: Tier, map: Map, input: &Input<T>) -> usize {
    match input {
        Input::Constant(_) => 0,
        Input::Procedural { function, .. } => {
            if tier >= function.tier() {
                variant.procedural.insert(*function);
            }
            0
        }
        Input::Texture(texture) => {
            if !map.sampled(tier) {
                return 0;
            }
            map.insert(&mut variant.maps);
            let coordinates = match texture.coordinates {
                Coordinates::Triplanar { .. } if tier < Tier::Ultra => Coordinates::FacePlane,
                coordinates => coordinates,
            };
            variant.modes.insert(coordinates);
            let mut reads = match coordinates {
                Coordinates::Triplanar { .. } => 3,
                _ => 1,
            };
            if texture.variation.stochastic && tier == Tier::Ultra {
                variant.stochastic = true;
                reads *= 3;
            }
            reads
        }
    }
}

/// Record in `variant` what `tier` samples of `layer`, and say how many reads a pixel of it costs. Its height is free
/// where it is its base colour texture's alpha.
fn layer(variant: &mut Variant, tier: Tier, layer: &Layer) -> usize {
    let height_in_alpha = matches!(
        (layer.base_color.read(), layer.height.read()),
        (Some(base_color), Some(height)) if base_color.texture.digest == height.texture.digest
    );
    input(variant, tier, Map::BaseColor, &layer.base_color)
        + input(variant, tier, Map::Normal, &layer.normal)
        + input(
            variant,
            tier,
            Map::OcclusionRoughnessMetalness,
            &layer.occlusion_roughness_metalness,
        )
        + input(variant, tier, Map::Emissive, &layer.emissive)
        + if height_in_alpha {
            0
        } else {
            input(variant, tier, Map::Height, &layer.height)
        }
}

/// Record in `weights` where `source` weighs layers from in `tier`: Low weighs by the vertices and rules alone, at each
/// vertex, reading no unique weights.
fn weights(weights: &mut Weights, tier: Tier, source: &WeightSource) {
    match source {
        WeightSource::Vertex => weights.vertex = true,
        WeightSource::Unique => weights.unique |= tier != Tier::Low,
        WeightSource::Rule(_) => weights.rules = true,
        WeightSource::Product(sources) => {
            for source in sources {
                self::weights(weights, tier, source);
            }
        }
    }
}

/// The reads of the `count` costliest of `layers` in `tier`, without allocating: a layer counts if fewer than `count`
/// come before it, the costlier first, then the earlier.
fn costliest(tier: Tier, layers: &[Layer], count: usize) -> usize {
    let cost = |layer: &Layer| self::layer(&mut Variant::default(), tier, layer);
    layers
        .iter()
        .enumerate()
        .map(|(index, this)| {
            let own = cost(this);
            let ahead = layers
                .iter()
                .enumerate()
                .filter(|(other, layer)| {
                    let theirs = cost(layer);
                    theirs > own || (theirs == own && *other < index)
                })
                .count();
            if ahead < count { own } else { 0 }
        })
        .sum()
}

impl Material {
    /// What `tier` samples and computes of this material, as `docs/proposals/material-model.md` tabulates it: the first
    /// of its layers within the tier's budget, the faintest past it dropped; Low drawing each layer by its factors and
    /// its textures' means, blended at each vertex, reading its unique texture's macro colour and occlusion alone, and
    /// [`Shading::PhysicallyBased`] as [`Shading::Stylised`]; High sampling base colour, normal, and occlusion,
    /// roughness and metalness, of the two strongest layers at each pixel, triplanar coordinates as each face's plane,
    /// and cheap functions; Ultra sampling everything of every layer kept. It allocates nothing.
    pub fn features(&self, tier: Tier) -> Features {
        let budget = tier.budget();
        let layers = self.surface.layers();
        let kept = &layers[..layers.len().min(budget.layers)];
        let mut variant = Variant {
            shading: match self.shading {
                Shading::PhysicallyBased if tier == Tier::Low => Shading::Stylised,
                shading => shading,
            },
            alpha: self.alpha,
            hazed: self.hazed,
            lamps: self.lamps,
            layers: kept.len(),
            ..Variant::default()
        };
        let reads: usize = kept
            .iter()
            .map(|kept| layer(&mut variant, tier, kept))
            .sum();
        // Low reads no layer's textures, so samples none.
        variant.sampled = match tier {
            _ if reads == 0 => 0,
            Tier::High => kept.len().min(2),
            _ => kept.len(),
        };
        if let Surface::Layered {
            weights: source,
            transition,
            ..
        } = &self.surface
            && kept.len() > 1
        {
            weights(&mut variant.weights, tier, source);
            variant.height_transition =
                tier != Tier::Low && matches!(transition, Transition::Height { .. });
        }
        if let Some(unique) = &self.unique {
            variant.unique = unique
                .textures
                .iter()
                .filter(|channels| {
                    channels.iter().any(|channel| match tier {
                        Tier::Low => matches!(
                            channel,
                            Channel::MacroRed
                                | Channel::MacroGreen
                                | Channel::MacroBlue
                                | Channel::Occlusion
                        ),
                        _ => *channel != Channel::Unused,
                    })
                })
                .count();
            if variant.unique > 0 {
                variant.modes.sets |= 1 << 1;
            }
        }
        Features {
            reads: costliest(tier, kept, variant.sampled) + variant.unique,
            dropped: layers.len() - kept.len(),
            variant,
        }
    }
}

#[cfg(test)]
mod tests;
