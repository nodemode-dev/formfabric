use std::f64::consts::TAU;

use ffb_pattern::generate::{self, GenSkirt, SkirtKind, SkirtSpec};
use ffb_pattern::sew::{next_pleat_stitch_id, next_seam_id};
use ffb_pattern::{GatherKind, GatherProfile, GeneratorRecord, Panel, Place3D, PleatStitch, Seam, SeamEnd, SeamFold};
use serde_json::{json, Map, Value};

use crate::sample_cmds::Info;
use crate::{CommandError, Session};

const STEP: f64 = 5.0;
const CLEARANCE: f64 = 12.0;
const PAPER_GAP: f64 = 60.0;
const MAX_SLOPE: f64 = 0.97;

pub(crate) const OVERRIDES: [&str; 13] = ["waist", "hip", "hip_depth", "length", "ease", "flare", "gores", "pleats", "depth", "ratio", "open", "band", "particle_distance"];

pub(crate) fn bad(message: impl Into<String>) -> CommandError {
    CommandError::new("bad_args", message)
}

pub(crate) fn body_index(s: &Session, body: Option<u32>) -> Option<usize> {
    match body {
        Some(id) => s.bodies.iter().position(|b| b.id == id),
        None => (!s.bodies.is_empty()).then_some(0),
    }
}

pub(crate) fn spec_for(s: &Session, params: &Value, body: Option<usize>) -> Result<(SkirtSpec, Value), CommandError> {
    let kind = params.get("kind").and_then(Value::as_str).and_then(SkirtKind::parse).ok_or_else(|| bad(format!("kind must be one of {}", SkirtKind::NAMES.join(", "))))?;
    let mut spec = SkirtSpec { kind, ..SkirtSpec::default() };
    let mut measured = Map::new();
    if let Some(info) = body.and_then(|i| Info::new(&s.bodies[i])) {
        let (w, h) = (info.measure("waist"), info.measure("hip"));
        if w > 0.0 {
            spec.waist = w;
        }
        if h > 0.0 {
            spec.hip = h;
        }
        spec.hip_depth = (info.y_waist - info.y_hip).max(80.0);
        spec.length = (info.y_waist - info.y_knee).max(200.0);
        for (k, v) in [("waist", spec.waist), ("hip", spec.hip), ("hip_depth", spec.hip_depth), ("length", spec.length)] {
            measured.insert(k.into(), json!((v * 10.0).round() / 10.0));
        }
    } else if !["waist", "hip", "length"].iter().all(|k| params.get(*k).is_some()) {
        return Err(bad("without a body give waist, hip and length"));
    }
    let num = |k: &str| params.get(k).and_then(Value::as_f64);
    for key in OVERRIDES {
        let Some(v) = num(key) else { continue };
        match key {
            "waist" => spec.waist = v,
            "hip" => spec.hip = v,
            "hip_depth" => spec.hip_depth = v,
            "length" => spec.length = v,
            "ease" => spec.ease = v,
            "flare" => spec.flare = v,
            "gores" => spec.gores = v as u32,
            "pleats" => spec.pleats = v as u32,
            "depth" => spec.depth = v,
            "ratio" => spec.ratio = v,
            "open" => spec.open = v,
            "band" => spec.band = v,
            _ => spec.particle_distance = v,
        }
    }
    Ok((spec, Value::Object(measured)))
}

fn layout(panels: &[Panel], keep: &[Option<[f64; 2]>]) -> Vec<[f64; 2]> {
    let mut x = 0.0;
    panels
        .iter()
        .zip(keep)
        .map(|(p, kept)| {
            let b = ffb_pattern::path::bounds(&p.outline, true).unwrap_or([[0.0, 0.0], [0.0, 0.0]]);
            let at = kept.unwrap_or([x - b[0][0], -b[1][1]]);
            x += b[1][0] - b[0][0] + PAPER_GAP;
            at
        })
        .collect()
}

pub(crate) struct Installed {
    pub panels: Vec<u32>,
    pub seams: Vec<u32>,
    pub stitches: Vec<u32>,
}

pub(crate) fn install(s: &mut Session, gen: &GenSkirt, old: Option<&GeneratorRecord>) -> Installed {
    let g = &mut s.garment;
    if let Some(rec) = old {
        g.seams.retain(|x| !rec.seams.contains(&x.id));
        g.pleat_stitches.retain(|x| !rec.stitches.contains(&x.id));
    }
    let reuse: Vec<u32> = old.map(|r| r.panels.iter().copied().filter(|id| g.panels.iter().any(|p| p.id == *id)).collect()).unwrap_or_default();
    let mut next = g.next_id();
    let mut fresh = || {
        next += 1;
        next - 1
    };
    let mut made: Vec<Panel> = Vec::new();
    let mut kept: Vec<Option<[f64; 2]>> = Vec::new();
    for (i, gp) in gen.panels.iter().enumerate() {
        let id = reuse.get(i).copied().unwrap_or_else(&mut fresh);
        let previous = g.panels.iter().find(|p| p.id == id);
        kept.push(previous.map(|p| p.position));
        let inner = gp.inner.iter().map(|line| ffb_pattern::Inner { id: fresh(), ..line.clone() }).collect();
        let base = previous.cloned().unwrap_or_default();
        made.push(Panel { id, name: gp.name.clone(), outline: gp.outline.clone(), inner, particle_distance: gen.spec.particle_distance, place3d: None, notches: Vec::new(), link: None, ..base });
    }
    let at = layout(&made, &kept);
    for (p, pos) in made.iter_mut().zip(at) {
        p.position = pos;
    }
    let ids: Vec<u32> = made.iter().map(|p| p.id).collect();
    let dropped: Vec<u32> = reuse.iter().copied().filter(|id| !ids.contains(id)).collect();
    g.panels.retain(|p| !dropped.contains(&p.id));
    for p in made {
        match g.panels.iter().position(|q| q.id == p.id) {
            Some(i) => g.panels[i] = p,
            None => g.panels.push(p),
        }
    }
    let pleated = matches!(gen.spec.kind, SkirtKind::Knife | SkirtKind::Box);
    let mut seam_ids = Vec::new();
    for gs in &gen.seams {
        let end = |sp: &generate::GenSpan| SeamEnd { panel: ids[sp.panel], inner: None, segment: sp.segment, t0: sp.t0, t1: sp.t1 };
        let gather = gs.gather.then_some(GatherProfile { profile: if pleated { GatherKind::Pleat } else { GatherKind::Soft }, open: gen.spec.open });
        let seam = Seam { id: next_seam_id(g), a: gs.a.iter().map(end).collect(), b: gs.b.iter().map(end).collect(), reversed: gs.reversed, fold: SeamFold::Turned, ratio: gs.ratio, gather, ..Seam::default() };
        seam_ids.push(seam.id);
        g.seams.push(seam);
    }
    let mut stitch_ids = Vec::new();
    for (pi, a, b) in &gen.stitches {
        let id = next_pleat_stitch_id(g);
        g.pleat_stitches.push(PleatStitch { id, panel: ids[*pi], at: *a, to: *b, stiffness: 0.5 });
        stitch_ids.push(id);
    }
    ffb_pattern::sew::prune(g);
    Installed { panels: ids, seams: seam_ids, stitches: stitch_ids }
}

fn body_radius(info: &Info, y: f64, centre: [f64; 2]) -> f64 {
    let ring = info.ring(y);
    ring.r
        .iter()
        .enumerate()
        .map(|(k, r)| {
            let th = TAU * k as f64 / ring.r.len() as f64;
            let p = [ring.c[0] + r * th.sin() - centre[0], ring.c[1] + r * th.cos() - centre[1]];
            (p[0] * p[0] + p[1] * p[1]).sqrt()
        })
        .fold(0.0, f64::max)
}

pub(crate) fn place(s: &mut Session, gen: &GenSkirt, ids: &[u32], body: usize) -> Result<usize, CommandError> {
    let info = Info::new(&s.bodies[body]).ok_or_else(|| CommandError::new("invalid_geometry", "this body has no skeleton to place a skirt on"))?;
    let centre = info.ring(info.y_hip).c;
    let top = info.y_waist;
    let reach = gen.spec.length + 2.0 * STEP;
    let n = (reach / STEP).ceil() as usize + 1;
    let mut ys = vec![top; n];
    let mut rs = vec![0.0; n];
    let iso = |v: f64| generate::circumference(gen, v) / TAU;
    rs[0] = iso(0.0).max(body_radius(&info, top, centre) + CLEARANCE);
    for k in 1..n {
        let v = k as f64 * STEP;
        let guess = ys[k - 1] - STEP;
        rs[k] = iso(v).max(body_radius(&info, guess, centre) + CLEARANCE);
        let slope = ((rs[k] - rs[k - 1]) / STEP).clamp(-MAX_SLOPE, MAX_SLOPE);
        ys[k] = ys[k - 1] - STEP * (1.0 - slope * slope).sqrt();
    }
    let lookup = |v: f64| -> (f64, f64) {
        if v <= 0.0 {
            return (top - v, rs[0]);
        }
        let f = (v / STEP).min((n - 1) as f64);
        let i = (f.floor() as usize).min(n - 2);
        let w = f - i as f64;
        (ys[i] + (ys[i + 1] - ys[i]) * w, rs[i] + (rs[i + 1] - rs[i]) * w)
    };
    let band_radius = gen.band.map(|b| gen.panels[b].wrap.width(0.0) / TAU).unwrap_or(rs[0]).max(rs[0]);
    let mut placed = 0;
    for (gi, id) in ids.iter().enumerate() {
        let Some(index) = s.garment.index_of(*id) else { continue };
        let panel = s.garment.panels[index].clone();
        let built = s.mesh.ensure(&panel, false).built.map_err(|e| CommandError::new("invalid_geometry", format!("panel {id} cannot be meshed: {e}")))?;
        let pose: Vec<[f32; 3]> = built
            .mesh
            .positions
            .iter()
            .map(|p| {
                let (phi, v, off) = generate::wrap_point(gen, gi, *p);
                let (y, r) = lookup(v);
                let r = if Some(gi) == gen.band { band_radius } else { r } + off;
                [(centre[0] + r * phi.sin()) as f32, y as f32, (centre[1] + r * phi.cos()) as f32]
            })
            .collect();
        placed += pose.len();
        s.garment.panels[index].place3d = Some(Place3D { origin: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], bend: 0.0, pose: Some(pose) });
    }
    Ok(placed)
}

pub(crate) fn report(gen: &GenSkirt, measured: &Value) -> Value {
    json!({
        "title": gen.title,
        "spec": gen.spec,
        "measured": measured,
        "particles": gen.particles.round(),
        "warnings": gen.warnings,
        "waist_circumference": generate::circumference(gen, 0.0),
        "hem_circumference": generate::circumference(gen, gen.spec.length),
    })
}
