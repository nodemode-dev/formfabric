use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

mod apart;
mod collide;
pub mod contact;
pub mod flesh;
pub mod ik;
pub mod import;
pub mod math;
pub mod measure;
pub mod place;
pub mod place_defaults;
pub mod pose;
pub mod resize;
mod roll;
pub mod room;
pub mod route;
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub wear: Vec<Wear>,
    /// How far the mesh stops above the soles (mm), for a figure whose legs end inside its boots.
    #[serde(skip_serializing_if = "is_zero")]
    pub foot_gap: f64,
    #[serde(skip)]
    pub corrected: Option<Corrected>,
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

fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

/// Hair, brows and lashes drawn on a body: style ids of the form3d hair pack (empty for none), the pigment (depth,
/// red and grey, 0 to 1) and whether the hair is shown. A drawing: never part of the skin or a collider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub hair: String,
    pub brows: String,
    pub lashes: String,
    pub depth: f32,
    pub red: f32,
    pub grey: f32,
    pub show_hair: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look { hair: String::new(), brows: String::new(), lashes: String::new(), depth: 0.62, red: 0.18, grey: 0.0, show_hair: true }
    }
}

/// A finished garment worn on a body as a mesh: one of the figure's own (`own`, its id in the figure's pack) or an
/// imported one (`mesh`). `offset` moves it along its normals (mm); `collide` puts it in the way of new garments.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Wear {
    pub id: u32,
    pub name: String,
    pub own: Option<String>,
    pub mesh: Option<WearMesh>,
    pub offset: f32,
    pub color: Option<[u8; 3]>,
    pub collide: bool,
    pub visible: bool,
}

/// A mesh garment's points at the body's rest pose (mm) with its skin on the body's joints.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct WearMesh {
    pub positions: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub weights: Vec<[(u16, f32); 4]>,
    pub colors: Vec<[u8; 3]>,
}

/// What the base's own pose correctives add to each skin point (mm) in the pose `key` names.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Corrected {
    pub key: u64,
    pub offsets: Vec<[f32; 3]>,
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
    /// The library poses on top of the stance, with the state before them, so an amount can be set again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub library: Option<LibraryPoses>,
    /// Another head model joined to the body in place of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<HeadModel>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LibraryPoses {
    pub before: Option<serde_json::Value>,
    pub full: Option<LibraryPose>,
    pub hands: Option<LibraryPose>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LibraryPose {
    pub id: String,
    pub amount: f32,
    pub mirrored: bool,
    /// left, right or both; for hand poses.
    pub side: String,
}

/// A GNM head: `seed` 0 is the model's mean face, any other draws one; `kind` is feminine or masculine.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HeadModel {
    pub model: String,
    pub seed: u32,
    pub kind: String,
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
