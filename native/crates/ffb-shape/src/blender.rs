//! Blender Studio's Human Base Meshes (CC0) as bodies: the realistic and the stylized pair, on their authored cage,
//! with frg-basemesh's skeleton and skin. They come at one size: no sliders and no pinned tapes.

use std::sync::{Arc, Mutex, OnceLock};

use ffb_body::import::{Raw, RawJoint};
use frg_basemesh::{BaseMesh, Role};
use frg_pose::Skeleton;
use glam::Vec3;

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

pub fn is(model: &str) -> bool {
    MODELS.contains(&model)
}

/// The body on its cage, standing on the floor: points, joints and skeleton moved up together by how far the
/// authored soles reach below it.
pub fn based(model: &str) -> Result<Arc<Based>, String> {
    static FILES: Slot<BaseMesh> = OnceLock::new();
    static MADE: OnceLock<Mutex<Vec<(String, Arc<Based>)>>> = OnceLock::new();
    let file = store::cached(&FILES, "basemeshes", &format!("meshes/{model}.f3base"), BaseMesh::from_bytes)?;
    let made = MADE.get_or_init(|| Mutex::new(Vec::new()));
    let mut made = made.lock().map_err(|_| "the base mesh cache is poisoned".to_string())?;
    if let Some((_, b)) = made.iter().find(|(m, _)| m == model) {
        return Ok(b.clone());
    }
    let b = Arc::new(make(&file)?);
    made.push((model.to_string(), b.clone()));
    Ok(b)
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
