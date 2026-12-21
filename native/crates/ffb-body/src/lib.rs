use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

mod collide;
pub mod contact;
pub mod ik;
pub mod import;
pub mod math;
pub mod measure;
pub mod place;
pub mod place_defaults;
pub mod pose;
pub mod resize;
pub mod section_place;
pub mod skin;
mod snapshot;
pub mod tube;

pub use collide::collider;
pub use snapshot::{apply as apply_changes, light as light_copy, BodyChange};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Body {
    pub id: u32,
    pub name: String,
    pub source: Option<String>,
    pub origin: Option<String>,
    pub license: Option<String>,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub joints: Vec<Joint>,
    pub weights: Vec<[(u16, f32); 4]>,
    pub pose: BTreeMap<String, [f32; 4]>,
    pub pose_offset: [f32; 3],
    pub measurements: BTreeMap<String, f64>,
    pub volumes: Vec<PlacementVolume>,
    pub points: Vec<PlacementPoint>,
    pub skin_offset: f64,
    pub friction: f64,
    pub visible: bool,
    pub shape: Option<BodyShape>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tissue: Option<Tissue>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub accessories: Vec<Accessory>,
    #[serde(skip)]
    pub hair: Vec<Vec<[f32; 3]>>,
    #[serde(skip)]
    pub colors: Vec<[u8; 3]>,
}

/// An accessory worn on a body: one of formfabric's procedural shapes (`kind`, sized by `size` in millimetres)
/// bound to a joint or a surface point by a form3d `frg-attach` attachment, kept as its JSON so this crate stays
/// free of form3d. `collide` makes it a collider for garments and hair.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Accessory {
    pub id: u32,
    pub name: String,
    pub kind: String,
    pub size: [f32; 3],
    pub profile: Vec<f32>,
    pub attachment: serde_json::Value,
    pub collide: bool,
    pub visible: bool,
}

/// Soft tissue on a body: the regions that carry it, its settings, and where it holds the skin in the body's
/// current pose, as offsets in millimetres from the skinned surface. `key` names the pose and shape the offsets
/// were computed for; the posed surface uses them only while it matches.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tissue {
    pub regions: Vec<String>,
    pub gravity: f64,
    pub settle: f64,
    pub key: u64,
    pub vertices: Vec<u32>,
    pub offsets: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct BodyShape {
    pub pack: String,
    pub model: String,
    pub sliders: BTreeMap<String, f32>,
    pub pins: BTreeMap<String, f64>,
    pub stance: Option<serde_json::Value>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Joint {
    pub name: String,
    pub parent: Option<u16>,
    pub rest: [f32; 3],
    pub rest_rotation: [f32; 4],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VolumeKind {
    #[default]
    Cylinder,
    Box,
    Plane,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlacementVolume {
    pub id: u32,
    pub name: String,
    pub kind: VolumeKind,
    pub joints: [Option<u16>; 2],
    pub center: [f64; 3],
    pub axis: [f64; 3],
    pub radius: [f64; 2],
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PlacementPoint {
    pub id: u32,
    pub name: String,
    pub volume: u32,
    pub around: f64,
    pub along: f64,
    pub offset: f64,
    pub wrap: bool,
    pub mirror_of: Option<u32>,
}
