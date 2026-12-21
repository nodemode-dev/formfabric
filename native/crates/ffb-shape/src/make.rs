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
        BodyShape { pack: pack::record().version.clone(), model: self.model.into(), sliders: self.sliders.iter().map(|(k, v)| ((*k).to_string(), *v)).collect() }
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
    let body = table.apply(&model, &values)?;
    Ok(Shaped { model, table, body })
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
    next.skin_offset = body.skin_offset;
    next.friction = body.friction;
    next.visible = body.visible;
    next.origin = body.origin.clone();
    next.colors = Vec::new();
    Ok(next)
}
