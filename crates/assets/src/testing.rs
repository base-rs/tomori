// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! Fixtures for tests, this crate's and those of crates that draw what it reads, with the `testing` feature: a skinned
//! arm built in code, a box, and a binary glTF file written here, which `read` takes whole.
use glam::{Mat4, Quat, Vec3, Vec4};
use serde_json::json;

use crate::gltf::{BIN, JSON, MAGIC};
use crate::model::{Animation, Channel, INFLUENCES, Interpolation, Limits, Mesh, Node, Skin};
use crate::{Model, Primitive, Property, Transform};

/// A two-bone arm, its mesh a triangle bound half to each bone, whose elbow bends a quarter turn over a second.
pub fn arm() -> Model {
    let mut triangle = Primitive::new(
        vec![
            Vec3::ZERO,
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
        ],
        Vec::new(),
        vec![0, 1, 2],
    );
    triangle.joints = vec![[0; INFLUENCES], [0, 1, 0, 0, 0, 0, 0, 0], [1; INFLUENCES]];
    triangle.weights = vec![
        [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.5, 0.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    ];
    let mut model = Model {
        nodes: vec![
            Node::new("shoulder", Transform::IDENTITY).with_children(vec![1]),
            Node::new("elbow", Transform::new(Vec3::X, Quat::IDENTITY, Vec3::ONE)),
            Node::new("arm", Transform::IDENTITY)
                .with_mesh(0)
                .with_skin(0),
            Node::new("loose", Transform::IDENTITY),
        ],
        roots: vec![0, 2],
        meshes: vec![Mesh::new("arm", vec![triangle])],
        skins: vec![Skin {
            joints: vec![0, 1],
            inverse_binds: vec![Mat4::IDENTITY, Mat4::from_translation(-Vec3::X)],
        }],
        animations: vec![Animation {
            name: Some("bend".into()),
            channels: vec![Channel {
                node: 1,
                property: Property::Rotation,
                interpolation: Interpolation::Linear,
                times: vec![0.0, 1.0],
                values: vec![
                    Vec4::from(Quat::IDENTITY),
                    Vec4::from(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)),
                ],
            }],
            duration: 1.0,
        }],
        ..Model::default()
    };
    model.animations[0].channels.push(Channel {
        node: 0,
        property: Property::Scale,
        interpolation: Interpolation::Step,
        times: vec![0.0],
        values: vec![Vec4::ONE],
    });
    model.animations[0].channels.push(Channel {
        node: 0,
        property: Property::Translation,
        interpolation: Interpolation::Step,
        times: vec![0.0],
        values: vec![Vec4::ZERO],
    });
    model.checked(&Limits::default()).unwrap()
}

/// A box from `low` to `high`, its six faces each of two triangles wound counterclockwise seen from outside, with
/// shared corners, or, `faceted`, a corner of its own for each face.
pub fn cuboid(low: Vec3, high: Vec3, faceted: bool) -> Primitive {
    let corner = |index: usize| {
        Vec3::new(
            if index & 1 == 0 { low.x } else { high.x },
            if index & 2 == 0 { low.y } else { high.y },
            if index & 4 == 0 { low.z } else { high.z },
        )
    };
    // Each face's corners, counterclockwise from outside.
    let faces = [
        [0, 2, 3, 1], // −Z
        [4, 5, 7, 6], // +Z
        [0, 4, 6, 2], // −X
        [1, 3, 7, 5], // +X
        [0, 1, 5, 4], // −Y
        [2, 6, 7, 3], // +Y
    ];
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for face in faces {
        let corners: [u32; 4] = if faceted {
            let start = positions.len() as u32;
            positions.extend(face.map(corner));
            [start, start + 1, start + 2, start + 3]
        } else {
            face.map(|index| index as u32)
        };
        indices.extend([
            corners[0], corners[1], corners[2], corners[0], corners[2], corners[3],
        ]);
    }
    if !faceted {
        positions = (0..8).map(corner).collect();
    }
    Primitive::new(positions, Vec::new(), indices)
}

/// A binary glTF file under construction: its JSON and its binary buffer.
pub struct Glb {
    pub json: serde_json::Value,
    pub binary: Vec<u8>,
}

impl Glb {
    pub fn empty() -> Self {
        Self {
            json: json!({
                "asset": {"version": "2.0"},
                "accessors": [],
                "bufferViews": [],
                "buffers": [{"byteLength": 0}],
            }),
            binary: Vec::new(),
        }
    }

    /// Append `bytes` as a buffer view, returning its index.
    pub fn view(&mut self, bytes: &[u8]) -> usize {
        while !self.binary.len().is_multiple_of(4) {
            self.binary.push(0);
        }
        let offset = self.binary.len();
        self.binary.extend_from_slice(bytes);
        self.json["buffers"][0]["byteLength"] = json!(self.binary.len());
        let views = self.json["bufferViews"].as_array_mut().unwrap();
        views.push(json!({"buffer": 0, "byteOffset": offset, "byteLength": bytes.len()}));
        views.len() - 1
    }

    /// Append an accessor of `count` elements of `kind` and `component` over `bytes`, returning its index.
    pub fn accessor(
        &mut self,
        bytes: &[u8],
        component: u32,
        count: usize,
        kind: &str,
        normalized: bool,
    ) -> usize {
        let view = self.view(bytes);
        let accessors = self.json["accessors"].as_array_mut().unwrap();
        accessors.push(json!({
            "bufferView": view,
            "componentType": component,
            "count": count,
            "type": kind,
            "normalized": normalized,
        }));
        accessors.len() - 1
    }

    pub fn floats(&mut self, values: &[f32], kind: &str, width: usize) -> usize {
        let bytes: Vec<u8> = values
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect();
        self.accessor(&bytes, 5126, values.len() / width, kind, false)
    }

    /// A two-bone arm: a triangle with positions, normals, normalized texture coordinates and a second set, tangents,
    /// colours, a set of layer weights, two sets of influences and 16-bit indices, a material with a PNG texture, a skin
    /// and an animation that bends its elbow.
    pub fn arm() -> Self {
        let mut glb = Self::empty();
        let positions = glb.floats(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 2.0, 0.0, 0.0], "VEC3", 3);
        let normals = glb.floats(&[0.0, 0.0, 2.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0], "VEC3", 3);
        let uvs: Vec<u8> = [0u16, 0, 65535, 0, 65535, 65535]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let uvs = glb.accessor(&uvs, 5123, 3, "VEC2", true);
        let colors = glb.accessor(&[255, 0, 0, 0, 255, 0, 0, 0, 255], 5121, 3, "VEC3", true);
        let joints = glb.accessor(
            &[0, 1, 0, 0, 0, 1, 0, 0, 1, 0, 0, 0],
            5121,
            3,
            "VEC4",
            false,
        );
        let weights = glb.floats(
            &[1.0, 0.0, 0.0, 0.0, 0.5, 0.5, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0],
            "VEC4",
            4,
        );
        let more_joints = glb.accessor(&[0; 24], 5123, 3, "VEC4", false);
        let more_weights = glb.floats(&[0.0; 12], "VEC4", 4);
        let indices: Vec<u8> = [0u16, 1, 2].iter().flat_map(|v| v.to_le_bytes()).collect();
        let indices = glb.accessor(&indices, 5123, 3, "SCALAR", false);
        let binds: Vec<f32> = glam::Mat4::IDENTITY
            .to_cols_array()
            .into_iter()
            .chain(glam::Mat4::from_translation(-glam::Vec3::X).to_cols_array())
            .collect();
        let binds = glb.floats(&binds, "MAT4", 16);
        let times = glb.floats(&[0.0, 1.0], "SCALAR", 1);
        let turn = glam::Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        let rotations: Vec<u8> = [0i16, 0, 0, 32767]
            .iter()
            .chain(&[0, 0, (turn.z * 32767.0) as i16, (turn.w * 32767.0) as i16])
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let rotations = glb.accessor(&rotations, 5122, 2, "VEC4", true);
        let steps = glb.floats(&[0.0, 0.0, 0.0, 0.0, 0.1, 0.0], "VEC3", 3);
        // After the others, whose accessors the tests below name by number.
        let unique = glb.floats(&[0.0, 0.0, 0.5, 0.0, 0.5, 0.5], "VEC2", 2);
        let tangents = glb.floats(&[1.0, 0.0, 0.0, 1.0].repeat(3), "VEC4", 4);
        let layers = glb.accessor(
            &[255, 0, 0, 0, 0, 255, 0, 0, 128, 127, 0, 0],
            5121,
            3,
            "VEC4",
            true,
        );
        let mut png = Vec::new();
        image::RgbaImage::from_raw(2, 2, vec![255; 16])
            .unwrap()
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let image = glb.view(&png);
        glb.json["images"] =
            json!([{"bufferView": image, "mimeType": "image/png", "name": "white"}]);
        glb.json["textures"] = json!([{"source": 0}]);
        glb.json["materials"] = json!([{
            "name": "skin",
            "pbrMetallicRoughness": {"baseColorFactor": [1.0, 0.5, 0.25, 1.0], "baseColorTexture": {"index": 0}},
            "emissiveFactor": [0.1, 0.2, 0.3],
            "alphaMode": "MASK",
        }]);
        glb.json["meshes"] = json!([{"name": "arm", "primitives": [{
            "attributes": {
                "POSITION": positions, "NORMAL": normals, "TEXCOORD_0": uvs, "COLOR_0": colors,
                "TEXCOORD_1": unique, "TANGENT": tangents, "_LAYER_WEIGHTS_0": layers,
                "JOINTS_0": joints, "WEIGHTS_0": weights, "JOINTS_1": more_joints, "WEIGHTS_1": more_weights,
            },
            "indices": indices,
            "material": 0,
            "mode": 4,
        }]}]);
        glb.json["skins"] = json!([{"joints": [0, 1], "inverseBindMatrices": binds}]);
        glb.json["nodes"] = json!([
            {"name": "shoulder", "children": [1]},
            {"name": "elbow", "translation": [1.0, 0.0, 0.0]},
            {"name": "arm", "mesh": 0, "skin": 0},
            {"name": "rig", "matrix": glam::Mat4::from_translation(glam::Vec3::Y).to_cols_array(), "children": [0, 2]},
        ]);
        glb.json["scenes"] = json!([{"nodes": [3]}]);
        glb.json["scene"] = json!(0);
        glb.json["animations"] = json!([{
            "name": "bend",
            "channels": [
                {"sampler": 0, "target": {"node": 1, "path": "rotation"}},
                {"sampler": 1, "target": {"node": 0, "path": "translation"}},
                {"sampler": 1, "target": {"node": 0, "path": "scale"}},
                {"sampler": 1, "target": {"path": "translation"}},
                {"sampler": 1, "target": {"node": 0, "path": "pointer"}},
            ],
            "samplers": [
                {"input": times, "output": rotations},
                {"input": times, "output": steps, "interpolation": "STEP"},
            ],
        }]);
        glb
    }

    /// The file's bytes.
    pub fn bytes(&self) -> Vec<u8> {
        let mut json = serde_json::to_vec(&self.json).unwrap();
        while !json.len().is_multiple_of(4) {
            json.push(b' ');
        }
        let mut binary = self.binary.clone();
        while !binary.len().is_multiple_of(4) {
            binary.push(0);
        }
        let mut bytes = Vec::new();
        let length = 12
            + 8
            + json.len()
            + if binary.is_empty() {
                0
            } else {
                8 + binary.len()
            };
        for word in [MAGIC, 2, length as u32, json.len() as u32, JSON] {
            bytes.extend(word.to_le_bytes());
        }
        bytes.extend(json);
        if !binary.is_empty() {
            bytes.extend((binary.len() as u32).to_le_bytes());
            bytes.extend(BIN.to_le_bytes());
            bytes.extend(binary);
        }
        bytes
    }
}
