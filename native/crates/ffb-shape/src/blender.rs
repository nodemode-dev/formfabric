//! Blender Studio's Human Base Meshes (CC0) as bodies: the realistic and the stylized pair, on their authored cage,
//! with frg-basemesh's skeleton and skin. They come at one size: no sliders and no pinned tapes.

use std::sync::{Arc, Mutex, OnceLock};

use ffb_body::import::{Raw, RawJoint};
use frg_basemesh::{BaseMesh, Role};
use frg_pose::Skeleton;
use glam::Vec3;
use serde_json::Value;

use crate::look;
use crate::marks::{self, Marks};
use crate::store::{self, Slot};

pub const MODELS: [&str; 4] = ["body-female-realistic", "body-male-realistic", "body-female-stylized", "body-male-stylized"];

/// An eyeball: its side (0 the character's left), middle and radius, metres.
#[derive(Debug, Clone, Copy)]
pub struct Eye {
    pub side: usize,
    pub centre: Vec3,
    pub radius: f32,
}

pub struct Based {
    pub raw: Raw,
    pub skeleton: Skeleton,
    pub marks: Marks,
    pub eyes: Vec<Eye>,
    pub document: frg_core::Document,
    /// How far the body was moved up to stand on the floor, metres.
    pub raised: f32,
}

type Made = Mutex<Vec<(String, Arc<Based>)>>;

pub fn is(model: &str) -> bool {
    MODELS.contains(&model)
}

/// The body on its cage, standing on the floor: points, joints and skeleton moved up together by how far the
/// authored soles reach below it.
pub fn based(model: &str) -> Result<Arc<Based>, String> {
    static FILES: Slot<BaseMesh> = OnceLock::new();
    static MADE: OnceLock<Made> = OnceLock::new();
    let file = store::cached(&FILES, "basemeshes", &format!("meshes/{model}.f3base"), BaseMesh::from_bytes)?;
    let made = MADE.get_or_init(|| Mutex::new(Vec::new()));
    let mut made = made.lock().map_err(|_| "the base mesh cache is poisoned".to_string())?;
    if let Some((_, b)) = made.iter().find(|(m, _)| m == model) {
        return Ok(b.clone());
    }
    let mut b = make(&file)?;
    b.raw.colors = dressed(&file, model)?;
    let b = Arc::new(b);
    made.push((model.to_string(), b.clone()));
    Ok(b)
}

/// Colours for a body whose surface is a base layer in places: the layer in the pack's grey, the rest as skin. Empty
/// for the others. A point is the layer's when every face round it is.
fn dressed(file: &BaseMesh, model: &str) -> Result<Vec<[u8; 3]>, String> {
    let index: Value = serde_json::from_slice(&store::read("basemeshes", "index.json")?).map_err(|e| format!("the base mesh list does not read: {e}"))?;
    let entry = index["entries"].as_array().into_iter().flatten().find(|e| e["id"].as_str() == Some(model)).ok_or_else(|| format!("the base mesh list has no {model}"))?;
    if entry["base_layer"].as_bool() != Some(true) {
        return Ok(Vec::new());
    }
    let skin = file.parts.first().ok_or("the base mesh has no body")?;
    let set = &entry["base_layer_parts"][skin.name.as_str()];
    let cage = skin.at_level(0, &[])?;
    let (mut layer, mut start) = (vec![true; cage.positions.len()], 0);
    for (n, own) in cage.sizes.iter().zip(&cage.face_sets) {
        let next = start + *n as usize;
        if !set.is_null() && set.as_u64() != Some(u64::from(*own)) {
            cage.corners[start..next].iter().for_each(|v| layer[*v as usize] = false);
        }
        start = next;
    }
    let grey = [0, 1, 2].map(|k| look::srgb(entry["base_layer_color"][k].as_f64().unwrap_or(0.3) as f32));
    if !layer.contains(&true) || (!set.is_null() && cage.face_sets.len() != cage.sizes.len()) {
        return Err(format!("the base layer of {model} is not where the base mesh list says"));
    }
    Ok(layer.iter().map(|l| if *l { grey } else { look::SKIN }).collect())
}

fn make(file: &BaseMesh) -> Result<Based, String> {
    let rig = file.rigged(0, None)?;
    let skin = file.parts.first().ok_or("the base mesh has no body")?;
    let cage = skin.at_level(0, &[])?;
    let (_, source) = cage.to_mesh("body");
    let mesh = &rig.document.meshes[0];
    let set = mesh.skin.first().ok_or("the base mesh has no skin")?;
    if source.len() != mesh.positions.len() || set.joints.len() != source.len() {
        return Err("the base mesh's skin does not match its cage".into());
    }
    let low = cage.positions.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
    let up = |p: [f32; 3]| [p[0], p[1] - low, p[2]];
    let mut weights = vec![[(0u16, 0.0f32); 4]; cage.positions.len()];
    for (i, v) in source.iter().enumerate() {
        weights[*v as usize] = std::array::from_fn(|k| (set.joints[i][k], set.weights[i][k]));
    }
    let bones = &rig.document.skeleton.as_ref().ok_or("the base mesh has no skeleton")?.joints;
    let world = rig.document.world_matrices();
    let joints = bones
        .iter()
        .map(|j| {
            let (_, r, t) = world[j.node].to_scale_rotation_translation();
            RawJoint { name: j.name.clone(), parent: j.parent.map(|p| p as u16), pos: up(t.to_array()), rot: r.normalize().to_array() }
        })
        .collect();
    let mut skeleton = rig.skeleton.clone();
    for (bone, parent) in skeleton.rest.iter_mut().zip(&skeleton.parents) {
        if parent.is_none() {
            bone.t.y -= low;
        }
    }
    let raw = Raw {
        positions: cage.positions.iter().map(|p| up(*p)).collect(),
        triangles: mesh.indices.as_chunks::<3>().0.iter().map(|t| t.map(|v| source[v as usize])).collect(),
        joints,
        weights,
        unit_mm: Some(1000.0),
        label: Some(file.name.clone()),
        ..Raw::default()
    };
    let given: Marks = file.markers(None)?.into_iter().map(|m| (m.id, Vec3::from(up(m.position)))).collect();
    let points: Vec<Vec3> = raw.positions.iter().map(|p| Vec3::from(*p)).collect();
    let head = raw.joints.iter().find(|j: &&RawJoint| j.name == "head").map(|j| Vec3::from(j.pos)).ok_or("the base mesh has no head joint")?;
    let marks = marks::read(&points, &raw.triangles, &given, head)?;
    let mut eyes = Vec::new();
    for p in file.parts.iter().filter(|p| p.role == Role::Eye) {
        let at = p.at_level(0, &[])?;
        let (lo, hi) = at.positions.iter().map(|q| Vec3::from(up(*q))).fold((Vec3::MAX, Vec3::MIN), |(l, h), q| (l.min(q), h.max(q)));
        let half = (hi - lo) * 0.5;
        eyes.push(Eye { side: usize::from(p.side == Some('r')), centre: (lo + hi) * 0.5, radius: half.x.min(half.y) });
    }
    Ok(Based { raw, skeleton, marks, eyes, document: rig.document, raised: -low })
}
