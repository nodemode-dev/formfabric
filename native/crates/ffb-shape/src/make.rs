use std::collections::BTreeMap;
use std::sync::Arc;

use ffb_body::import::{self, Options as ImportOptions, Raw, RawJoint, Units};
use ffb_body::{math, Body, BodyShape};
use frg_body::{BodyModel, Evaluated, Pose, SliderBody, SliderTable, SliderValues};

use crate::pack;

pub struct Preset {
    pub name: &'static str,
    pub model: &'static str,
    pub sliders: &'static [(&'static str, f32)],
}

/// The library bodies in the order they are offered; the first is the default when its pack is installed.
pub const LIBRARY: [Preset; 8] = [
    Preset { name: "Blender Female", model: "body-female-realistic", sliders: &[] },
    Preset { name: "Blender Male", model: "body-male-realistic", sliders: &[] },
    Preset { name: "Blender Female, stylized", model: "body-female-stylized", sliders: &[] },
    Preset { name: "Blender Male, stylized", model: "body-male-stylized", sliders: &[] },
    Preset { name: "MPFB2 Female", model: "mpfb2", sliders: &[("form", 1.0), ("age", 25.0), ("height", 159.0)] },
    Preset { name: "MPFB2 Male", model: "mpfb2", sliders: &[("form", -1.0), ("age", 25.0), ("height", 173.0)] },
    Preset { name: "MHR Female", model: "mhr-lod1", sliders: &[("form", 1.0), ("age", 25.0), ("height", 159.0)] },
    Preset { name: "MHR Male", model: "mhr-lod1", sliders: &[("form", -1.0), ("age", 25.0), ("height", 173.0)] },
];

/// The bases a body can be evaluated on, with their display names: MPFB2 (CC0) and MHR at two levels of detail
/// (Apache-2.0). One slider table drives them all; they do not measure alike at the same values.
pub const BASES: [(&str, &str); 3] = [("mpfb2", "MPFB2"), ("mhr-lod1", "MHR"), ("mhr-lod0", "MHR, fine mesh")];

/// The preset library bodies that exist only in the pack (no bundled file): every preset not on MPFB2.
pub fn pack_only() -> impl Iterator<Item = &'static Preset> {
    LIBRARY.iter().filter(|p| p.model != "mpfb2")
}

pub fn preset(name: &str) -> Option<&'static Preset> {
    let key = name.trim().to_lowercase();
    LIBRARY.iter().find(|p| p.name.to_lowercase() == key)
}

/// The pack a base's bodies come from: bodies, or one of `store::NAMES`.
pub fn pack_of(model: &str) -> &'static str {
    if crate::blender::is(model) {
        "basemeshes"
    } else {
        "bodies"
    }
}

pub fn pack_title(model: &str) -> &'static str {
    match pack_of(model) {
        "bodies" => "form3d body",
        name => crate::store::title(name),
    }
}

/// Whether the pack a base needs is installed.
pub fn available(model: &str) -> bool {
    match pack_of(model) {
        "bodies" => pack::installed(),
        name => crate::store::installed(name),
    }
}

/// Whether a base has body sliders and pinned tapes.
pub fn has_sliders(model: &str) -> bool {
    pack::MODEL_NAMES.contains(&model)
}

fn version_of(model: &str) -> String {
    match pack_of(model) {
        "bodies" => pack::record().version.clone(),
        name => crate::store::record(name).map(|r| r.version.clone()).unwrap_or_default(),
    }
}

impl Preset {
    pub fn shape(&self) -> BodyShape {
        BodyShape { pack: version_of(self.model), model: self.model.into(), sliders: self.sliders.iter().map(|(k, v)| ((*k).to_string(), *v)).collect(), ..Default::default() }
    }
}

pub fn licence(model: &str) -> &'static str {
    if model.starts_with("mhr") {
        "Apache-2.0"
    } else {
        "CC0-1.0"
    }
}

pub struct Shaped {
    pub model: Arc<BodyModel>,
    pub table: Arc<SliderTable>,
    pub body: SliderBody,
    pub prior: frg_body::Shape,
    pub fit: Option<frg_measure::Solved>,
}

/// What a base without sliders says when one is asked of it.
pub fn no_sliders(model: &str) -> String {
    let name = LIBRARY.iter().find(|p| p.model == model).map_or(model, |p| p.name);
    format!("{name} comes at one size: it has no body sliders, pinned tapes or soft tissue. It has measurements, stances, library poses, motion clips, hair and accessories; choose an MHR or MPFB2 body to change a shape")
}

pub fn check_sliders(table: &SliderTable, sliders: &BTreeMap<String, f32>) -> Result<(), String> {
    for (id, v) in sliders {
        let (base, side) = match id.split_once('.') {
            Some((b, s)) => (b, Some(s)),
            None => (id.as_str(), None),
        };
        let def = table.slider(base).ok_or_else(|| format!("there is no body slider {id}; shape.get lists them"))?;
        if let Some(s) = side {
            if !def.sides || !(s == "left" || s == "right") {
                return Err(format!("{base} has no {s} side"));
            }
        }
        if !v.is_finite() || *v < def.min || *v > def.max {
            return Err(format!("{id} must be from {} to {} (stored units)", def.min, def.max));
        }
    }
    Ok(())
}

pub fn shaped(shape: &BodyShape) -> Result<Shaped, String> {
    if !has_sliders(&shape.model) {
        return Err(no_sliders(&shape.model));
    }
    let model = pack::model(&shape.model)?;
    let table = pack::sliders()?;
    check_sliders(&table, &shape.sliders)?;
    let mut values = SliderValues::default();
    for (k, v) in &shape.sliders {
        values.set(k, *v);
    }
    let mut body = table.apply(&model, &values)?;
    let prior = body.shape.clone();
    let mut fit = None;
    if !shape.pins.is_empty() {
        let measurer = frg_measure::Measurer::new(&model, &prior)?;
        let mut pins: BTreeMap<String, f32> = shape.pins.iter().map(|(k, v)| (k.clone(), (*v / 10.0) as f32)).collect();
        pins.entry("height".into()).or_insert(body.height_m * 100.0);
        let solved = measurer.solve(&prior, &pins, &frg_measure::SolveOptions::default())?;
        body.shape = solved.shape.clone();
        if let Some(h) = solved.height_m {
            body.height_m = h;
        }
        fit = Some(solved);
    }
    Ok(Shaped { model, table, body, prior, fit })
}

pub struct Tapes {
    pub readings: Vec<frg_measure::Reading>,
    pub lines: Vec<(String, Vec<[f32; 3]>)>,
}

pub fn tapes(s: &Shaped) -> Result<Tapes, String> {
    let measurer = frg_measure::Measurer::new(&s.model, &s.prior)?;
    let readings = measurer.measure(&s.body.shape, Some(s.body.height_m))?;
    let lines = measurer.polylines(&s.body.shape, Some(s.body.height_m))?.into_iter().map(|(n, pts)| (n, pts.into_iter().map(|p| (p * 1000.0).to_array()).collect())).collect();
    Ok(Tapes { readings, lines })
}

pub fn tape_names() -> Vec<String> {
    frg_measure::default_names()
}

pub fn evaluate(s: &Shaped, pose: &Pose) -> Result<Evaluated, String> {
    s.model.evaluate(&s.body.shape, pose, &s.body.options())
}

/// Sample poses for the four-influence reduction: 24 poses, every joint turned up to 40 degrees, seed 7 (the
/// settings frg-weights measured its reduction with).
const REDUCE_POSES: usize = 24;
const REDUCE_DEGREES: f32 = 40.0;
const REDUCE_SEED: u64 = 7;

/// How the skin was brought to four influences per vertex.
#[derive(Debug, Clone, Default)]
pub struct Reduction {
    pub vertices: usize,
    pub mean_error_mm: f32,
    pub max_error_mm: f32,
}

/// One vertex's four (joint, weight) influences.
pub type Four = [(u16, f32); 4];

fn top_four(model: &BodyModel, v: usize) -> Four {
    let mut w = [(0u16, 0.0f32); 4];
    let infl = model.influences_of(v);
    let sum: f32 = infl.iter().take(4).map(|x| x.1).sum();
    for (slot, (j, x)) in w.iter_mut().zip(infl.iter().take(4)) {
        *slot = (*j as u16, if sum > 0.0 { x / sum } else { 0.0 });
    }
    w
}

/// Four influences per body vertex. Vertices with more than four take frg-weights' exact reduction (the
/// non-negative weights on at most four of their own influences that best reproduce the full skin over sample
/// poses) on the shaped body's rigged document, mapped back to body vertices through the seam map; the rest keep
/// their weights, normalised.
pub fn weights(s: &Shaped, count: usize) -> Result<(Vec<Four>, Reduction), String> {
    let mut out: Vec<Four> =(0..count).map(|v| top_four(&s.model, v)).collect();
    if !(0..count).any(|v| s.model.influences_of(v).len() > 4) {
        return Ok((out, Reduction::default()));
    }
    let doc = s.model.rigged(&s.body.shape, &s.body.options())?;
    let poses = frg_weights::four::sample_poses(&doc, REDUCE_POSES, REDUCE_DEGREES, REDUCE_SEED)?;
    let reduced = frg_weights::four::reduce(&doc, 0, &poses, &frg_weights::four::ReduceOptions::default())?;
    let mut done = vec![false; count];
    for (i, (v, _)) in s.model.seam_map().iter().enumerate() {
        let v = *v as usize;
        if v >= count || done[v] || s.model.influences_of(v).len() <= 4 {
            continue;
        }
        let (j, w) = (reduced.skin.joints[i], reduced.skin.weights[i]);
        out[v] = [(j[0], w[0]), (j[1], w[1]), (j[2], w[2]), (j[3], w[3])];
        done[v] = true;
    }
    Ok((out, Reduction { vertices: done.iter().filter(|d| **d).count(), mean_error_mm: reduced.mean_error * 1000.0, max_error_mm: reduced.max_error * 1000.0 }))
}

/// The reduction a body of this shape gets at rest, for reports.
pub fn reduction(s: &Shaped) -> Result<Reduction, String> {
    let e = evaluate(s, &Pose::default())?;
    Ok(weights(s, e.positions.len())?.1)
}

fn raw_of(s: &Shaped, e: &Evaluated, name: &str) -> Result<Raw, String> {
    let model = &s.model;
    let joints = e
        .joints
        .iter()
        .enumerate()
        .map(|(j, m)| {
            let (_, r, t) = m.to_scale_rotation_translation();
            RawJoint { name: model.joints[j].clone(), parent: model.parents[j].map(|p| p as u16), pos: t.to_array(), rot: math::qnorm(r.to_array()) }
        })
        .collect();
    let (weights, _) = weights(s, e.positions.len())?;
    Ok(Raw {
        positions: e.positions.clone(),
        triangles: e.indices.as_chunks::<3>().0.to_vec(),
        joints,
        weights,
        colors: Vec::new(),
        unit_mm: Some(1000.0),
        label: Some(name.to_string()),
        meshes: Vec::new(),
    })
}

pub fn build(shape: &BodyShape, name: &str) -> Result<Body, String> {
    if crate::blender::is(&shape.model) {
        let options = ImportOptions { units: Units::M, up: math::IDENTITY, ground: false, name: Some(name.to_string()), leave_out: Vec::new() };
        let mut body = import::finish(crate::blender::based(&shape.model)?.raw.clone(), &options, name.to_string())?;
        body.shape = Some(BodyShape { pack: version_of(&shape.model), ..shape.clone() });
        body.license = Some(licence(&shape.model).into());
        body.source = Some(format!("{}/{}", crate::store::top("basemeshes"), shape.model));
        return Ok(body);
    }
    let s = shaped(shape)?;
    let e = evaluate(&s, &Pose::default())?;
    let options = ImportOptions { units: Units::Auto, up: math::IDENTITY, ground: true, name: Some(name.to_string()), leave_out: Vec::new() };
    let mut body = import::finish(raw_of(&s, &e, name)?, &options, name.to_string())?;
    body.shape = Some(BodyShape { pack: pack::record().version.clone(), ..shape.clone() });
    body.license = Some(licence(&shape.model).into());
    body.source = Some(format!("{}/{}", pack::top(), shape.model));
    Ok(body)
}

pub fn rebuild(body: &Body, shape: &BodyShape) -> Result<Body, String> {
    let mut next = build(shape, &body.name)?;
    next.id = body.id;
    next.pose = body.pose.iter().filter(|(k, _)| next.joints.iter().any(|j| &j.name == *k)).map(|(k, v)| (k.clone(), *v)).collect();
    next.pose_offset = body.pose_offset;
    if shape.stance.is_some() {
        let st = crate::posing::solve(shape, crate::posing::state_of(shape)?)?;
        next.pose = st.pose;
        next.pose_offset = st.offset;
        if st.lowest {
            crate::posing::ground(&mut next);
        }
    }
    next.skin_offset = body.skin_offset;
    next.tissue = body.tissue.clone();
    next.accessories = body.accessories.clone();
    next.look = body.look.clone();
    next.wear = body.wear.clone();
    next.friction = body.friction;
    next.visible = body.visible;
    next.origin = body.origin.clone();
    next.colors = Vec::new();
    Ok(next)
}
