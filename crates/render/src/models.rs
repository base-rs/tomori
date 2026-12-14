// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The material pipeline: models drawn with wgpu as the render world's materials say. A [`Renderer`] uploads each model
//! once, as a [`GpuModel`], its vertices in streams, and draws a [`Batch`] of its instances in an eye's pass, one draw
//! for every instance of each primitive, skinned on the GPU from each instance's joint matrices, which a storage buffer
//! holds, or placed by its node's matrix, lit by the scenery's [`Lighting`].
//!
//! Each material is drawn by a shader variant, a [`Shader`], which [`Renderer::set_material`] chooses by what its tier
//! samples of it, `tomori_world::Material::features`: the model's own texture, and its layer's base colour and normal
//! map, each from the environment's texture arrays and laid by its own coordinates, a mesh's set, top-down or each
//! face's plane ([`Mode`]), a normal map along a tangent frame from screen-space derivatives; and, where its tier samples
//! none of a texture or it has not arrived, its mean. A layered surface's variant blends up to [`LAYERS`] layers by the
//! mesh's layer weights: in Low each layer's mean by the weights at each vertex, and above it the strongest at each
//! pixel, each read by its own coordinates, meeting by their heights. Every variant a scenery's materials need is
//! compiled as it loads,
//! [`Renderer::compile`], through the device's [`PipelineCache`] where it has one, and every material's parameters are
//! in one storage buffer.
//!
//! Once a frame, [`Renderer::cull`] keeps only the instances of each primitive that the eyes' frustum may see, and a
//! closed primitive, [`Primitive::closed`](tomori_assets::Primitive::closed), is drawn without its back faces; and
//! [`Renderer::light`] lists the few lamps that light each piece, as a render world assigns them, which its pixels then
//! add up, rather than every lamp. See `design/rendering.md` and `docs/proposals/material-model.md`.
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3, Vec4};
use tomori_assets::bounds::{self, Aabb, Extent, Frustum, Tally};
use tomori_assets::{AssetRef, Digest, INFLUENCES, Instance, Library, Model, Texture};
use tomori_world::material::{Coordinates, Features, Input, Surface, TextureInput, Transition};
use tomori_world::{Material, Tier};
use wgpu::util::DeviceExt;

use crate::pipeline_cache::PipelineCache;
use crate::textures::{self, Decoded, Resident};

/// The most lamps a scenery's [`Lighting`] holds.
pub const LAMPS: usize = 64;

/// The most lamps a piece is lit by when [`Renderer::light`] lists its lamps.
pub const PIECE_LAMPS: usize = 8;

/// A piece lit by every lamp, as [`lamps`] packs a list and the shader reads it: every lamp in its mask, more than a
/// list holds.
pub const EVERY_LAMP: [u32; 4] = [u32::MAX; 4];

/// `list`'s lamps, each its index in the lighting's lamps and how much of its light it gives, as the model shader reads
/// them, so that a scenery's own pipelines may light by the same lists: a mask of the lamps, by index, its low and high
/// halves, then how much of its light each gives, a byte each, 255 for all of it, in the mask's order, the first four
/// then the next, and 255 past the last, so that a list none of whose lamps fade has every byte 255, which a pixel
/// tells at once. Of `list`, at most [`PIECE_LAMPS`] are packed, each once, those past [`LAMPS`] and those giving
/// nothing left out. A pixel then adds the light of each lamp in the mask, in the lamps' order, which, as `list` is in
/// the lighting's order, is as it adds every lamp, but for those that reach none of it.
pub fn lamps(list: impl IntoIterator<Item = (u32, f32)>) -> [u32; 4] {
    let mut kept = [(0u32, 0u8); PIECE_LAMPS];
    let mut count = 0;
    let mut mask = 0u64;
    for (lamp, weight) in list.into_iter().take(PIECE_LAMPS) {
        let weight = (weight.clamp(0.0, 1.0) * 255.0).round() as u8;
        if lamp as usize >= LAMPS || weight == 0 || mask & 1 << lamp != 0 {
            continue;
        }
        mask |= 1 << lamp;
        kept[count] = (lamp, weight);
        count += 1;
    }
    // In the mask's order.
    kept[..count].sort_unstable_by_key(|(lamp, _)| *lamp);
    let mut weights = u64::MAX;
    for (at, (_, weight)) in kept[..count].iter().enumerate() {
        weights &= !(0xff << (8 * at)) | u64::from(*weight) << (8 * at);
    }
    [
        mask as u32,
        (mask >> 32) as u32,
        weights as u32,
        (weights >> 32) as u32,
    ]
}

/// A lamp: where it is, how far its light reaches, falling to nothing there, and its colour, as bright as at its
/// centre, linear RGB.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Lamp {
    pub position: Vec3,
    pub reach: f32,
    pub color: Vec3,
}

impl Lamp {
    pub fn new(position: Vec3, reach: f32, color: Vec3) -> Self {
        Self {
            position,
            reach,
            color,
        }
    }
}

/// How a scenery lights its models: an ambient light from the sky above and the ground below, the sun or moon, up to
/// [`LAMPS`] lamps, each piece lit by those [`Renderer::light`] lists for it, or by every one, and haze that fades
/// distant things into its colour. Colours are linear RGB.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct Lighting {
    /// The direction towards the sun or moon.
    pub sun_direction: Vec3,
    pub sun: Vec3,
    pub sky: Vec3,
    pub ground: Vec3,
    pub haze: Vec3,
    /// How thick the haze is: what is `d` metres away fades by `1 - exp(-density d²)`.
    pub haze_density: f32,
    pub lamps: Vec<Lamp>,
}

impl Lighting {
    /// Light from the sun or moon, `sun`, coming from `sun_direction`, and ambient light from the sky above, `sky`, and
    /// the ground below, `ground`, without haze or lamps.
    pub fn new(sun_direction: Vec3, sun: Vec3, sky: Vec3, ground: Vec3) -> Self {
        Self {
            sun_direction,
            sun,
            sky,
            ground,
            ..Self::default()
        }
    }

    /// This light, with haze of `color`, `density` thick.
    pub fn with_haze(mut self, color: Vec3, density: f32) -> Self {
        self.haze = color;
        self.haze_density = density;
        self
    }

    /// This light, with `lamp` too; past [`LAMPS`], lamps are not drawn.
    pub fn with_lamp(mut self, lamp: Lamp) -> Self {
        self.lamps.push(lamp);
        self
    }
}

impl From<&Lighting> for tomori_assets::haze::Haze {
    /// The haze `lighting` lights its models with, which the rest of the scene is hazed by too.
    fn from(lighting: &Lighting) -> Self {
        Self::new(lighting.haze, lighting.haze_density)
    }
}

impl Default for Lighting {
    /// A plain, even light from above, without haze or lamps.
    fn default() -> Self {
        Self {
            sun_direction: Vec3::new(0.3, 0.8, 0.5).normalize(),
            sun: Vec3::splat(0.6),
            sky: Vec3::splat(0.4),
            ground: Vec3::splat(0.2),
            haze: Vec3::ZERO,
            haze_density: 0.0,
            lamps: Vec::new(),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    view_projection: [f32; 16],
    eye: [f32; 4],
    reveal: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LampUniform {
    position: [f32; 4],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LightingUniform {
    sun_direction: [f32; 4],
    sun: [f32; 4],
    sky: [f32; 4],
    ground: [f32; 4],
    haze: [f32; 4],
    lamps: [LampUniform; LAMPS],
    count: [u32; 4],
}

impl From<&Lighting> for LightingUniform {
    fn from(lighting: &Lighting) -> Self {
        let mut lamps = [LampUniform::zeroed(); LAMPS];
        for (slot, lamp) in lamps.iter_mut().zip(&lighting.lamps) {
            *slot = LampUniform {
                position: lamp.position.extend(lamp.reach).to_array(),
                color: lamp.color.extend(1.0).to_array(),
            };
        }
        Self {
            sun_direction: lighting
                .sun_direction
                .normalize_or_zero()
                .extend(0.0)
                .to_array(),
            sun: lighting.sun.extend(0.0).to_array(),
            sky: lighting.sky.extend(0.0).to_array(),
            ground: lighting.ground.extend(0.0).to_array(),
            haze: tomori_assets::haze::Haze::from(lighting).to_array(),
            lamps,
            count: [lighting.lamps.len().min(LAMPS) as u32, 0, 0, 0],
        }
    }
}

/// Which of a layer's textures one is, and so which of the environment's texture arrays holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Map {
    /// A base colour, in sRGB, its alpha its height.
    Color,
    /// A tangent-space normal map, linear, its `x` along `u`, across its texels, and its `y` along `v`, down them.
    Normal,
}

impl Map {
    fn index(self) -> usize {
        match self {
            Map::Color => 0,
            Map::Normal => 1,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Map::Color => "colour",
            Map::Normal => "normal",
        }
    }
}

/// The coordinates a variant reads a texture by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    /// A mesh's own texture coordinate set, the one the material names, as its texture transform changes it.
    Set,
    /// World x and z, as the ground is laid, continuous over faces and chunks.
    TopDown,
    /// Each face's own plane, level across it and down it, so that what is laid on it stands upright; or, on a face
    /// facing nearly straight up or down, along x and z.
    FacePlane,
}

impl Mode {
    /// The mode `coordinates` are drawn by: triplanar coordinates as each face's plane, and solid ones by none, as no
    /// texture is read by them yet.
    fn of(coordinates: Coordinates) -> Option<Self> {
        match coordinates {
            Coordinates::Set { .. } => Some(Mode::Set),
            Coordinates::TopDown => Some(Mode::TopDown),
            Coordinates::FacePlane | Coordinates::Triplanar { .. } => Some(Mode::FacePlane),
            Coordinates::Solid => None,
        }
    }

    /// As the shader's overrides number it, none 0.
    fn number(mode: Option<Self>) -> f64 {
        match mode {
            None => 0.0,
            Some(Mode::Set) => 1.0,
            Some(Mode::TopDown) => 2.0,
            Some(Mode::FacePlane) => 3.0,
        }
    }
}

/// A shader variant of the material pipeline: what its pixels sample, each texture by its coordinates, drawing the rest
/// by its material's factors and its textures' means. A pipeline is a variant with a primitive's vertex streams, its
/// sides and whether it is cut off by the reveal sphere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Shader {
    /// The model's own texture, by its first texture coordinate set, as a glTF's base colour texture.
    pub own: bool,
    /// Its layer's base colour texture.
    pub color: Option<Mode>,
    /// Its layer's normal map.
    pub normal: Option<Mode>,
    /// Whether its normal map is read where its base colour is, by the same coordinates, so that they are found once.
    pub shared: bool,
    /// How many layers of a layered surface it blends by the mesh's layer weights, at most [`LAYERS`]: none for one
    /// layer, drawn as above.
    pub layers: u8,
    /// How many of them each pixel samples, the strongest by their weights: none draws each by its mean, blended at each
    /// vertex, as Low does, and as every tier does until their textures have arrived.
    pub sampled: u8,
    /// Whether its layers meet by their heights, each base colour's alpha, rather than cross-faded by their weights.
    pub heights: bool,
    /// Whether a layer is read by a mesh's texture coordinate set, which a mesh without it reads by each face's plane.
    pub layer_sets: bool,
}

/// The most layers the material pipeline blends: as many as one set of a mesh's layer weights holds, and as many as
/// every tier's budget keeps (`tomori_world::TierBudget::layers`).
pub const LAYERS: usize = 4;

impl Shader {
    /// Whether it reads a mesh's texture coordinate sets, its surface stream.
    fn reads_sets(self) -> bool {
        self.own
            || self.color == Some(Mode::Set)
            || self.normal == Some(Mode::Set)
            || self.layer_sets
    }

    /// Whether it reads a mesh's layer weights, its weights stream: a layered surface's of more than one layer.
    fn reads_weights(self) -> bool {
        self.layers > 1
    }

    /// As it draws a primitive with the texture coordinate sets `sets`, set `n` by bit `n`, its textures read by set
    /// `read`, colour then normal: a set the primitive lacks read by each face's plane instead, the fallback for
    /// geometry without coordinates.
    fn for_sets(self, sets: u8, read: [u8; 2]) -> Self {
        let laid = |mode: Option<Mode>, set: u8| match mode {
            Some(Mode::Set) if sets & (1 << set) == 0 => Some(Mode::FacePlane),
            mode => mode,
        };
        Self {
            color: laid(self.color, read[0]),
            normal: laid(self.normal, read[1]),
            // A layer reads the first two sets alone.
            layer_sets: self.layer_sets && sets & 0b11 != 0,
            ..self
        }
    }

    /// As it draws a primitive that carries layer weights, `weighted`, or not: a layered surface on one that does not is
    /// drawn as its first layer alone, by its mean, as each vertex's weights would be all its.
    fn for_weights(self, weighted: bool) -> Self {
        if weighted || self.layers <= 1 {
            return self;
        }
        Self {
            layers: 1,
            sampled: 0,
            heights: false,
            layer_sets: false,
            ..self
        }
    }
}

/// A pipeline of the material pipeline: its variant, whether it reads the skin stream, whether it draws without back
/// faces, and whether it is cut off by the reveal sphere.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Key {
    shader: Shader,
    skinned: bool,
    closed: bool,
    revealed: bool,
}

/// One layer of a layered material's parameters, as the shader reads them.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct LayerParameters {
    /// Its base colour's factor, linear RGB, and its normal map's scale.
    factor: [f32; 4],
    /// Its base colour where it is not sampled, its factor times its texture's mean, and its mean height.
    reference: [f32; 4],
    /// How its base colour texture is read, as [`read`] says, with the coordinates it is read by, as the shader numbers
    /// them, third in its offset, none where it is not read.
    color: [[f32; 4]; 3],
    /// How its normal map is read, the same.
    normal: [[f32; 4]; 3],
}

impl LayerParameters {
    /// White, half high, reading no texture.
    const PLAIN: Self = Self {
        factor: [1.0; 4],
        reference: [1.0, 1.0, 1.0, 0.5],
        color: UNREAD,
        normal: UNREAD,
    };
}

/// A material's parameters, as the shader reads them from the environment's storage buffer.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct Parameters {
    /// Linear RGBA: its base colour's factor where its texture is sampled, or the factor times the texture's mean.
    base_color: [f32; 4],
    /// Its light, and whether it is cut out below half alpha.
    emissive: [f32; 4],
    /// How its base colour texture is read: its layer, its set, tiles a metre and variation, its set's transform and
    /// offset.
    color: [[f32; 4]; 3],
    /// How its normal map is read, the same, with the map's scale beside its offset.
    normal: [[f32; 4]; 3],
    /// A layered material's: the depth over which its layers meet by their heights.
    layered: [f32; 4],
    /// A layered material's layers, the most prominent first.
    layers: [LayerParameters; LAYERS],
}

/// How a texture input is read, as nothing reads it.
const UNREAD: [[f32; 4]; 3] = [[0.0; 4], [1.0, 0.0, 0.0, 1.0], [0.0; 4]];

impl Parameters {
    /// White, giving off no light, reading no texture.
    const PLAIN: Self = Self {
        base_color: [1.0; 4],
        emissive: [0.0; 4],
        color: UNREAD,
        normal: UNREAD,
        layered: [0.0; 4],
        layers: [LayerParameters::PLAIN; LAYERS],
    };

    /// A model's own material: its base colour, and its emission with whether it is masked.
    fn own(material: &tomori_assets::Material) -> Self {
        Self {
            base_color: material.base_color.to_array(),
            emissive: material
                .emissive
                .extend(f32::from(u8::from(material.masked)))
                .to_array(),
            ..Self::PLAIN
        }
    }
}

/// How `texture`, in its array's layer `layer`, is read: its layer, its set, how many tiles a metre and its variation,
/// a turn of each piece's 1 and a shift of each piece's 2; its set's transform, as a matrix by its columns; and its
/// offset. A set's coordinates are scaled by its transform, and, were a primitive to lack the set, laid on each face's
/// plane at its scale's tiles a metre; the others' by their metres a tile.
fn read<T>(texture: &TextureInput<T>, layer: u32) -> [[f32; 4]; 3] {
    let variation =
        f32::from(u8::from(texture.variation.turn) | u8::from(texture.variation.shift) << 1);
    match texture.coordinates {
        Coordinates::Set { set, transform } => {
            let (sin, cos) = transform.rotation.sin_cos();
            let scale = transform.scale;
            [
                [layer as f32, f32::from(set), scale.x, variation],
                [cos * scale.x, sin * scale.x, -sin * scale.y, cos * scale.y],
                [transform.offset.x, transform.offset.y, 0.0, 0.0],
            ]
        }
        _ => [
            [layer as f32, 0.0, 1.0 / texture.scale.max(1e-3), variation],
            [1.0, 0.0, 0.0, 1.0],
            [0.0; 4],
        ],
    }
}

/// How `input` is read, if `wanted`, by its tier, and its texture has arrived, as `resident` finds it in `map`'s array:
/// by which coordinates, and its layer.
fn sampled<T>(
    input: &TextureInput<T>,
    map: Map,
    wanted: bool,
    resident: &impl Fn(Digest, Map) -> Option<u32>,
) -> Option<(Mode, u32)> {
    let mode = Mode::of(input.coordinates).filter(|_| wanted)?;
    Some((mode, resident(input.texture.digest, map)?))
}

/// The set `input` is read by, if by a set, or the first.
fn set_of<T>(input: &TextureInput<T>) -> u8 {
    match input.coordinates {
        Coordinates::Set { set, .. } => set,
        _ => 0,
    }
}

/// What a material is drawn with in `tier`, its textures' layers found by `resident`: its parameters, the variant that
/// draws it, and the sets its base colour and normal map are read by; or none if the material pipeline does not draw
/// it. A texture its tier does not sample, or that has not arrived, is drawn by its mean times its factor, a base
/// colour's alpha being its height, not its coverage. A layered surface of more than one layer its tier keeps is drawn
/// as [`layered`] says.
fn chosen(
    material: &Material,
    tier: Tier,
    own: bool,
    resident: impl Fn(Digest, Map) -> Option<u32>,
) -> Option<(Parameters, Shader, [u8; 2])> {
    let drawn = crate::materials::model(material)?;
    let features = material.features(tier);
    let maps = features.variant.maps;
    let layer = material.layer();
    let mut parameters = Parameters::own(&drawn);
    let mut shader = Shader {
        own,
        ..Shader::default()
    };
    if let Surface::Layered {
        layers, transition, ..
    } = &material.surface
        && features.variant.layers > 1
    {
        let kept = &layers[..features.variant.layers.min(LAYERS)];
        layered(
            kept,
            *transition,
            &features,
            &resident,
            &mut parameters,
            &mut shader,
        );
        return Some((parameters, shader, [0; 2]));
    }
    let mut sets = [0; 2];
    if let Input::Texture(input) = &layer.base_color {
        match sampled(input, Map::Color, maps.base_color, &resident) {
            Some((mode, layer)) => {
                shader.color = Some(mode);
                parameters.color = read(input, layer);
                sets[0] = set_of(input);
            }
            None => {
                parameters.base_color = (Vec4::from(parameters.base_color)
                    * input.texture.mean.truncate().extend(1.0))
                .to_array();
            }
        }
    }
    if let Input::Texture(input) = &layer.normal
        && let Some((mode, layer)) = sampled(input, Map::Normal, maps.normal, &resident)
    {
        shader.normal = Some(mode);
        parameters.normal = read(input, layer);
        parameters.normal[2][2] = input.factor;
        sets[1] = set_of(input);
    }
    // Read by the same coordinates, of the same set, scale, variation and transform, they are found once.
    let laid_alike = |read: [[f32; 4]; 3]| {
        (
            read[0][1], read[0][2], read[0][3], read[1], read[2][0], read[2][1],
        )
    };
    shader.shared = shader.color.is_some()
        && shader.color == shader.normal
        && laid_alike(parameters.color) == laid_alike(parameters.normal);
    Some((parameters, shader, sets))
}

/// Draw the layers `kept` of a layered surface, meeting as `transition` says, in a tier that samples them as `features`
/// says, their textures' layers found by `resident`, into `parameters` and `shader`: each layer by its base colour's
/// factor and normal map's scale, its mean, its factor times its base colour texture's, and its mean height, the
/// texture's alpha's, or its own; each map its tier samples and has arrived read by its coordinates. Until at least one
/// layer's base colour has arrived, none is sampled, and each is drawn by its mean, blended at each vertex, as in Low.
fn layered(
    kept: &[tomori_world::material::Layer],
    transition: Transition,
    features: &Features,
    resident: &impl Fn(Digest, Map) -> Option<u32>,
    parameters: &mut Parameters,
    shader: &mut Shader,
) {
    let maps = features.variant.maps;
    let sampling = features.variant.sampled > 0;
    parameters.base_color = [1.0, 1.0, 1.0, parameters.base_color[3]];
    parameters.layered[0] = match transition {
        Transition::Height { depth } => depth,
        Transition::Blend => 0.0,
    };
    let mut arrived = false;
    for (layer, out) in kept.iter().zip(&mut parameters.layers) {
        let factor = layer.base_color.factor().truncate();
        out.factor = factor.extend(layer.normal.factor()).to_array();
        out.reference = match &layer.base_color {
            Input::Texture(input) => {
                (factor * input.texture.mean.truncate()).extend(input.texture.mean.w)
            }
            _ => factor.extend(layer.height.factor()),
        }
        .to_array();
        let number = |mode: Mode| Mode::number(Some(mode)) as f32;
        if let Input::Texture(input) = &layer.base_color
            && let Some((mode, index)) =
                sampled(input, Map::Color, maps.base_color && sampling, resident)
        {
            out.color = read(input, index);
            out.color[2][2] = number(mode);
            shader.layer_sets |= mode == Mode::Set;
            arrived = true;
        }
        if let Input::Texture(input) = &layer.normal
            && let Some((mode, index)) =
                sampled(input, Map::Normal, maps.normal && sampling, resident)
        {
            out.normal = read(input, index);
            out.normal[2][2] = number(mode);
            shader.layer_sets |= mode == Mode::Set;
        }
    }
    shader.layers = kept.len() as u8;
    if arrived {
        shader.sampled = features.variant.sampled.min(kept.len()) as u8;
        shader.heights = features.variant.height_transition;
    } else {
        shader.layer_sets = false;
    }
}

/// One piece as its shader reads it: where its node is; where its joint matrices begin, whether it is skinned, a number
/// of its own which turns and shifts what is laid on it, and its material, by its place in the environment's buffer;
/// and its lamps, as [`lamps`] packs them, or every lamp, [`EVERY_LAMP`].
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Placed {
    world: [f32; 16],
    joints: [u32; 4],
    lamps: [u32; 4],
}

/// A number of its own for the piece of instance `instance` drawing primitive `primitive`, the same each time it is
/// placed, which turns and shifts the textures laid on it where its material says.
fn seed(instance: usize, primitive: usize) -> u32 {
    let mut hash =
        (instance as u32).wrapping_mul(0x9e37_79b9) ^ (primitive as u32).wrapping_mul(0x85eb_ca6b);
    hash ^= hash >> 15;
    hash = hash.wrapping_mul(0x2c1b_3c6d);
    hash ^ hash >> 12
}

/// A vertex's shading stream: its normal and its colour.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Shading {
    normal: [f32; 3],
    color: [f32; 4],
}

/// A vertex's skin stream: its joints and their weights.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Skin {
    joints: [u16; INFLUENCES],
    weights: [f32; INFLUENCES],
}

/// The pipelines a primitive is drawn by, by their places among the renderer's: its open triangles, its closed ones
/// without their back faces, and all of it cut off by the reveal sphere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Pipelines {
    open: usize,
    closed: usize,
    revealed: usize,
}

/// A primitive on the GPU, with how far it reaches: where its vertices and its indices begin in its model's buffers,
/// its triangles in closed parts first, its material hiding what is behind them, then the rest; its material; the
/// texture coordinate sets it carries, set `n` by bit `n`, whether it carries layer weights and whether it is skinned;
/// and the pipelines that draw it.
struct GpuPrimitive {
    base: i32,
    first: u32,
    count: u32,
    /// How many of its indices are of triangles in closed parts, which may be drawn without their back faces.
    closed: u32,
    material: Option<usize>,
    extent: Extent,
    sets: u8,
    /// Whether it carries layer weights.
    weighted: bool,
    skinned: bool,
    pipelines: Pipelines,
}

/// How one of a model's materials is drawn, as last set: its parameters, its variant, its texture of its own among
/// what it samples, and the sets its base colour and normal map are read by.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Drawn {
    parameters: Parameters,
    shader: Shader,
    sets: [u8; 2],
}

/// A model on the GPU: every primitive's vertices in one buffer for each stream, position, shading, its texture
/// coordinate sets if it has any, its skin if it has one and its first set of layer weights if it has any, and its indices in another, so that drawing one after
/// another, as the chunks of a scenery's ground are, changes none; its primitives, by mesh; where its materials begin in
/// the environment's buffer, the plain white one first, how each is drawn, and each one's own texture's binding.
pub struct GpuModel {
    positions: wgpu::Buffer,
    shading: wgpu::Buffer,
    sets: Option<wgpu::Buffer>,
    skin: Option<wgpu::Buffer>,
    weights: Option<wgpu::Buffer>,
    indices: wgpu::Buffer,
    primitives: Vec<GpuPrimitive>,
    meshes: Vec<Range<usize>>,
    first_material: u32,
    drawn: Vec<Drawn>,
    owns: Vec<wgpu::BindGroup>,
}

impl GpuModel {
    /// The variant each of its materials is drawn by, as last set.
    pub fn shaders(&self) -> impl ExactSizeIterator<Item = Shader> + '_ {
        self.drawn.iter().map(|drawn| drawn.shader)
    }
}

/// What a batch draws: each primitive with its range of placed instances, and whether the triangles of its closed parts
/// may be drawn without their back faces.
struct Call {
    primitive: usize,
    instances: Range<u32>,
    /// How many of the primitive's indices, first, are of closed parts, drawn without their back faces: none for a
    /// mirrored instance.
    closed: u32,
    /// How many indices the primitive has.
    count: u32,
}

/// One primitive of one instance as placed: where, where in the scene it may be drawn, if that is known, and whether its
/// closed parts may be drawn without their back faces, as they may unless it is mirrored.
struct Piece {
    primitive: usize,
    placed: Placed,
    bounds: Option<Aabb>,
    closed: bool,
}

/// The instances of one model to draw this frame: where each primitive of each is placed, and its joint matrices; and,
/// as last culled, which of them are drawn, and the lamps that light each.
pub struct Batch {
    placed: wgpu::Buffer,
    joints: wgpu::Buffer,
    binding: wgpu::BindGroup,
    calls: Vec<Call>,
    /// Every piece placed, by primitive, those with closed parts drawn without their back faces before the rest of each.
    pieces: Vec<Piece>,
    /// Which pieces the placements' buffer holds now.
    shown: Vec<bool>,
    /// Which pieces a cull would draw, and the placements written, kept between frames so that culling allocates
    /// nothing.
    wanted: Vec<bool>,
    flat: Vec<Placed>,
    /// Where any piece may be drawn, or none if one of them may be drawn anywhere.
    bounds: Option<Aabb>,
    /// Each piece's lamps, as last lit, and as a light would light them, kept so that lighting allocates nothing.
    lamps: Vec<[u32; 4]>,
    next_lamps: Vec<[u32; 4]>,
    /// Whether the lamps changed since the placements were written.
    relit: bool,
}

impl Batch {
    /// The material of each piece placed, by its index in the model `model` it was placed from, or none for the
    /// model's plain white, in the order of [`Self::bounds`], as a render world paints them.
    pub fn materials<'a>(
        &'a self,
        model: &'a GpuModel,
    ) -> impl ExactSizeIterator<Item = Option<usize>> + 'a {
        self.pieces
            .iter()
            .map(|piece| model.primitives[piece.primitive].material)
    }

    /// Where each piece placed, each primitive of each instance, may be drawn in the scene, or none for anywhere, in the
    /// order [`Renderer::show`] takes which are seen in, as a render world culls them.
    pub fn bounds(&self) -> impl ExactSizeIterator<Item = Option<Aabb>> + '_ {
        self.pieces.iter().map(|piece| piece.bounds)
    }

    /// What it draws in each eye as last placed or culled: its pieces drawn and culled, its draws and their triangles.
    pub fn tally(&self) -> Tally {
        let drawn = self.shown.iter().filter(|shown| **shown).count();
        Tally {
            drawn,
            culled: self.pieces.len() - drawn,
            draws: self
                .calls
                .iter()
                .map(|call| usize::from(call.closed > 0) + usize::from(call.closed < call.count))
                .sum(),
            triangles: self
                .calls
                .iter()
                .map(|call| call.instances.len() * call.count as usize / 3)
                .sum(),
        }
    }
}

/// An environment's textures of one map, one to a layer, all of one format, size and number of levels: those of the
/// first to arrive.
struct Array {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    /// How many layers are filled, of as many as the environment's materials name.
    filled: u32,
}

/// A layer of one of the environment's texture arrays, which a texture was loaded into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Layer {
    map: Map,
    index: u32,
}

/// The textures an environment's materials name, each a layer of its map's array, loaded as they arrive.
struct Textures {
    resident: Resident<Layer>,
    arrays: Arrays,
}

/// The environment's texture arrays: which map each texture expected is, and each map's array once its first texture
/// has arrived.
struct Arrays {
    maps: Vec<(Digest, Map)>,
    arrays: [Option<Array>; 2],
}

impl Arrays {
    /// How many textures of `map` are expected.
    fn expected(&self, map: Map) -> u32 {
        self.maps.iter().filter(|(_, of)| *of == map).count() as u32
    }

    /// Load `decoded`, the texture `asset` names, into its map's array, made for it if it is the first of its map, of
    /// as many layers as are expected, at most as many as the device's arrays hold; or why not: it is not of the
    /// format, size and levels of the others of its map, or its map's array is full.
    fn load(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        asset: &AssetRef,
        decoded: &Decoded,
    ) -> Result<Layer, textures::Error> {
        // Every texture loaded was expected, each of its map.
        let map = self
            .maps
            .iter()
            .find(|(digest, _)| *digest == asset.digest())
            .map_or(Map::Color, |(_, map)| *map);
        let layers = self
            .expected(map)
            .clamp(1, device.limits().max_texture_array_layers);
        let array = self.arrays[map.index()].get_or_insert_with(|| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("Environment textures"),
                size: wgpu::Extent3d {
                    width: decoded.width,
                    height: decoded.height,
                    depth_or_array_layers: layers,
                },
                mip_level_count: decoded.levels.len() as u32,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: decoded.format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            Array {
                view: texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..Default::default()
                }),
                texture,
                filled: 0,
            }
        });
        let size = array.texture.size();
        if (
            array.texture.format(),
            size.width,
            size.height,
            array.texture.mip_level_count(),
        ) != (
            decoded.format,
            decoded.width,
            decoded.height,
            decoded.levels.len() as u32,
        ) {
            return Err(textures::Error::Unsupported(format!(
                "it is not of the format, size and levels of the environment's other {} textures",
                map.name()
            )));
        }
        if array.filled == size.depth_or_array_layers {
            return Err(textures::Error::Unsupported(format!(
                "the environment's {} textures fill the {} layers of their array",
                map.name(),
                size.depth_or_array_layers
            )));
        }
        let index = array.filled;
        array.filled += 1;
        for (level, bytes) in decoded.levels.iter().enumerate() {
            let size = size.mip_level_size(level as u32, wgpu::TextureDimension::D2);
            let (row, rows) = textures::layout(decoded.format, size.width, size.height);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &array.texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: index,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(rows),
                },
                wgpu::Extent3d {
                    depth_or_array_layers: 1,
                    ..size.physical_size(decoded.format)
                },
            );
        }
        log::info!("{}", loaded(asset, decoded, Layer { map, index }));
        Ok(Layer { map, index })
    }
}

/// What the log says of `decoded`, the texture `asset` names, as it is uploaded into `layer`: as a texture of its own
/// says it, its format, size, levels and bytes, so that a headset's log shows ASTC reaching its GPU, and where it went.
fn loaded(asset: &AssetRef, decoded: &Decoded, layer: Layer) -> String {
    format!(
        "{}, texture {} into layer {} of the environment's {} textures",
        textures::uploaded(decoded),
        asset.path(),
        layer.index,
        layer.map.name()
    )
}

/// Draws models in an eye's pass, into targets of the format and sample count it was made for, with a 32-bit float
/// depth buffer, each material by the variant its tier samples of it, every material's parameters in one buffer, the
/// environment's, beside its texture arrays.
pub struct Renderer {
    format: wgpu::TextureFormat,
    samples: u32,
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    /// Every pipeline compiled, and where each key's is among them.
    pipelines: Vec<wgpu::RenderPipeline>,
    keys: HashMap<Key, usize>,
    cache: Option<Arc<PipelineCache>>,
    /// Whether closed primitives are drawn without their back faces, as they are unless a comparison turns it off.
    back_faces_culled: bool,
    environment_layout: wgpu::BindGroupLayout,
    own_layout: wgpu::BindGroupLayout,
    placed_layout: wgpu::BindGroupLayout,
    cameras: [wgpu::Buffer; 2],
    lighting: wgpu::Buffer,
    frames: [wgpu::BindGroup; 2],
    sampler: wgpu::Sampler,
    /// The environment's textures' sampler: filtered within and between levels, without anisotropy, which the headset's
    /// GPU pays for in reads and which shows little on calm surfaces seen at a glancing angle.
    surface_sampler: wgpu::Sampler,
    white: wgpu::TextureView,
    /// What each map's array is until its first texture arrives: a white texel, and a normal facing straight out.
    placeholders: [wgpu::TextureView; 2],
    /// Every material's parameters, as last written, and the buffer the shader reads them from.
    parameters: Vec<Parameters>,
    materials: wgpu::Buffer,
    environment: wgpu::BindGroup,
    textures: Textures,
    reveal: Option<(Vec3, f32)>,
}

fn entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
    ty: wgpu::BindingType,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count: None,
    }
}

fn uniform() -> wgpu::BindingType {
    wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    }
}

fn storage() -> wgpu::BindingType {
    wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Storage { read_only: true },
        has_dynamic_offset: false,
        min_binding_size: None,
    }
}

fn texture(dimension: wgpu::TextureViewDimension) -> wgpu::BindingType {
    wgpu::BindingType::Texture {
        sample_type: wgpu::TextureSampleType::Float { filterable: true },
        view_dimension: dimension,
        multisampled: false,
    }
}

const SAMPLER: wgpu::BindingType = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);

/// The vertex streams' layouts, at their slots: position, shading, texture coordinate sets, skin and layer weights.
const POSITION: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: size_of::<[f32; 3]>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![0 => Float32x3],
};
const SHADING: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: size_of::<Shading>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![1 => Float32x3, 2 => Float32x4],
};
const SETS: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: size_of::<[[f32; 2]; 4]>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4],
};
const WEIGHTS: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: size_of::<[u8; 4]>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![9 => Unorm8x4],
};
const SKIN: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: size_of::<Skin>() as u64,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &wgpu::vertex_attr_array![
        5 => Uint16x4, 6 => Uint16x4, 7 => Float32x4, 8 => Float32x4
    ],
};

/// The vertex shader's entry point for each set of streams a pipeline reads, by whether it is skinned, then whether it
/// reads layer weights, then whether it reads texture coordinate sets.
const VERTEX: [&str; 8] = [
    "model_vertex",
    "surface_model_vertex",
    "layered_model_vertex",
    "layered_surface_model_vertex",
    "skinned_model_vertex",
    "skinned_surface_model_vertex",
    "skinned_layered_model_vertex",
    "skinned_layered_surface_model_vertex",
];

/// How many materials the environment's buffer holds before it grows.
const MATERIALS: usize = 64;

impl Renderer {
    /// A renderer for targets of `format` with `samples` samples a pixel.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let frame_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Model frame layout"),
            entries: &[entry(0, both, uniform()), entry(1, fragment, uniform())],
        });
        let environment_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Model environment layout"),
                entries: &[
                    entry(0, both, storage()),
                    entry(1, fragment, texture(wgpu::TextureViewDimension::D2Array)),
                    entry(2, fragment, texture(wgpu::TextureViewDimension::D2Array)),
                    entry(3, fragment, SAMPLER),
                ],
            });
        let placed_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Model placement layout"),
            entries: &[
                entry(0, wgpu::ShaderStages::VERTEX, storage()),
                entry(1, wgpu::ShaderStages::VERTEX, storage()),
            ],
        });
        let own_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Model own texture layout"),
            entries: &[
                entry(0, fragment, texture(wgpu::TextureViewDimension::D2)),
                entry(1, fragment, SAMPLER),
            ],
        });
        let cameras = std::array::from_fn(|_| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Model eye camera"),
                size: size_of::<CameraUniform>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let lighting = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Model lighting"),
            contents: bytemuck::bytes_of(&LightingUniform::from(&Lighting::default())),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let frames = std::array::from_fn(|eye: usize| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Model frame"),
                layout: &frame_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: cameras[eye].as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: lighting.as_entire_binding(),
                    },
                ],
            })
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("model.wgsl"),
            source: wgpu::ShaderSource::Wgsl(
                tomori_assets::haze::shader(include_str!("model.wgsl")).into(),
            ),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Model pipeline layout"),
            bind_group_layouts: &[
                Some(&frame_layout),
                Some(&environment_layout),
                Some(&placed_layout),
                Some(&own_layout),
            ],
            immediate_size: 0,
        });
        let white = upload_texture(device, queue, &Texture::new(1, 1, vec![255; 4]));
        let placeholder = |format, texel: [u8; 4]| {
            device
                .create_texture_with_data(
                    queue,
                    &wgpu::TextureDescriptor {
                        label: Some("Environment textures placeholder"),
                        size: wgpu::Extent3d {
                            width: 1,
                            height: 1,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    },
                    wgpu::util::TextureDataOrder::LayerMajor,
                    &texel,
                )
                .create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..Default::default()
                })
        };
        let placeholders = [
            placeholder(wgpu::TextureFormat::Rgba8UnormSrgb, [255; 4]),
            placeholder(wgpu::TextureFormat::Rgba8Unorm, [128, 128, 255, 255]),
        ];
        let materials = Self::material_buffer(device, MATERIALS);
        let surface_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Model surface sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let textures = Textures {
            resident: Resident::new([]),
            arrays: Arrays {
                maps: Vec::new(),
                arrays: [None, None],
            },
        };
        let environment = Self::bind_environment(
            device,
            &environment_layout,
            &materials,
            &textures,
            &placeholders,
            &surface_sampler,
        );
        Self {
            format,
            samples,
            shader,
            layout,
            pipelines: Vec::new(),
            keys: HashMap::new(),
            cache: crate::pipeline_cache::kept(device),
            back_faces_culled: true,
            environment_layout,
            own_layout,
            placed_layout,
            cameras,
            lighting,
            frames,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("Model sampler"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            surface_sampler,
            white,
            placeholders,
            parameters: Vec::new(),
            materials,
            environment,
            textures,
            reveal: None,
        }
    }

    /// A buffer for `count` materials' parameters.
    fn material_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Model materials"),
            size: (count * size_of::<Parameters>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    /// The environment's binding: its materials, its texture arrays, each a placeholder until its first texture
    /// arrives, and their sampler.
    fn bind_environment(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        materials: &wgpu::Buffer,
        textures: &Textures,
        placeholders: &[wgpu::TextureView; 2],
        sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        let array = |map: Map| {
            textures.arrays.arrays[map.index()]
                .as_ref()
                .map_or(&placeholders[map.index()], |array| &array.view)
        };
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Model environment"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: materials.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(array(Map::Color)),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(array(Map::Normal)),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        })
    }

    fn rebind_environment(&mut self, device: &wgpu::Device) {
        self.environment = Self::bind_environment(
            device,
            &self.environment_layout,
            &self.materials,
            &self.textures,
            &self.placeholders,
            &self.surface_sampler,
        );
    }

    /// Compile its pipelines through `cache`, from the next compiled, and keep the cache's file as each scenery's
    /// variants are compiled; or through none.
    pub fn set_pipeline_cache(&mut self, cache: Option<Arc<PipelineCache>>) {
        self.cache = cache;
    }

    /// How many pipelines it has compiled, each a variant with a primitive's streams and sides.
    pub fn compiled(&self) -> usize {
        self.pipelines.len()
    }

    /// The pipeline of `key`, compiled if it is not yet, by its place among its pipelines.
    fn pipeline(&mut self, device: &wgpu::Device, key: Key) -> usize {
        if let Some(index) = self.keys.get(&key) {
            return *index;
        }
        let Key {
            shader,
            skinned,
            closed,
            revealed,
        } = key;
        let (sets, weights) = (shader.reads_sets(), shader.reads_weights());
        let vertex =
            VERTEX[usize::from(skinned) * 4 + usize::from(weights) * 2 + usize::from(sets)];
        let constants = [
            ("own_texture", f64::from(u8::from(shader.own))),
            ("color_coordinates", Mode::number(shader.color)),
            ("normal_coordinates", Mode::number(shader.normal)),
            ("shared_coordinates", f64::from(u8::from(shader.shared))),
            ("layer_count", f64::from(shader.layers)),
            ("layers_sampled", f64::from(shader.sampled)),
            ("height_blend", f64::from(u8::from(shader.heights))),
            ("layer_sets", f64::from(u8::from(shader.layer_sets))),
        ];
        let compilation_options = wgpu::PipelineCompilationOptions {
            constants: &constants,
            ..Default::default()
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Model pipeline"),
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some(vertex),
                compilation_options: compilation_options.clone(),
                buffers: &[
                    Some(POSITION),
                    Some(SHADING),
                    sets.then_some(SETS),
                    skinned.then_some(SKIN),
                    weights.then_some(WEIGHTS),
                ],
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some(if revealed {
                    "revealed_model_fragment"
                } else {
                    "model_fragment"
                }),
                compilation_options,
                targets: &[Some(wgpu::ColorTargetState {
                    format: self.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: closed.then_some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: self.samples,
                ..Default::default()
            },
            multiview_mask: None,
            cache: self.cache.as_deref().map(PipelineCache::cache),
        });
        self.pipelines.push(pipeline);
        self.keys.insert(key, self.pipelines.len() - 1);
        self.pipelines.len() - 1
    }

    /// The pipelines `primitive` is drawn by with its material drawn by `drawn`.
    fn pipelines(
        &mut self,
        device: &wgpu::Device,
        primitive: &GpuPrimitive,
        drawn: &Drawn,
    ) -> Pipelines {
        let shader = drawn
            .shader
            .for_sets(primitive.sets, drawn.sets)
            .for_weights(primitive.weighted);
        let mut key = Key {
            shader,
            skinned: primitive.skinned,
            closed: false,
            revealed: false,
        };
        let open = self.pipeline(device, key);
        // Only what has closed parts is drawn without back faces.
        key.closed = primitive.closed > 0;
        let closed = self.pipeline(device, key);
        key.closed = false;
        key.revealed = true;
        Pipelines {
            open,
            closed,
            revealed: self.pipeline(device, key),
        }
    }

    /// Write materials' parameters from `first` on into the environment's buffer, growing it, and binding it again, if
    /// they no longer fit.
    fn write_parameters(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, first: usize) {
        let bytes = (self.parameters.len() * size_of::<Parameters>()) as u64;
        if bytes > self.materials.size() {
            self.materials =
                Self::material_buffer(device, self.parameters.len().next_power_of_two());
            self.rebind_environment(device);
            queue.write_buffer(&self.materials, 0, bytemuck::cast_slice(&self.parameters));
        } else {
            queue.write_buffer(
                &self.materials,
                (first * size_of::<Parameters>()) as u64,
                bytemuck::cast_slice(&self.parameters[first..]),
            );
        }
    }

    /// Expect `textures`, each of a map, named by the environment's materials, and load each, at most one a frame, as it
    /// arrives, [`Self::poll_textures`], into its map's array.
    pub fn expect_textures(&mut self, textures: impl IntoIterator<Item = (Map, AssetRef)>) {
        let (maps, assets): (Vec<_>, Vec<_>) = textures
            .into_iter()
            .map(|(map, asset)| ((asset.digest(), map), asset))
            .unzip();
        self.textures.arrays.maps = maps;
        self.textures.resident = Resident::new(assets);
    }

    /// Once a frame: look in `library` for the first texture due of those expected, and load it, saying whether it
    /// loaded one, after which each material that names it is drawn with it, from its next [`Self::set_material`].
    pub fn poll_textures(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        library: &Library,
    ) -> bool {
        let Textures { resident, arrays } = &mut self.textures;
        let made = arrays.arrays.each_ref().map(Option::is_some);
        let loaded = resident.poll_with(device.features(), library, |asset, decoded| {
            arrays.load(device, queue, asset, &decoded)
        });
        if arrays.arrays.each_ref().map(Option::is_some) != made {
            self.rebind_environment(device);
        }
        loaded
    }

    /// Whether each texture expected is loaded or refused, so that none is looked for again.
    pub fn textures_settled(&self) -> bool {
        self.textures.resident.settled()
    }

    /// The layer of its map's array that the texture `digest` names was loaded into, if it was.
    fn resident(&self, digest: Digest, map: Map) -> Option<u32> {
        self.textures
            .resident
            .get(digest)
            .filter(|layer| layer.map == map)
            .map(|layer| layer.index)
    }

    /// Compile every pipeline `model` needs to draw its materials as `materials` describe them, by the model's
    /// index, in `tier`, both once their textures have arrived and before, as an environment loads, so that none is
    /// compiled as it is first drawn; and keep the pipeline cache's file. It says how many it compiled.
    pub fn compile(
        &mut self,
        device: &wgpu::Device,
        model: &GpuModel,
        materials: &[Material],
        tier: Tier,
    ) -> usize {
        let before = self.pipelines.len();
        for primitive in &model.primitives {
            let Some(index) = primitive.material else {
                continue;
            };
            let own = model.drawn[index].shader.own;
            let Some(material) = materials.get(index) else {
                continue;
            };
            for arrived in [true, false] {
                if let Some((parameters, shader, sets)) =
                    chosen(material, tier, own, |_, _| arrived.then_some(0))
                {
                    self.pipelines(
                        device,
                        primitive,
                        &Drawn {
                            parameters,
                            shader,
                            sets,
                        },
                    );
                }
            }
        }
        let compiled = self.pipelines.len() - before;
        if compiled > 0
            && let Some(cache) = &self.cache
        {
            cache.save();
        }
        compiled
    }

    /// Draw `model`'s material `index` as `material` says it in `tier`, from the next pass: its first layer's base
    /// colour and emission, its cut-out, and the textures its tier samples, each by its coordinates, of those that have
    /// arrived, its texture of its own still the model's; writing nothing, and saying so, `false`, if it is drawn so
    /// already, the material pipeline does not draw it, or the model has no such material. A variant not compiled as
    /// the environment loaded is compiled now, and the log says so.
    pub fn set_material(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        model: &mut GpuModel,
        index: usize,
        material: &Material,
        tier: Tier,
    ) -> bool {
        let Some(own) = model.drawn.get(index).map(|drawn| drawn.shader.own) else {
            return false;
        };
        let Some((parameters, shader, sets)) = chosen(material, tier, own, |digest, map| {
            self.resident(digest, map)
        }) else {
            return false;
        };
        let drawn = Drawn {
            parameters,
            shader,
            sets,
        };
        if model.drawn[index] == drawn {
            return false;
        }
        model.drawn[index] = drawn;
        let at = model.first_material as usize + 1 + index;
        self.parameters[at] = parameters;
        queue.write_buffer(
            &self.materials,
            (at * size_of::<Parameters>()) as u64,
            bytemuck::bytes_of(&parameters),
        );
        let compiled = self.pipelines.len();
        for primitive in model
            .primitives
            .iter_mut()
            .filter(|primitive| primitive.material == Some(index))
        {
            primitive.pipelines = self.pipelines(device, primitive, &drawn);
        }
        if self.pipelines.len() > compiled {
            log::info!(
                "Compiled {} model pipelines for {shader:?} as it was first drawn, not as its environment loaded",
                self.pipelines.len() - compiled
            );
        }
        true
    }

    /// A texture's binding of its own, with its sampler.
    fn own(&self, device: &wgpu::Device, texture: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Model own texture"),
            layout: &self.own_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(texture),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }

    /// Upload `model`, once, to draw any number of its instances, its materials as it says them, compiling the
    /// pipelines that draw them so.
    pub fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        model: &Model,
    ) -> GpuModel {
        let textures: Vec<_> = model
            .textures
            .iter()
            .map(|texture| upload_texture(device, queue, texture))
            .collect();
        let first_material = self.parameters.len();
        self.parameters.push(Parameters::PLAIN);
        let mut owns = vec![self.own(device, &self.white)];
        let mut drawn = Vec::new();
        for material in &model.materials {
            let parameters = Parameters::own(material);
            self.parameters.push(parameters);
            owns.push(
                self.own(
                    device,
                    material
                        .texture
                        .map_or(&self.white, |texture| &textures[texture]),
                ),
            );
            drawn.push(Drawn {
                parameters,
                shader: Shader {
                    own: material.texture.is_some(),
                    ..Shader::default()
                },
                sets: [0; 2],
            });
        }
        self.write_parameters(device, queue, first_material);
        let mut primitives = Vec::new();
        let mut positions: Vec<[f32; 3]> = Vec::new();
        let mut shading: Vec<Shading> = Vec::new();
        let mut sets: Vec<[[f32; 2]; 4]> = Vec::new();
        let mut skin: Vec<Skin> = Vec::new();
        let mut weights: Vec<[u8; 4]> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        let meshes = model
            .meshes
            .iter()
            .map(|mesh| {
                let start = primitives.len();
                for primitive in &mesh.primitives {
                    let count = primitive.positions.len();
                    positions.extend(
                        primitive
                            .positions
                            .iter()
                            .map(|position| position.to_array()),
                    );
                    shading.extend((0..count).map(|index| {
                        Shading {
                            normal: primitive
                                .normals
                                .get(index)
                                .copied()
                                .unwrap_or(Vec3::ZERO)
                                .to_array(),
                            color: primitive
                                .colors
                                .get(index)
                                .copied()
                                .unwrap_or(Vec4::ONE)
                                .to_array(),
                        }
                    }));
                    sets.extend((0..count).map(|index| {
                        std::array::from_fn(|set| {
                            primitive
                                .texture_coordinate_set(set)
                                .get(index)
                                .copied()
                                .unwrap_or(Vec2::ZERO)
                                .to_array()
                        })
                    }));
                    skin.extend((0..count).map(|index| Skin {
                        joints: primitive.joints.get(index).copied().unwrap_or_default(),
                        weights: primitive.weights.get(index).copied().unwrap_or_default(),
                    }));
                    // Without weights, all of each vertex's on its first layer.
                    let layered = primitive
                        .layer_weights
                        .first()
                        .map_or(&[][..], Vec::as_slice);
                    weights.extend((0..count).map(|index| {
                        layered
                            .get(index)
                            .copied()
                            .unwrap_or(Vec4::X)
                            .to_array()
                            .map(|weight| (weight.clamp(0.0, 1.0) * 255.0).round() as u8)
                    }));
                    // The triangles of its closed parts first, if its material hides what is behind them.
                    let closed = if bounds::opaque(model, primitive.material) {
                        primitive.closed_triangles()
                    } else {
                        vec![false; primitive.indices.len() / 3]
                    };
                    let (inside, outside): (Vec<_>, Vec<_>) = primitive
                        .indices
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .zip(&closed)
                        .partition(|(_, closed)| **closed);
                    primitives.push(GpuPrimitive {
                        extent: Extent::of(primitive),
                        closed: inside.len() as u32 * 3,
                        base: (positions.len() - count) as i32,
                        first: indices.len() as u32,
                        count: primitive.indices.len() as u32,
                        material: primitive.material,
                        sets: (0..tomori_assets::TEXTURE_COORDINATE_SETS)
                            .filter(|set| !primitive.texture_coordinate_set(*set).is_empty())
                            .fold(0, |sets, set| sets | 1 << set),
                        weighted: primitive
                            .layer_weights
                            .first()
                            .is_some_and(|weights| !weights.is_empty()),
                        skinned: !primitive.joints.is_empty(),
                        pipelines: Pipelines::default(),
                    });
                    indices.extend(
                        inside
                            .iter()
                            .chain(&outside)
                            .flat_map(|(triangle, _)| triangle.iter().copied()),
                    );
                }
                start..primitives.len()
            })
            .collect();
        let plain = Drawn {
            parameters: Parameters::PLAIN,
            shader: Shader::default(),
            sets: [0; 2],
        };
        for primitive in &mut primitives {
            let drawn = primitive
                .material
                .map_or(&plain, |material| &drawn[material]);
            primitive.pipelines = self.pipelines(device, primitive, drawn);
        }
        let any_sets = primitives.iter().any(|primitive| primitive.sets != 0)
            || drawn.iter().any(|drawn| drawn.shader.own);
        let skinned = primitives.iter().any(|primitive| primitive.skinned);
        let weighted = primitives.iter().any(|primitive| primitive.weighted);
        let buffer = |label, contents: &[u8], usage| {
            // Never empty, as a buffer bound must not be.
            let mut bytes = contents.to_vec();
            bytes.resize(bytes.len().max(4), 0);
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: &bytes,
                usage,
            })
        };
        let vertices = wgpu::BufferUsages::VERTEX;
        GpuModel {
            positions: buffer(
                "Model positions",
                bytemuck::cast_slice(&positions),
                vertices,
            ),
            shading: buffer("Model shading", bytemuck::cast_slice(&shading), vertices),
            sets: any_sets.then(|| {
                buffer(
                    "Model texture coordinates",
                    bytemuck::cast_slice(&sets),
                    vertices,
                )
            }),
            skin: skinned.then(|| buffer("Model skin", bytemuck::cast_slice(&skin), vertices)),
            weights: weighted.then(|| {
                buffer(
                    "Model layer weights",
                    bytemuck::cast_slice(&weights),
                    vertices,
                )
            }),
            indices: buffer(
                "Model indices",
                bytemuck::cast_slice(&indices),
                wgpu::BufferUsages::INDEX,
            ),
            primitives,
            meshes,
            first_material: first_material as u32,
            drawn,
            owns,
        }
    }

    /// A batch to draw instances with.
    pub fn batch(&self, device: &wgpu::Device) -> Batch {
        self.sized_batch(device, 1, 1)
    }

    fn sized_batch(&self, device: &wgpu::Device, placed: usize, joints: usize) -> Batch {
        let buffer = |label, bytes: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let placed = buffer("Model placements", placed * size_of::<Placed>());
        let joints = buffer("Model joints", joints * size_of::<[f32; 16]>());
        let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Model placements"),
            layout: &self.placed_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: placed.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: joints.as_entire_binding(),
                },
            ],
        });
        Batch {
            placed,
            joints,
            binding,
            calls: Vec::new(),
            pieces: Vec::new(),
            shown: Vec::new(),
            wanted: Vec::new(),
            flat: Vec::new(),
            bounds: Some(Aabb::EMPTY),
            lamps: Vec::new(),
            next_lamps: Vec::new(),
            relit: false,
        }
    }

    /// Place `instances`, each of `model`, in `batch`, to be drawn as they are now, each lit by every lamp until
    /// [`Self::light`] lists its lamps, growing its buffers if need be.
    ///
    /// # Panics
    ///
    /// If an instance is not of the model `model` was uploaded from.
    pub fn place(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        model: &GpuModel,
        batch: &mut Batch,
        instances: &[Instance],
    ) {
        // Each primitive's pieces, the closed apart from the rest, so that each draws with its own pipeline.
        let mut pieces: Vec<[Vec<Piece>; 2]> = (0..model.primitives.len())
            .map(|_| [Vec::new(), Vec::new()])
            .collect();
        let mut joints: Vec<[f32; 16]> = Vec::new();
        for (number, instance) in instances.iter().enumerate() {
            for draw in instance.draws() {
                let first = joints.len() as u32;
                let skinned = draw.joints.as_ref().map_or(0, |matrices| {
                    joints.extend(matrices.iter().map(Mat4::to_cols_array));
                    1
                });
                let mirrored = bounds::mirrored(&draw);
                for primitive in model.meshes[draw.mesh].clone() {
                    let gpu = &model.primitives[primitive];
                    let closed = gpu.closed > 0 && !mirrored;
                    pieces[primitive][usize::from(!closed)].push(Piece {
                        primitive,
                        placed: Placed {
                            world: draw.world.to_cols_array(),
                            joints: [
                                first,
                                skinned,
                                seed(number, primitive),
                                model.first_material
                                    + gpu.material.map_or(0, |material| 1 + material as u32),
                            ],
                            lamps: EVERY_LAMP,
                        },
                        bounds: gpu.extent.placed(&draw),
                        closed,
                    });
                }
            }
        }
        let pieces: Vec<Piece> = pieces.into_iter().flatten().flatten().collect();
        let placed_bytes = (pieces.len().max(1) * size_of::<Placed>()) as u64;
        let joint_bytes = (joints.len().max(1) * size_of::<[f32; 16]>()) as u64;
        if placed_bytes > batch.placed.size() || joint_bytes > batch.joints.size() {
            *batch = self.sized_batch(
                device,
                pieces.len().next_power_of_two(),
                joints.len().max(1).next_power_of_two(),
            );
        }
        queue.write_buffer(&batch.joints, 0, bytemuck::cast_slice(&joints));
        batch.bounds = pieces.iter().try_fold(Aabb::EMPTY, |bounds, piece| {
            Some(bounds.union(piece.bounds?))
        });
        batch.pieces = pieces;
        batch.wanted.clear();
        batch.wanted.resize(batch.pieces.len(), true);
        batch.lamps.clear();
        batch.lamps.resize(batch.pieces.len(), EVERY_LAMP);
        self.write(queue, model, batch);
    }

    /// Light each piece of `batch` by the lamps of the lighting `lamps` lists for it, each by its index and how much of
    /// its light it gives, as [`lamps`] packs them, in the order [`Batch::bounds`] says the pieces, as a render world
    /// lights them, from the next [`Self::cull`] or [`Self::show`]; or each by every lamp, should `lamps` not list as
    /// many as it placed. Lighting as before writes nothing.
    pub fn light<L>(&self, batch: &mut Batch, lamps: impl IntoIterator<Item = L>)
    where
        L: IntoIterator<Item = (u32, f32)>,
    {
        let Batch {
            pieces,
            lamps: lit,
            next_lamps,
            relit,
            ..
        } = batch;
        next_lamps.clear();
        next_lamps.extend(lamps.into_iter().take(pieces.len() + 1).map(self::lamps));
        if next_lamps.len() != pieces.len() {
            next_lamps.clear();
            next_lamps.resize(pieces.len(), EVERY_LAMP);
        }
        if next_lamps != lit {
            std::mem::swap(lit, next_lamps);
            *relit = true;
        }
    }

    /// Write the pieces of `batch` that it wants drawn into its placements' buffer, each primitive's together, with their
    /// lamps, and draw those.
    fn write(&self, queue: &wgpu::Queue, model: &GpuModel, batch: &mut Batch) {
        let Batch {
            calls,
            flat,
            pieces,
            wanted,
            shown,
            lamps,
            relit,
            ..
        } = batch;
        calls.clear();
        flat.clear();
        for ((piece, _), lamps) in pieces
            .iter()
            .zip(wanted.iter())
            .zip(lamps.iter())
            .filter(|((_, wanted), _)| **wanted)
        {
            let at = flat.len() as u32;
            flat.push(Placed {
                lamps: *lamps,
                ..piece.placed
            });
            match calls.last_mut() {
                Some(call)
                    if call.primitive == piece.primitive && (call.closed > 0) == piece.closed =>
                {
                    call.instances.end = at + 1;
                }
                _ => {
                    let primitive = &model.primitives[piece.primitive];
                    calls.push(Call {
                        primitive: piece.primitive,
                        instances: at..at + 1,
                        closed: if piece.closed { primitive.closed } else { 0 },
                        count: primitive.count,
                    });
                }
            }
        }
        if !flat.is_empty() {
            queue.write_buffer(&batch.placed, 0, bytemuck::cast_slice(flat));
        }
        shown.clone_from(wanted);
        *relit = false;
    }

    /// Draw only the instances of `batch`'s primitives that `frustum` may see, from the next pass, writing their
    /// placements only when which are seen changes; with none, every one. What it then draws in each eye is its
    /// [`Batch::tally`].
    pub fn cull(
        &self,
        queue: &wgpu::Queue,
        model: &GpuModel,
        batch: &mut Batch,
        frustum: Option<&Frustum>,
    ) -> Tally {
        let Batch {
            pieces,
            wanted,
            bounds,
            ..
        } = batch;
        wanted.clear();
        match frustum {
            // Nothing of it is in view at all.
            Some(frustum) if bounds.is_some_and(|bounds| !frustum.sees(&bounds)) => {
                wanted.resize(pieces.len(), false);
            }
            Some(frustum) => wanted.extend(
                pieces
                    .iter()
                    .map(|piece| piece.bounds.is_none_or(|bounds| frustum.sees(&bounds))),
            ),
            None => wanted.resize(pieces.len(), true),
        }
        self.redraw(queue, model, batch)
    }

    /// Draw only the pieces of `batch` that `seen` says, as a render world culled what [`Batch::bounds`] said of them,
    /// from the next pass, writing their placements only when which are seen changes; or every one, should `seen` not
    /// say of as many as it placed. What it then draws in each eye is its [`Batch::tally`].
    pub fn show(
        &self,
        queue: &wgpu::Queue,
        model: &GpuModel,
        batch: &mut Batch,
        seen: &[bool],
    ) -> Tally {
        batch.wanted.clear();
        if seen.len() == batch.pieces.len() {
            batch.wanted.extend_from_slice(seen);
        } else {
            batch.wanted.resize(batch.pieces.len(), true);
        }
        self.redraw(queue, model, batch)
    }

    /// Write `batch`'s placements again if it wants other pieces drawn than it does, or they are lit by other lamps, and
    /// say what it then draws.
    fn redraw(&self, queue: &wgpu::Queue, model: &GpuModel, batch: &mut Batch) -> Tally {
        if batch.wanted != batch.shown || batch.relit {
            self.write(queue, model, batch);
        }
        batch.tally()
    }

    /// Draw closed primitives without their back faces, as by default, or with them, `false`, to compare.
    pub fn set_back_faces_culled(&mut self, culled: bool) {
        self.back_faces_culled = culled;
    }

    /// Light every model as `lighting` says, from the next pass.
    pub fn set_lighting(&self, queue: &wgpu::Queue, lighting: &Lighting) {
        queue.write_buffer(
            &self.lighting,
            0,
            bytemuck::bytes_of(&LightingUniform::from(lighting)),
        );
    }

    /// Draw models only inside a sphere, `(centre, radius)` in the scene, as a scenery grows out of a point, or
    /// everywhere, with `None`; applied by the next [`Self::prepare`].
    pub fn set_reveal(&mut self, reveal: Option<(Vec3, f32)>) {
        self.reveal = reveal.filter(|(centre, radius)| centre.is_finite() && radius.is_finite());
    }

    /// Before eye `eye`'s pass: its view and projection, and where the eye is.
    pub fn prepare(&self, queue: &wgpu::Queue, eye: usize, view_projection: Mat4, position: Vec3) {
        let camera = CameraUniform {
            view_projection: view_projection.to_cols_array(),
            eye: position.extend(1.0).to_array(),
            reveal: match self.reveal {
                Some((centre, radius)) => centre.extend(radius.max(0.0)).to_array(),
                None => [0.0, 0.0, 0.0, -1.0],
            },
        };
        queue.write_buffer(&self.cameras[eye], 0, bytemuck::bytes_of(&camera));
    }

    /// In eye `eye`'s pass: draw `batch`'s instances of `model`, each primitive by its material's variant.
    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        eye: usize,
        model: &GpuModel,
        batch: &Batch,
    ) {
        if batch.calls.is_empty() {
            return;
        }
        pass.set_bind_group(0, &self.frames[eye], &[]);
        pass.set_bind_group(1, &self.environment, &[]);
        pass.set_bind_group(2, &batch.binding, &[]);
        pass.set_vertex_buffer(0, model.positions.slice(..));
        pass.set_vertex_buffer(1, model.shading.slice(..));
        if let Some(sets) = &model.sets {
            pass.set_vertex_buffer(2, sets.slice(..));
        }
        if let Some(skin) = &model.skin {
            pass.set_vertex_buffer(3, skin.slice(..));
        }
        if let Some(weights) = &model.weights {
            pass.set_vertex_buffer(4, weights.slice(..));
        }
        pass.set_index_buffer(model.indices.slice(..), wgpu::IndexFormat::Uint32);
        // Cut off by the reveal sphere, a closed part is open: what is inside it shows.
        let culled = self.back_faces_culled && self.reveal.is_none();
        // Each pipeline and own texture bound only as it changes, which they do not between the chunks of a primitive.
        let mut bound = (None, None);
        let mut draw = |pass: &mut wgpu::RenderPass<'_>,
                        call: &Call,
                        indices: Range<u32>,
                        pipeline: fn(&Pipelines) -> usize| {
            let primitive = &model.primitives[call.primitive];
            let pipeline = pipeline(&primitive.pipelines);
            if bound.0 != Some(pipeline) {
                pass.set_pipeline(&self.pipelines[pipeline]);
                bound.0 = Some(pipeline);
            }
            let own = primitive.material.map_or(0, |material| 1 + material);
            if bound.1 != Some(own) {
                pass.set_bind_group(3, &model.owns[own], &[]);
                bound.1 = Some(own);
            }
            pass.draw_indexed(
                primitive.first + indices.start..primitive.first + indices.end,
                primitive.base,
                call.instances.clone(),
            );
        };
        // The closed parts without their back faces, then the rest with them.
        let closed = |call: &Call| if culled { call.closed } else { 0 };
        for call in batch.calls.iter().filter(|call| closed(call) > 0) {
            draw(pass, call, 0..closed(call), |pipelines| pipelines.closed);
        }
        let open: fn(&Pipelines) -> usize = if self.reveal.is_some() {
            |pipelines| pipelines.revealed
        } else {
            |pipelines| pipelines.open
        };
        for call in batch.calls.iter().filter(|call| closed(call) < call.count) {
            draw(pass, call, closed(call)..call.count, open);
        }
    }
}

/// `texture`'s mipmaps, from its own size down to one texel, each averaging up to four texels of the last in linear
/// light, so that a distant model does not shimmer.
fn mipmaps(texture: &Texture) -> Vec<(u32, u32, Vec<u8>)> {
    let to_linear = |value: u8| (f32::from(value) / 255.0).powf(2.2);
    let mut levels = vec![(texture.width, texture.height, texture.pixels.clone())];
    let mut level: Vec<f32> = texture
        .pixels
        .iter()
        .enumerate()
        .map(|(index, value)| {
            if index % 4 == 3 {
                f32::from(*value) / 255.0
            } else {
                to_linear(*value)
            }
        })
        .collect();
    let (mut width, mut height) = (texture.width as usize, texture.height as usize);
    while width > 1 || height > 1 {
        let (next_width, next_height) = ((width / 2).max(1), (height / 2).max(1));
        let mut next = vec![0.0; next_width * next_height * 4];
        for y in 0..next_height {
            for x in 0..next_width {
                for channel in 0..4 {
                    let mut sum = 0.0;
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let sx = (x * 2 + dx).min(width - 1);
                        let sy = (y * 2 + dy).min(height - 1);
                        sum += level[(sy * width + sx) * 4 + channel];
                    }
                    next[(y * next_width + x) * 4 + channel] = sum / 4.0;
                }
            }
        }
        let bytes = next
            .iter()
            .enumerate()
            .map(|(index, value)| {
                let value = if index % 4 == 3 {
                    *value
                } else {
                    value.powf(1.0 / 2.2)
                };
                (value * 255.0).round() as u8
            })
            .collect();
        levels.push((next_width as u32, next_height as u32, bytes));
        level = next;
        (width, height) = (next_width, next_height);
    }
    levels
}

fn upload_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    texture: &Texture,
) -> wgpu::TextureView {
    let levels = mipmaps(texture);
    let gpu = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Model texture"),
        size: wgpu::Extent3d {
            width: texture.width,
            height: texture.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (level, (width, height, pixels)) in levels.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &gpu,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(*height),
            },
            wgpu::Extent3d {
                width: *width,
                height: *height,
                depth_or_array_layers: 1,
            },
        );
    }
    gpu.create_view(&Default::default())
}

#[cfg(test)]
mod tests;
