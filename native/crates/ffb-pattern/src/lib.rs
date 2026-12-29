pub mod anim;
pub mod bezier;
pub mod component;
pub mod cut;
pub mod dart;
pub mod output;
pub mod viz;
pub mod edit;
pub mod garment;
pub mod generate;
pub mod geom;
pub mod grade;
pub mod grain;
pub mod link;
pub mod measure2;
pub mod notch;
pub mod offset;
pub mod path;
pub mod place;
pub mod polygon;
pub mod sew;
pub mod shapes;
pub mod slash;
pub mod snap;
pub mod spiral;
pub mod trace;
pub mod trim;
pub mod unfold;
pub mod xform;

use ffb_core::Units;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Garment {
    pub units: Units,
    pub panels: Vec<Panel>,
    pub selection: Value,
    pub fabrics: Vec<Fabric>,
    pub default_fabric: Option<u32>,
    pub colorways: Vec<Colorway>,
    pub active_colorway: Option<u32>,
    pub seams: Vec<Seam>,
    pub tacks: Vec<Tack>,
    pub pins: Vec<Pin>,
    pub styles: Vec<Style>,
    pub hardware: Vec<Hardware>,
    pub zippers: Vec<Zipper>,
    pub stitches: Vec<Stitch>,
    pub finishes: Vec<EdgeFinish>,
    pub wind: Wind,
    pub ripped: Vec<u32>,
    pub anim: anim::Anim,
    pub output: output::Output,
    pub viz: viz::Viz,
    pub style_lines: Vec<StyleLine>,
    pub components: Vec<component::Component>,
    pub joins: Vec<component::Join>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pleat_stitches: Vec<PleatStitch>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub generators: Vec<GeneratorRecord>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub edge_attach: Vec<EdgeAttach>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub drapes: Vec<DrapeBake>,
    #[serde(skip_serializing_if = "grade::Grade::is_empty")]
    pub grade: grade::Grade,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tight: Vec<TightFit>,
}

/// A tight panel cut from a body's skin: the region and settings it was cut with, so it can be cut again, and
/// the rings it was cut from (for reports). Lengths in millimetres; ease as a fraction of the shell girth
/// (negative is smaller than the body).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TightFit {
    pub panel: u32,
    pub seam: u32,
    pub body: u32,
    pub region: String,
    pub drop: f64,
    pub length: Option<f64>,
    pub ease: f64,
    pub clearance: f64,
    pub band: f64,
    pub softening: f64,
    pub rings: Vec<TightRing>,
}

/// One ring of a tight cut: where it is along the region (mm from its top), the skin and shell girths, the
/// shell girth after bounding by nearby body surfaces, the ease it was cut with, the panel width there, and how
/// many of its points were bounded.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TightRing {
    pub at: f64,
    pub skin: f64,
    pub shell: f64,
    pub bounded: f64,
    pub ease: f64,
    pub width: f64,
    pub contact: u32,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct DrapeBake {
    pub panel: u32,
    pub body: u32,
    pub topology: u64,
    pub triangles: Vec<u32>,
    pub bary: Vec<[f32; 2]>,
    pub offsets: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneratorRecord {
    pub id: u32,
    pub kind: String,
    pub params: Value,
    pub panels: Vec<u32>,
    pub seams: Vec<u32>,
    pub stitches: Vec<u32>,
    pub body: Option<u32>,
    pub follow_body: bool,
    pub place: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StyleLine {
    pub id: u32,
    pub panel: u32,
    pub points: Vec<[f32; 2]>,
    pub closed: bool,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SeamEnd {
    pub panel: u32,
    pub inner: Option<u32>,
    pub segment: usize,
    pub t0: f64,
    pub t1: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SeamFold {
    #[default]
    Turned,
    Flat,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SeamSide {
    #[default]
    Auto,
    Front,
    Back,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Seam {
    pub id: u32,
    pub a: Vec<SeamEnd>,
    pub b: Vec<SeamEnd>,
    pub reversed: bool,
    pub fold: SeamFold,
    pub fold_angle: f64,
    pub fold_strength: f64,
    pub ratio: f64,
    pub tension: f64,
    pub side: SeamSide,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub weld: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stitch_rule: Option<StitchRule>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gather: Option<GatherProfile>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub earlier_fold: bool,
}

impl Default for Seam {
    fn default() -> Self {
        Seam {
            id: 0,
            a: Vec::new(),
            b: Vec::new(),
            reversed: false,
            fold: SeamFold::Turned,
            fold_angle: 180.0,
            fold_strength: 0.0,
            ratio: 1.0,
            tension: 1.0,
            side: SeamSide::Auto,
            weld: false,
            stitch_rule: None,
            gather: None,
            earlier_fold: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StitchRule {
    pub spacing: f64,
}

impl Default for StitchRule {
    fn default() -> Self {
        StitchRule { spacing: 10.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GatherKind {
    #[default]
    Soft,
    Pleat,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GatherProfile {
    pub profile: GatherKind,
    pub open: f64,
}

impl Default for GatherProfile {
    fn default() -> Self {
        GatherProfile { profile: GatherKind::Soft, open: 0.5 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PleatStitch {
    pub id: u32,
    pub panel: u32,
    pub at: [f64; 2],
    pub to: [f64; 2],
    pub stiffness: f64,
}

impl Default for PleatStitch {
    fn default() -> Self {
        PleatStitch { id: 0, panel: 0, at: [0.0, 0.0], to: [0.0, 0.0], stiffness: 0.25 }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TackEnd {
    pub panel: Option<u32>,
    pub point: [f64; 2],
    pub body_point: Option<[f64; 3]>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Tack {
    pub id: u32,
    pub a: TackEnd,
    pub b: TackEnd,
    pub length: f64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Pin {
    pub id: u32,
    pub panel: u32,
    pub point: [f64; 2],
    pub target: Option<[f64; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor: Option<SkinAnchor>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SkinAnchor {
    pub body: u32,
    pub triangle: u32,
    pub bary: [f32; 3],
    pub normal_offset: f32,
    pub topology: u64,
    pub point: [f32; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EdgeAttach {
    pub id: u32,
    pub spans: Vec<SeamEnd>,
    pub body: u32,
    pub offset: f64,
}

impl Default for EdgeAttach {
    fn default() -> Self {
        EdgeAttach { id: 0, spans: Vec::new(), body: 0, offset: 3.0 }
    }
}

impl Default for Garment {
    fn default() -> Self {
        Garment {
            units: Units::Mm,
            panels: Vec::new(),
            selection: Value::Object(Default::default()),
            fabrics: Vec::new(),
            default_fabric: None,
            colorways: Vec::new(),
            active_colorway: None,
            seams: Vec::new(),
            tacks: Vec::new(),
            pins: Vec::new(),
            styles: Vec::new(),
            hardware: Vec::new(),
            zippers: Vec::new(),
            stitches: Vec::new(),
            finishes: Vec::new(),
            wind: Wind::default(),
            ripped: Vec::new(),
            anim: anim::Anim::default(),
            output: output::Output::default(),
            viz: viz::Viz::default(),
            style_lines: Vec::new(),
            components: Vec::new(),
            joins: Vec::new(),
            pleat_stitches: Vec::new(),
            generators: Vec::new(),
            edge_attach: Vec::new(),
            drapes: Vec::new(),
            grade: grade::Grade::default(),
            tight: Vec::new(),
        }
    }
}

pub use ffb_fabric::{Colorway, Fabric};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CornerStyle {
    #[default]
    Miter,
    Square,
    Round,
    Mirror,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SeamAllowance {
    pub width: f64,
    pub corners: CornerStyle,
    pub per_segment: Vec<Option<f64>>,
}

impl Default for SeamAllowance {
    fn default() -> Self {
        SeamAllowance { width: 10.0, corners: CornerStyle::Miter, per_segment: Vec::new() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NotchKind {
    #[default]
    Slit,
    V,
    T,
    U,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notch {
    pub id: u32,
    pub segment: usize,
    pub t: f64,
    pub kind: NotchKind,
    pub depth: f64,
    pub width: f64,
    pub angle: f64,
}

impl Default for Notch {
    fn default() -> Self {
        Notch { id: 0, segment: 0, t: 0.5, kind: NotchKind::Slit, depth: 6.0, width: 3.0, angle: 90.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkKind {
    #[default]
    Mirror,
    Instance,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelLink {
    pub kind: LinkKind,
    pub source: u32,
    pub axis: Option<[[f64; 2]; 2]>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Place3D {
    pub origin: [f64; 3],
    pub rotation: [f64; 4],
    pub bend: f64,
    pub pose: Option<Vec<[f32; 3]>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BodySide {
    #[default]
    Front,
    Back,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SectionPlace {
    pub body: u32,
    pub top_mm: f64,
    pub side: BodySide,
    pub ease_mm: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PanelState {
    pub frozen: bool,
    pub disabled: bool,
    pub stiffen: f64,
    pub hold_shape: bool,
    pub shrink_weft: f64,
    pub shrink_warp: f64,
}

impl Default for PanelState {
    fn default() -> Self {
        PanelState { frozen: false, disabled: false, stiffen: 1.0, hold_shape: false, shrink_weft: 1.0, shrink_warp: 1.0 }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Print {
    pub id: u32,
    pub name: String,
    pub image: String,
    pub position: [f64; 2],
    pub rotation: f64,
    pub size: [f64; 2],
    pub side: SeamSide,
    pub emboss: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StyleKind {
    #[default]
    Button,
    Buttonhole,
    Zipper,
    Topstitch,
    Puckering,
    Trim,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    pub id: u32,
    pub kind: StyleKind,
    pub name: String,
    pub params: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mesh: Option<SharedMesh>,
}

#[derive(Debug, Clone)]
pub struct SharedMesh(pub std::sync::Arc<Value>);

impl PartialEq for SharedMesh {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0) || self.0 == other.0
    }
}

impl Serialize for SharedMesh {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SharedMesh {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Value::deserialize(deserializer).map(|v| SharedMesh(std::sync::Arc::new(v)))
    }
}

impl Garment {
    pub fn welded_seams(&self) -> Vec<u32> {
        let mut ids: Vec<u32> = self.seams.iter().filter(|s| s.weld).map(|s| s.id).collect();
        ids.sort_unstable();
        ids
    }

    pub fn approx_bytes(&self) -> usize {
        let mut lean = self.clone();
        for style in &mut lean.styles {
            style.mesh = None;
        }
        serde_json::to_vec(&lean).map_or(0, |bytes| bytes.len())
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Anchor {
    pub panel: u32,
    pub point: [f64; 2],
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Hardware {
    pub id: u32,
    pub style: u32,
    pub anchor: Anchor,
    pub rotation: f64,
    pub fastened_to: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Zipper {
    pub id: u32,
    pub style: u32,
    pub a: Vec<SeamEnd>,
    pub b: Vec<SeamEnd>,
    pub closed: f64,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Stitch {
    pub id: u32,
    pub style: u32,
    pub spans: Vec<SeamEnd>,
    pub offset: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EdgeKind {
    #[default]
    Piping,
    Binding,
    Elastic,
    Tape,
    Bond,
    Press,
    Skive,
    Hem,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EdgeFinish {
    pub id: u32,
    pub kind: EdgeKind,
    pub spans: Vec<SeamEnd>,
    pub width: f64,
    pub ratio: f64,
    pub strength: f64,
    pub fabric: Option<u32>,
    pub generated: Vec<u32>,
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub layers: u32,
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Wind {
    pub enabled: bool,
    pub kind: String,
    pub origin: [f64; 3],
    pub direction: [f64; 3],
    pub strength: f64,
    pub decay: f64,
    pub turbulence: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Panel {
    pub id: u32,
    pub name: String,
    pub outline: Vec<Point>,
    pub inner: Vec<Inner>,
    pub position: [f64; 2],
    pub rotation: f64,
    pub mirror: bool,
    pub grain: f64,
    pub particle_distance: f64,
    pub layer: i32,
    pub seam_allowance: Option<SeamAllowance>,
    pub notches: Vec<Notch>,
    pub grain_line: Option<[[f64; 2]; 2]>,
    pub link: Option<PanelLink>,
    pub fabric: Option<u32>,
    pub place3d: Option<Place3D>,
    pub pressure: f64,
    pub state: PanelState,
    pub prints: Vec<Print>,
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "MeshStyle::is_auto")]
    pub mesh_style: MeshStyle,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<SectionPlace>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MeshStyle {
    #[default]
    Auto,
    Delaunay,
    Lattice,
}

impl MeshStyle {
    pub fn is_auto(&self) -> bool {
        *self == MeshStyle::Auto
    }
}

impl Panel {
    pub fn lattice(&self) -> bool {
        match self.mesh_style {
            MeshStyle::Lattice => true,
            MeshStyle::Delaunay => false,
            MeshStyle::Auto => self.inner.iter().any(|i| i.role == InnerRole::Fold && i.torsion > 0.0),
        }
    }
}

impl Default for Panel {
    fn default() -> Self {
        Panel {
            id: 0,
            name: String::new(),
            outline: Vec::new(),
            inner: Vec::new(),
            position: [0.0, 0.0],
            rotation: 0.0,
            mirror: false,
            grain: 0.0,
            particle_distance: 20.0,
            layer: 0,
            seam_allowance: None,
            notches: Vec::new(),
            grain_line: None,
            link: None,
            fabric: None,
            place3d: None,
            pressure: 0.0,
            state: PanelState::default(),
            prints: Vec::new(),
            tags: Vec::new(),
            mesh_style: MeshStyle::Auto,
            section: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PointKind {
    #[default]
    Corner,
    Curve,
    Smooth,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Point {
    pub p: [f64; 2],
    pub kind: PointKind,
    pub h_in: Option<[f64; 2]>,
    pub h_out: Option<[f64; 2]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InnerKind {
    #[default]
    Line,
    Polyline,
    Rectangle,
    Ellipse,
    Polygon,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Inner {
    pub id: u32,
    pub kind: InnerKind,
    pub points: Vec<Point>,
    pub closed: bool,
    pub fold_angle: f64,
    pub fold_strength: f64,
    pub role: InnerRole,
    #[serde(skip_serializing_if = "is_zero_f64")]
    pub torsion: f64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub earlier_fold: bool,
}

impl Inner {
    pub fn same_line(&self, other: &Inner) -> bool {
        self == other || Inner { earlier_fold: other.earlier_fold, ..self.clone() } == *other
    }
}

fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InnerRole {
    #[default]
    Shape,
    Fold,
    Dart,
    Reference,
}

impl Default for Inner {
    fn default() -> Self {
        Inner {
            id: 0,
            kind: InnerKind::Line,
            points: Vec::new(),
            closed: false,
            fold_angle: 180.0,
            fold_strength: 0.0,
            role: InnerRole::Shape,
            torsion: 0.0,
            earlier_fold: false,
        }
    }
}
