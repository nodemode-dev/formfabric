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

pub const LIBRARY: [Preset; 2] = [
    Preset { name: "MPFB2 Female", model: "mpfb2", sliders: &[("form", 1.0), ("age", 25.0), ("height", 159.0)] },
    Preset { name: "MPFB2 Male", model: "mpfb2", sliders: &[("form", -1.0), ("age", 25.0), ("height", 173.0)] },
];

pub fn preset(name: &str) -> Option<&'static Preset> {
    let key = name.trim().to_lowercase();
    LIBRARY.iter().find(|p| p.name.to_lowercase() == key)
}

impl Preset {
    pub fn shape(&self) -> BodyShape {
        BodyShape { pack: pack::record().version.clone(), model: self.model.into(), sliders: self.sliders.iter().map(|(k, v)| ((*k).to_string(), *v)).collect(), ..Default::default() }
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

fn raw_of(model: &BodyModel, e: &Evaluated, name: &str) -> Raw {
    let joints = e
        .joints
        .iter()
        .enumerate()
        .map(|(j, m)| {
            let (_, r, t) = m.to_scale_rotation_translation();
            RawJoint { name: model.joints[j].clone(), parent: model.parents[j].map(|p| p as u16), pos: t.to_array(), rot: math::qnorm(r.to_array()) }
        })
        .collect();
    let weights = (0..e.positions.len())
        .map(|v| {
            let mut w = [(0u16, 0.0f32); 4];
            let infl = model.influences_of(v);
            let sum: f32 = infl.iter().take(4).map(|x| x.1).sum();
            for (slot, (j, x)) in w.iter_mut().zip(infl.iter().take(4)) {
                *slot = (*j as u16, if sum > 0.0 { x / sum } else { 0.0 });
            }
            w
        })
        .collect();
    Raw {
        positions: e.positions.clone(),
        triangles: e.indices.as_chunks::<3>().0.to_vec(),
        joints,
        weights,
        colors: Vec::new(),
        unit_mm: Some(1000.0),
        label: Some(name.to_string()),
        meshes: Vec::new(),
    }
}

pub fn build(shape: &BodyShape, name: &str) -> Result<Body, String> {
    let s = shaped(shape)?;
    let e = evaluate(&s, &Pose::default())?;
    let options = ImportOptions { units: Units::Auto, up: math::IDENTITY, ground: true, name: Some(name.to_string()), leave_out: Vec::new() };
    let mut body = import::finish(raw_of(&s.model, &e, name), &options, name.to_string())?;
    body.shape = Some(BodyShape { pack: pack::record().version.clone(), ..shape.clone() });
    body.license = Some(licence(&shape.model).into());
    body.source = Some(format!("{}/{}", pack::top(), shape.model));
    Ok(body)
}

pub fn rebuild(body: &Body, shape: &BodyShape) -> Result<Body, String> {
    let mut next = build(shape, &body.name)?;
    next.id = body.id;
    next.pose = body.pose.clone();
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
    next.friction = body.friction;
    next.visible = body.visible;
    next.origin = body.origin.clone();
    next.colors = Vec::new();
    Ok(next)
}
