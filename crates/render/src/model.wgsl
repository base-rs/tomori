// The material pipeline: models drawn as their materials say. Each instance's meshes are skinned on the GPU from its
// joint matrices or placed by its node's matrix, and lit by the scenery's light: a sky and ground ambient, the sun or
// moon, and the few lamps listed for each piece, or every lamp, with haze. A variant samples what its overrides say: the
// model's own texture, and its material's base colour and normal map from the environment's texture arrays, each laid
// by its coordinates, a mesh's set, top-down or each face's plane; what it does not sample is drawn by its material's
// factors and its textures' means, which its parameters hold.

// What a variant samples: the model's own texture, by its first texture coordinate set; and its material's base colour
// and normal map, each by the coordinates numbered below, or by none, 0.
override own_texture: bool = false;
override color_coordinates: u32 = 0u;
override normal_coordinates: u32 = 0u;

// A mesh's texture coordinate set, the one the material names.
const BY_SET: u32 = 1u;
// World x and z.
const TOP_DOWN: u32 = 2u;
// Each face's own plane.
const FACE_PLANE: u32 = 3u;

struct Camera {
    view_projection: mat4x4<f32>,
    // Where the eye is, for haze.
    eye: vec4<f32>,
    // The centre and radius of the sphere the scenery is drawn inside while it grows; a negative radius fills the world.
    reveal: vec4<f32>,
}

struct Lamp {
    // Where it is, and how far it reaches.
    position: vec4<f32>,
    // Its colour, as bright as it is at its centre.
    color: vec4<f32>,
}

struct Lighting {
    // The unit direction towards the sun or moon.
    sun_direction: vec4<f32>,
    sun: vec4<f32>,
    sky: vec4<f32>,
    ground: vec4<f32>,
    // The haze's colour, and its density in its fourth component.
    haze: vec4<f32>,
    lamps: array<Lamp, 64>,
    // How many lamps there are.
    count: vec4<u32>,
}

// How much of a lamp's light it gives a piece: the `index`th byte of its weights, 255 for all of it.
fn weight(lamps: vec4<u32>, index: u32) -> f32 {
    let word = select(lamps.z, lamps.w, index >= 4u);
    let byte = (word >> (8u * (index % 4u))) & 0xffu;
    return select(f32(byte) / 255.0, 1.0, byte == 255u);
}

// A material's parameters, in the environment's storage buffer.
struct Material {
    // Linear RGBA: its base colour's factor where its texture is sampled, or the factor times the texture's mean.
    base_color: vec4<f32>,
    // Its light, and whether it is cut out below half alpha in its fourth component.
    emissive: vec4<f32>,
    // How its base colour texture is read: its layer in the array, the mesh's set it is read by, how many tiles a
    // metre otherwise, and its variation, 1 turning each piece's and 2 shifting it.
    color: vec4<f32>,
    // The set's transform, a 2×2 matrix by its columns, and its offset.
    color_transform: vec4<f32>,
    color_offset: vec4<f32>,
    // How its normal map is read, the same, with the map's scale third in its offset.
    normal: vec4<f32>,
    normal_transform: vec4<f32>,
    normal_offset: vec4<f32>,
}

// One instance of one primitive: where its node is; where its joint matrices begin, whether it is skinned, a number of
// its own, which turns and shifts what is laid on it, and its material; and its lamps.
struct Placed {
    world: mat4x4<f32>,
    // The first joint matrix, whether the primitive is skinned, its number and its material.
    joints: vec4<u32>,
    // A mask of the lamps that light it, low then high, and how much of its light each gives, a byte each in the mask's
    // order, 255 for all of it and past the last; or every lamp in the mask for every lamp.
    lamps: vec4<u32>,
}

@group(0) @binding(0) var<uniform> camera: Camera;
@group(0) @binding(1) var<uniform> lighting: Lighting;
@group(1) @binding(0) var<storage, read> materials: array<Material>;
@group(1) @binding(1) var colors: texture_2d_array<f32>;
@group(1) @binding(2) var normals: texture_2d_array<f32>;
@group(1) @binding(3) var surface_sampler: sampler;
@group(2) @binding(0) var<storage, read> placed: array<Placed>;
@group(2) @binding(1) var<storage, read> joints: array<mat4x4<f32>>;
@group(3) @binding(0) var own: texture_2d<f32>;
@group(3) @binding(1) var own_sampler: sampler;

struct Shaded {
    @builtin(position) position: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    // The mesh's texture coordinate sets, two to each.
    @location(3) sets_low: vec4<f32>,
    @location(4) sets_high: vec4<f32>,
    // The piece's lamps, as it is placed.
    @location(5) @interpolate(flat) lamps: vec4<u32>,
    // Its material, and its number.
    @location(6) @interpolate(flat) piece: vec2<u32>,
}

// A vertex at `position`, facing `normal`, of `color`, with texture coordinate sets `low` and `high`, of the piece
// `instance`, placed by `transform`.
fn placed_vertex(
    position: vec3<f32>,
    normal: vec3<f32>,
    color: vec4<f32>,
    low: vec4<f32>,
    high: vec4<f32>,
    transform: mat4x4<f32>,
    instance: u32,
) -> Shaded {
    let world = transform * vec4<f32>(position, 1.0);
    var out: Shaded;
    out.position = camera.view_projection * world;
    out.world = world.xyz;
    out.normal = (transform * vec4<f32>(normal, 0.0)).xyz;
    out.color = color;
    out.sets_low = low;
    out.sets_high = high;
    out.lamps = placed[instance].lamps;
    out.piece = placed[instance].joints.wz;
    return out;
}

// Where piece `instance` places a vertex bound to its joints `joints_0` and `joints_1` by `weights_0` and `weights_1`:
// skinned, if it is, or by its node's matrix.
fn skinned(
    instance: u32,
    joints_0: vec4<u32>,
    joints_1: vec4<u32>,
    weights_0: vec4<f32>,
    weights_1: vec4<f32>,
) -> mat4x4<f32> {
    let one = placed[instance];
    var transform = one.world;
    if one.joints.y != 0u {
        let base = one.joints.x;
        transform = joints[base + joints_0.x] * weights_0.x
            + joints[base + joints_0.y] * weights_0.y
            + joints[base + joints_0.z] * weights_0.z
            + joints[base + joints_0.w] * weights_0.w
            + joints[base + joints_1.x] * weights_1.x
            + joints[base + joints_1.y] * weights_1.y
            + joints[base + joints_1.z] * weights_1.z
            + joints[base + joints_1.w] * weights_1.w;
    }
    return transform;
}

@vertex
fn model_vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @builtin(instance_index) instance: u32,
) -> Shaded {
    return placed_vertex(position, normal, color, vec4<f32>(0.0), vec4<f32>(0.0), placed[instance].world, instance);
}

@vertex
fn surface_model_vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) sets_low: vec4<f32>,
    @location(4) sets_high: vec4<f32>,
    @builtin(instance_index) instance: u32,
) -> Shaded {
    return placed_vertex(position, normal, color, sets_low, sets_high, placed[instance].world, instance);
}

@vertex
fn skinned_model_vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(5) joints_0: vec4<u32>,
    @location(6) joints_1: vec4<u32>,
    @location(7) weights_0: vec4<f32>,
    @location(8) weights_1: vec4<f32>,
    @builtin(instance_index) instance: u32,
) -> Shaded {
    let transform = skinned(instance, joints_0, joints_1, weights_0, weights_1);
    return placed_vertex(position, normal, color, vec4<f32>(0.0), vec4<f32>(0.0), transform, instance);
}

@vertex
fn skinned_surface_model_vertex(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) sets_low: vec4<f32>,
    @location(4) sets_high: vec4<f32>,
    @location(5) joints_0: vec4<u32>,
    @location(6) joints_1: vec4<u32>,
    @location(7) weights_0: vec4<f32>,
    @location(8) weights_1: vec4<f32>,
    @builtin(instance_index) instance: u32,
) -> Shaded {
    let transform = skinned(instance, joints_0, joints_1, weights_0, weights_1);
    return placed_vertex(position, normal, color, sets_low, sets_high, transform, instance);
}

// The light the `index`th lamp gives a point at `world` facing `normal`, as much of it as `weight` says, read from the
// uniform where it is used rather than given whole.
fn lamp_light(index: u32, weight: f32, world: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let position = lighting.lamps[index].position;
    let offset = position.xyz - world;
    let distance = length(offset);
    let reach = max(position.w, 0.001);
    let falloff = clamp(1.0 - distance / reach, 0.0, 1.0);
    let towards = offset / max(distance, 0.0001);
    return lighting.lamps[index].color.rgb * weight * falloff * falloff * (0.35 + 0.65 * max(dot(normal, towards), 0.0));
}

// A number from 0 up to 1 from `seed`, and from it, salted, another.
fn unit(seed: u32, salt: u32) -> f32 {
    var hash = seed ^ (salt * 0x9e3779b9u);
    hash ^= hash >> 16u;
    hash *= 0x7feb352du;
    hash ^= hash >> 15u;
    return f32(hash >> 8u) / 16777216.0;
}

// The texture coordinates of set `index` of the two `low` and `high` hold.
fn of_set(index: f32, low: vec4<f32>, high: vec4<f32>) -> vec2<f32> {
    let number = u32(index);
    let pair = select(low, high, number >= 2u);
    return select(pair.xy, pair.zw, (number & 1u) == 1u);
}

// Where a texture lies at a point: its coordinates, and how they change a pixel across and down the screen.
struct Laid {
    uv: vec2<f32>,
    dx: vec2<f32>,
    dy: vec2<f32>,
}

// Where a texture read by coordinates `mode`, as `read`, `transform` and `offset` say, lies at `world`, whose position
// changes by `dx` and `dy` a pixel across and down the screen, on a face of normal `face`, with the mesh's set it may
// be read by and its changes, `mesh`, `mesh_dx` and `mesh_dy`, turned and shifted by the piece's number, `seed`, where its
// variation says. A set's coordinates are changed by its transform; world x and z, or the face's plane, level across it
// and down it, are scaled to its tiles a metre; on a face facing nearly straight up or down, x and down it, so that a
// flat face is laid as top-down.
fn laid(
    mode: u32,
    read: vec4<f32>,
    transform: vec4<f32>,
    offset: vec2<f32>,
    seed: u32,
    world: vec3<f32>,
    dx: vec3<f32>,
    dy: vec3<f32>,
    face: vec3<f32>,
    mesh: vec2<f32>,
    mesh_dx: vec2<f32>,
    mesh_dy: vec2<f32>,
) -> Laid {
    var out: Laid;
    if mode == BY_SET {
        let matrix = mat2x2<f32>(transform.xy, transform.zw);
        out.uv = matrix * mesh + offset;
        out.dx = matrix * mesh_dx;
        out.dy = matrix * mesh_dy;
    } else {
        var across = vec3<f32>(1.0, 0.0, 0.0);
        var down = vec3<f32>(0.0, 0.0, 1.0);
        if mode == FACE_PLANE {
            let level = cross(vec3<f32>(0.0, 1.0, 0.0), face);
            across = select(across - face * face.x, level, dot(level, level) > 0.0625);
            across = normalize(across);
            down = cross(across, face);
        }
        out.uv = vec2<f32>(dot(world, across), dot(world, down)) * read.z;
        out.dx = vec2<f32>(dot(dx, across), dot(dx, down)) * read.z;
        out.dy = vec2<f32>(dot(dy, across), dot(dy, down)) * read.z;
    }
    let variation = u32(read.w);
    if (variation & 1u) != 0u {
        let angle = unit(seed, 1u) * 6.2831853;
        let turn = mat2x2<f32>(cos(angle), sin(angle), -sin(angle), cos(angle));
        out.uv = turn * out.uv;
        out.dx = turn * out.dx;
        out.dy = turn * out.dy;
    }
    if (variation & 2u) != 0u {
        out.uv += vec2<f32>(unit(seed, 2u), unit(seed, 3u));
    }
    return out;
}

// `normal` bent by a normal map's `texel`, tangent-space, its `x` along `u` and its `y` along `v`, its lean scaled by
// `scale`, on a face whose position changes by `dx` and `dy` a pixel across and down the screen and whose texture
// coordinates by `uv_dx` and `uv_dy`: along the directions `u` and `v` grow on it, its cotangent frame, from those
// derivatives alone, exact within a flat face, so that no tangents are needed.
fn bent(
    normal: vec3<f32>,
    dx: vec3<f32>,
    dy: vec3<f32>,
    uv_dx: vec2<f32>,
    uv_dy: vec2<f32>,
    texel: vec3<f32>,
    scale: f32,
) -> vec3<f32> {
    let across = cross(dy, normal);
    let down = cross(normal, dx);
    // Which way round the screen's axes lie on the face.
    let side = select(-1.0, 1.0, dot(dx, across) >= 0.0);
    let tangent = (across * uv_dx.x + down * uv_dy.x) * side;
    let bitangent = (across * uv_dx.y + down * uv_dy.y) * side;
    let most = max(dot(tangent, tangent), dot(bitangent, bitangent));
    if most <= 0.0 {
        return normal;
    }
    let lean = (texel.xy * 2.0 - 1.0) * scale;
    return normalize((tangent * lean.x + bitangent * lean.y) * inverseSqrt(most) + normal * (texel.z * 2.0 - 1.0));
}

fn shade(in: Shaded, facing: bool) -> vec4<f32> {
    // Derivatives first, in uniform control flow: a mesh without normals is lit by each triangle's own, from how its
    // position changes across the screen, and textures are laid by them.
    let dx = dpdx(in.world);
    let dy = dpdy(in.world);
    let flat = cross(dx, dy);
    let low_dx = dpdx(in.sets_low);
    let low_dy = dpdy(in.sets_low);
    let high_dx = dpdx(in.sets_high);
    let high_dy = dpdy(in.sets_high);
    let index = in.piece.x;
    var surface = materials[index].base_color * in.color;
    if own_texture {
        surface = surface * textureSample(own, own_sampler, in.sets_low.xy);
    }
    if materials[index].emissive.w > 0.0 && surface.a < 0.5 {
        discard;
    }
    // A normal faces the eye on whichever side of a two-sided surface is seen.
    var normal = in.normal;
    if dot(normal, normal) < 0.25 {
        normal = select(-flat, flat, dot(flat, camera.eye.xyz - in.world) >= 0.0);
    } else if !facing {
        normal = -normal;
    }
    normal = normalize(normal);
    // The face's own plane, on the side it is seen from.
    let face = select(-flat, flat, dot(flat, normal) >= 0.0) * inverseSqrt(max(dot(flat, flat), 1e-30));
    if color_coordinates != 0u {
        let read = materials[index].color;
        let laid = laid(
            color_coordinates,
            read,
            materials[index].color_transform,
            materials[index].color_offset.xy,
            in.piece.y,
            in.world,
            dx,
            dy,
            face,
            of_set(read.y, in.sets_low, in.sets_high),
            of_set(read.y, low_dx, high_dx),
            of_set(read.y, low_dy, high_dy),
        );
        let texel = textureSampleGrad(colors, surface_sampler, laid.uv, i32(read.x), laid.dx, laid.dy);
        surface = vec4<f32>(surface.rgb * texel.rgb, surface.a);
    }
    if normal_coordinates != 0u {
        let read = materials[index].normal;
        let laid = laid(
            normal_coordinates,
            read,
            materials[index].normal_transform,
            materials[index].normal_offset.xy,
            in.piece.y,
            in.world,
            dx,
            dy,
            face,
            of_set(read.y, in.sets_low, in.sets_high),
            of_set(read.y, low_dx, high_dx),
            of_set(read.y, low_dy, high_dy),
        );
        let texel = textureSampleGrad(normals, surface_sampler, laid.uv, i32(read.x), laid.dx, laid.dy);
        normal = bent(normal, dx, dy, laid.dx, laid.dy, texel.xyz, materials[index].normal_offset.z);
    }
    var light = mix(lighting.ground.rgb, lighting.sky.rgb, normal.y * 0.5 + 0.5)
        + lighting.sun.rgb * max(dot(normal, lighting.sun_direction.xyz), 0.0);
    // Its own lamps, in the lamps' order, or every lamp.
    if all(in.lamps.xy == vec2<u32>(0xffffffffu)) {
        for (var index = 0u; index < min(lighting.count.x, 64u); index += 1u) {
            light += lamp_light(index, 1.0, in.world, normal);
        }
    } else if all(in.lamps.zw == vec2<u32>(0xffffffffu)) {
        // Each giving all its light.
        var low = in.lamps.x;
        while low != 0u {
            let index = firstTrailingBit(low);
            low &= low - 1u;
            light += lamp_light(index, 1.0, in.world, normal);
        }
        var high = in.lamps.y;
        while high != 0u {
            let index = firstTrailingBit(high);
            high &= high - 1u;
            light += lamp_light(32u + index, 1.0, in.world, normal);
        }
    } else {
        // Some fading, each by its byte.
        var lit = 0u;
        var low = in.lamps.x;
        while low != 0u {
            let index = firstTrailingBit(low);
            low &= low - 1u;
            light += lamp_light(index, weight(in.lamps, lit), in.world, normal);
            lit += 1u;
        }
        var high = in.lamps.y;
        while high != 0u {
            let index = firstTrailingBit(high);
            high &= high - 1u;
            light += lamp_light(32u + index, weight(in.lamps, lit), in.world, normal);
            lit += 1u;
        }
    }
    let color = surface.rgb * light + materials[index].emissive.rgb;
    let far = distance(in.world, camera.eye.xyz);
    return vec4<f32>(hazed(color, lighting.haze, far), 1.0);
}

@fragment
fn model_fragment(in: Shaded, @builtin(front_facing) facing: bool) -> @location(0) vec4<f32> {
    return shade(in, facing);
}

// Only inside the reveal sphere, while the scenery grows. Shaded first, as shading takes derivatives.
@fragment
fn revealed_model_fragment(in: Shaded, @builtin(front_facing) facing: bool) -> @location(0) vec4<f32> {
    let color = shade(in, facing);
    if camera.reveal.w >= 0.0 && distance(in.world, camera.reveal.xyz) > camera.reveal.w {
        discard;
    }
    return color;
}
