//! A kept garment as a GLB any app reads: one skinned mesh on the body's joints (names, rest transforms and inverse
//! binds), positions, normals, four influences a point, and two attributes for the step after skinning:
//! `_CLEARANCE` (metres) and `_PARTS` (the body parts a point answers to, as `settle` numbers them).

use ffb_body::{skin, Body};
use glam::{Mat4, Quat, Vec3};
use serde_json::{json, Value};

use crate::garment::Garment;

struct Bin {
    data: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Bin {
    fn put(&mut self, bytes: &[u8], target: Option<u32>, accessor: Value) -> usize {
        while !self.data.len().is_multiple_of(4) {
            self.data.push(0);
        }
        let mut view = json!({"buffer": 0, "byteOffset": self.data.len(), "byteLength": bytes.len()});
        if let Some(t) = target {
            view["target"] = json!(t);
        }
        self.data.extend_from_slice(bytes);
        let mut a = accessor;
        a["bufferView"] = json!(self.views.len());
        self.views.push(view);
        self.accessors.push(a);
        self.accessors.len() - 1
    }
}

fn floats(v: impl Iterator<Item = f32>) -> Vec<u8> {
    v.flat_map(f32::to_le_bytes).collect()
}

/// `raised` is how far this app's body stands above the base's own document (metres), taken off again so the
/// garment and the base share one rest frame. `extras` goes on the mesh, with `hide_skin`: the body triangles not
/// drawn while the garment is worn, as runs of first triangle and count over the base mesh's own triangle order.
pub fn write(body: &Body, g: &Garment, raised: f32, name: &str, colour: [f32; 3], mut extras: Value) -> Vec<u8> {
    let mut runs: Vec<[u32; 2]> = Vec::new();
    for t in &g.hide {
        match runs.last_mut() {
            Some(r) if r[0] + r[1] == *t => r[1] += 1,
            _ => runs.push([*t, 1]),
        }
    }
    extras["hide_skin"] = json!({"base_vertices": body.positions.len(), "base_triangles": body.triangles.len(), "triangles": g.hide.len(), "runs": runs});
    let mut b = Bin { data: Vec::new(), views: Vec::new(), accessors: Vec::new() };
    let points: Vec<Vec3> = g.points.iter().map(|p| *p - Vec3::Y * raised).collect();
    let mut normal = vec![Vec3::ZERO; points.len()];
    for t in &g.triangles {
        let p = t.map(|v| points[v as usize]);
        let n = (p[1] - p[0]).cross(p[2] - p[0]);
        t.iter().for_each(|v| normal[*v as usize] += n);
    }
    let (lo, hi) = points.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(*p), h.max(*p)));
    let count = points.len();
    let vec3 = |min_max: bool| {
        let mut a = json!({"componentType": 5126, "count": count, "type": "VEC3"});
        if min_max {
            a["min"] = json!(lo.to_array());
            a["max"] = json!(hi.to_array());
        }
        a
    };
    let position = b.put(&floats(points.iter().flat_map(|p| p.to_array())), Some(34962), vec3(true));
    let normals = b.put(&floats(normal.iter().flat_map(|n| n.normalize_or(Vec3::Y).to_array())), Some(34962), vec3(false));
    let joints: Vec<u8> = g.weights.iter().flat_map(|w| w.iter().flat_map(|x| x.0.to_le_bytes())).collect();
    let joints = b.put(&joints, Some(34962), json!({"componentType": 5123, "count": count, "type": "VEC4"}));
    let weights = b.put(&floats(g.weights.iter().flat_map(|w| w.iter().map(|x| x.1))), Some(34962), json!({"componentType": 5126, "count": count, "type": "VEC4"}));
    let clearance = b.put(&floats(g.clearance.iter().copied()), Some(34962), json!({"componentType": 5126, "count": count, "type": "SCALAR"}));
    let parts = b.put(&floats(g.parts.iter().map(|p| f32::from(*p))), Some(34962), json!({"componentType": 5126, "count": count, "type": "SCALAR"}));
    let index: Vec<u8> = g.triangles.iter().flatten().flat_map(|i| i.to_le_bytes()).collect();
    let indices = b.put(&index, Some(34963), json!({"componentType": 5125, "count": g.triangles.len() * 3, "type": "SCALAR"}));
    let frames = skin::bind_frames(body);
    let world: Vec<Mat4> = frames.pos.iter().zip(&frames.rot).map(|(p, r)| Mat4::from_rotation_translation(Quat::from_array(*r).normalize(), Vec3::from(*p) / 1000.0 - Vec3::Y * raised)).collect();
    let inverse = b.put(&floats(world.iter().flat_map(|m| m.inverse().to_cols_array())), None, json!({"componentType": 5126, "count": world.len(), "type": "MAT4"}));
    let mut nodes = vec![json!({"name": name, "mesh": 0, "skin": 0})];
    let mut roots = vec![0];
    for (j, joint) in body.joints.iter().enumerate() {
        let parent = joint.parent.map(usize::from).filter(|p| *p != j);
        let local = parent.map_or(world[j], |p| world[p].inverse() * world[j]);
        let (_, r, t) = local.to_scale_rotation_translation();
        let children: Vec<usize> = body.joints.iter().enumerate().filter(|(k, c)| *k != j && c.parent == Some(j as u16)).map(|(k, _)| k + 1).collect();
        let mut n = json!({"name": joint.name, "translation": t.to_array(), "rotation": r.normalize().to_array()});
        if !children.is_empty() {
            n["children"] = json!(children);
        }
        nodes.push(n);
        if parent.is_none() {
            roots.push(j + 1);
        }
    }
    while !b.data.len().is_multiple_of(4) {
        b.data.push(0);
    }
    let doc = json!({
        "asset": {"version": "2.0", "generator": "formfabric", "copyright": "Copyright 2026 NodeAgentc, Inc., Apache-2.0"},
        "scene": 0,
        "scenes": [{"nodes": roots}],
        "nodes": nodes,
        "skins": [{"joints": (1..=world.len()).collect::<Vec<usize>>(), "inverseBindMatrices": inverse}],
        "meshes": [{"name": name, "extras": extras, "primitives": [{"attributes": {"POSITION": position, "NORMAL": normals, "JOINTS_0": joints, "WEIGHTS_0": weights, "_CLEARANCE": clearance, "_PARTS": parts}, "indices": indices, "material": 0}]}],
        "materials": [{"name": name, "doubleSided": true,"pbrMetallicRoughness": {"baseColorFactor": [colour[0], colour[1], colour[2], 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.85}}],
        "bufferViews": b.views, "accessors": b.accessors, "buffers": [{"byteLength": b.data.len()}],
    });
    let mut text = doc.to_string().into_bytes();
    while !text.len().is_multiple_of(4) {
        text.push(b' ');
    }
    let total = 12 + 8 + text.len() + 8 + b.data.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    for (kind, chunk) in [(0x4E4F_534Au32, &text), (0x004E_4942, &b.data)] {
        out.extend_from_slice(&(chunk.len() as u32).to_le_bytes());
        out.extend_from_slice(&kind.to_le_bytes());
        out.extend_from_slice(chunk);
    }
    out
}
