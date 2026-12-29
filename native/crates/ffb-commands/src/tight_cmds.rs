//! Tight garments: tubes cut from a body's skin (stockings, leggings, sleeves, a bodysuit's torso). Each panel
//! is unrolled from rings of skin across the region, so its top and bottom are whole rings and its one seam
//! closes it into a tube; it is placed on a shell offset from the skin by the fabric's clearance, bounded where
//! another body surface is near; its width at each ring is the bounded shell girth times (1 + ease), with the
//! ease a contact ring cannot take carried one ring outward; and its open ends are contact bands whose tensile
//! compliance grows with strain in the solver.

use ffb_body::tube::{self, Options, Tube, REGIONS};
use ffb_pattern::sew::next_seam_id;
use ffb_pattern::{Panel, Place3D, Point, Seam, SeamEnd, SeamFold, TightFit, TightRing};
use serde_json::{json, Value};

use crate::{Command, CommandError, Edit, Group, Session, READ, SET, WRITE};

const SPACING: f32 = 20.0;
const COLUMNS: usize = 48;
const MIN_EASE: f64 = -0.45;
const PAPER_GAP: f64 = 60.0;
/// Beyond the solver's collision offset, so the cut starts clear of it.
const STANDOFF_MARGIN: f32 = 0.5;

fn bad(message: impl Into<String>) -> CommandError {
    CommandError::new("bad_args", message)
}

fn geometry(e: String) -> CommandError {
    CommandError::new("invalid_geometry", e)
}

fn num(a: &Value, key: &str, default: f64, lo: f64, hi: f64) -> Result<f64, CommandError> {
    match a.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => {
            let x = v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| bad(format!("{key} must be a number")))?;
            if x < lo || x > hi {
                return Err(bad(format!("{key} must be from {lo} to {hi}")));
            }
            Ok(x)
        }
    }
}

struct Cut {
    outline: Vec<Point>,
    seam_a: Vec<usize>,
    seam_b: Vec<usize>,
    widths: Vec<f64>,
    depth: Vec<f64>,
    rings: Vec<TightRing>,
}

/// The panel unrolled from the rings: ring k sits `depth[k]` below the top (the mean distance between
/// neighbouring rings' shell points), `widths[k]` wide, centred on x = 0, so the seam runs down both sides.
fn unroll(t: &Tube, ease: f64) -> Cut {
    let n = t.rings.len();
    let mut e = vec![ease; n];
    if ease < 0.0 {
        for k in 0..n {
            let r = &t.rings[k];
            let share = if r.bounded_girth > 0.0 { f64::from(r.bounded_length / r.bounded_girth) } else { 0.0 };
            if share > 0.0 {
                let carried = ease * share;
                e[k] -= carried;
                if k + 1 < n {
                    e[k + 1] = (e[k + 1] + carried).max(MIN_EASE);
                }
            }
        }
    }
    let widths: Vec<f64> = t.rings.iter().zip(&e).map(|(r, x)| f64::from(r.bounded_girth) * (1.0 + x)).collect();
    let mut depth = vec![0.0f64; n];
    for k in 1..n {
        let (a, b) = (&t.rings[k - 1].shell, &t.rings[k].shell);
        let mean = a.iter().zip(b).map(|(p, q)| f64::from(ffb_body::math::length(ffb_body::math::sub(*q, *p)))).sum::<f64>() / a.len().max(1) as f64;
        depth[k] = depth[k - 1] + mean;
    }
    let corner = |x: f64, y: f64| Point { p: [x, y], ..Point::default() };
    let last = n - 1;
    let mut outline = vec![corner(-widths[0] / 2.0, 0.0), corner(widths[0] / 2.0, 0.0)];
    for k in 1..n {
        outline.push(corner(widths[k] / 2.0, -depth[k]));
    }
    outline.push(corner(-widths[last] / 2.0, -depth[last]));
    for k in (1..last).rev() {
        outline.push(corner(-widths[k] / 2.0, -depth[k]));
    }
    let seam_a: Vec<usize> = (1..=last).collect();
    let seam_b: Vec<usize> = (last + 2..=2 * last + 1).collect();
    let rings = t
        .rings
        .iter()
        .zip(&e)
        .zip(&widths)
        .map(|((r, x), w)| TightRing {
            at: (f64::from(r.at) * 10.0).round() / 10.0,
            skin: (f64::from(r.skin_girth) * 10.0).round() / 10.0,
            shell: (f64::from(r.shell_girth) * 10.0).round() / 10.0,
            bounded: (f64::from(r.bounded_girth) * 10.0).round() / 10.0,
            ease: (x * 1000.0).round() / 1000.0,
            width: (w * 10.0).round() / 10.0,
            contact: r.contact,
        })
        .collect();
    Cut { outline, seam_a, seam_b, widths, depth, rings }
}

/// Where a panel point sits on the shell: by depth between two rings, by its share of the width around them.
fn place_point(t: &Tube, c: &Cut, p: [f64; 2]) -> [f32; 3] {
    let n = t.rings.len();
    let s = (-p[1]).clamp(0.0, c.depth[n - 1]);
    let mut k = 0;
    while k + 2 < n && c.depth[k + 1] < s {
        k += 1;
    }
    let span = (c.depth[k + 1] - c.depth[k]).max(1.0e-9);
    let f = ((s - c.depth[k]) / span).clamp(0.0, 1.0) as f32;
    let w = c.widths[k] + (c.widths[k + 1] - c.widths[k]) * f64::from(f);
    let u = (p[0] / w.max(1.0e-9) + 0.5).clamp(0.0, 1.0) as f32;
    let around = |r: &tube::Ring| {
        let m = r.placed.len();
        let col = u * m as f32;
        let j = (col.floor() as usize).min(m);
        let g = col - j as f32;
        ffb_body::math::lerp(r.placed[j % m], r.placed[(j + 1) % m], g)
    };
    ffb_body::math::lerp(around(&t.rings[k]), around(&t.rings[k + 1]), f)
}

struct Settings {
    body: usize,
    region: String,
    options: Options,
    ease: f64,
    band: f64,
    softening: f64,
}

fn body_of(s: &Session, a: &Value, fallback: Option<u32>) -> Result<usize, CommandError> {
    match a.get("body").and_then(Value::as_u64).map(|x| x as u32).or(fallback) {
        Some(id) => s.bodies.iter().position(|b| b.id == id).ok_or_else(|| CommandError::new("not_found", format!("no body with id {id}"))),
        None => s.bodies.iter().position(|b| b.visible).ok_or_else(|| CommandError::new("not_found", "there are no bodies; use body.load_default")),
    }
}

fn clearance_default(s: &Session, fabric: Option<u32>) -> f64 {
    let wanted = fabric.or(s.garment.default_fabric);
    wanted.and_then(|id| s.garment.fabrics.iter().find(|f| f.id == id)).map(|f| f.physical.thickness).filter(|t| *t > 0.0).unwrap_or(0.3)
}

fn settings(s: &Session, a: &Value, old: Option<&TightFit>, fabric: Option<u32>) -> Result<Settings, CommandError> {
    let body = body_of(s, a, old.map(|o| o.body))?;
    let region = match (a.get("region").and_then(Value::as_str), old) {
        (Some(r), _) => r.to_string(),
        (None, Some(o)) => o.region.clone(),
        (None, None) => return Err(bad(format!("region must be one of {}", REGIONS.join(", ")))),
    };
    if !REGIONS.contains(&region.as_str()) {
        return Err(bad(format!("region must be one of {}", REGIONS.join(", "))));
    }
    let torso = region == "torso";
    let ease = num(a, "ease", old.map_or(if torso { -0.10 } else { -0.20 }, |o| o.ease), -0.4, 0.1)?;
    let clearance = num(a, "clearance", old.map_or_else(|| clearance_default(s, fabric), |o| o.clearance), 0.0, 5.0)?;
    let drop = num(a, "drop", old.map_or(20.0, |o| o.drop), 0.0, 150.0)?;
    let length = match a.get("length") {
        Some(Value::Null) => None,
        Some(_) => Some(num(a, "length", 0.0, 50.0, 2000.0)?),
        None => old.and_then(|o| o.length),
    };
    let band = num(a, "band", old.map_or(25.0, |o| o.band), 0.0, 150.0)?;
    let softening = num(a, "softening", old.map_or(2.0, |o| o.softening), 0.0, 20.0)?;
    let solver = s.sim.params.lock().map(|p| p.skin_offset).unwrap_or(3.0);
    let standoff = solver.max(s.bodies[body].skin_offset as f32).max(0.0) + STANDOFF_MARGIN;
    let options = Options { drop: drop as f32, length: length.map(|l| l as f32), clearance: clearance as f32, standoff, spacing: SPACING, columns: COLUMNS };
    Ok(Settings { body, region, options, ease, band, softening })
}

fn title(region: &str) -> &'static str {
    match region {
        "leg_left" => "Tight Leg Left",
        "leg_right" => "Tight Leg Right",
        "arm_left" => "Tight Sleeve Left",
        "arm_right" => "Tight Sleeve Right",
        _ => "Tight Torso",
    }
}

/// Where a new panel `half` mm either side of x = 0 and hanging down from y = 0 goes on the paper: clear of every
/// panel there, to their right, its top level with the highest.
fn paper_spot(s: &Session, half: f64) -> [f64; 2] {
    let boxes: Vec<[[f64; 2]; 2]> = s.garment.panels.iter().filter_map(|p| ffb_pattern::path::bounds(&p.outline, true).map(|b| [[p.position[0] + b[0][0], p.position[1] + b[0][1]], [p.position[0] + b[1][0], p.position[1] + b[1][1]]])).collect();
    let right = boxes.iter().map(|b| b[1][0]).fold(None, |m: Option<f64>, x| Some(m.map_or(x, |m| m.max(x))));
    let top = boxes.iter().map(|b| b[1][1]).fold(None, |m: Option<f64>, y| Some(m.map_or(y, |m| m.max(y))));
    [right.map_or(0.0, |r| r + PAPER_GAP + half), top.unwrap_or(0.0)]
}

/// Cuts (or cuts again) one panel and its seam; returns the record. The garment is changed in place.
fn install(s: &mut Session, st: &Settings, panel: Option<u32>, a: &Value) -> Result<(TightFit, Tube), CommandError> {
    let t = tube::tube(&s.bodies[st.body], &st.region, &st.options).map_err(geometry)?;
    let c = unroll(&t, st.ease);
    if c.widths.iter().any(|w| *w <= 1.0) {
        return Err(geometry("the cut would have a ring with no width; ease is too small".into()));
    }
    let fabric = a.get("fabric").and_then(Value::as_u64).map(|f| f as u32);
    if let Some(f) = fabric {
        if !s.garment.fabrics.iter().any(|x| x.id == f) {
            return Err(CommandError::new("not_found", format!("no fabric with id {f}")));
        }
    }
    let id = match panel {
        Some(id) => id,
        None => s.garment.next_id(),
    };
    let spot = paper_spot(s, c.widths.iter().copied().fold(0.0, f64::max) / 2.0);
    let index = s.garment.index_of(id);
    let base = index.map(|i| s.garment.panels[i].clone()).unwrap_or_else(|| Panel { name: a.get("name").and_then(Value::as_str).unwrap_or(title(&st.region)).to_string(), position: spot, ..Panel::default() });
    let mut made = Panel { id, outline: c.outline.clone(), inner: Vec::new(), notches: Vec::new(), place3d: None, link: None, section: None, ..base };
    if let Some(f) = fabric {
        made.fabric = Some(f);
    }
    if let Some(name) = a.get("name").and_then(Value::as_str) {
        crate::args::clean_name("name", name)?;
        made.name = name.to_string();
    }
    match index {
        Some(i) => s.garment.panels[i] = made.clone(),
        None => s.garment.panels.push(made.clone()),
    }
    let built = s.mesh.ensure(&made, false).built.map_err(|e| geometry(format!("the cut panel cannot be meshed: {e}")))?;
    let pose: Vec<[f32; 3]> = built.mesh.positions.iter().map(|p| place_point(&t, &c, *p)).collect();
    let i = s.garment.index_of(id).unwrap_or(0);
    s.garment.panels[i].place3d = Some(Place3D { origin: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], bend: 0.0, pose: Some(pose) });
    let old_seam = s.garment.tight.iter().find(|f| f.panel == id).map(|f| f.seam);
    if let Some(sid) = old_seam {
        s.garment.seams.retain(|x| x.id != sid);
    }
    let end = |seg: usize| SeamEnd { panel: id, inner: None, segment: seg, t0: 0.0, t1: 1.0 };
    let seam = Seam { id: next_seam_id(&s.garment), a: c.seam_a.iter().map(|k| end(*k)).collect(), b: c.seam_b.iter().map(|k| end(*k)).collect(), reversed: true, fold: SeamFold::Turned, ratio: 1.0, ..Seam::default() };
    let seam_id = seam.id;
    s.garment.seams.push(seam);
    let fit = TightFit {
        panel: id,
        seam: seam_id,
        body: s.bodies[st.body].id,
        region: st.region.clone(),
        drop: f64::from(st.options.drop),
        length: st.options.length.map(f64::from),
        ease: st.ease,
        clearance: f64::from(st.options.clearance),
        band: st.band,
        softening: st.softening,
        rings: c.rings,
    };
    s.garment.tight.retain(|f| f.panel != id);
    s.garment.tight.push(fit.clone());
    Ok((fit, t))
}

fn report(fit: &TightFit, rings: bool) -> Value {
    let contact: u32 = fit.rings.iter().map(|r| r.contact).sum();
    let bounded_rings = fit.rings.iter().filter(|r| r.contact > 0).count();
    let length = fit.rings.last().map_or(0.0, |r| r.at);
    let mut out = json!({
        "panel": fit.panel, "seam": fit.seam, "body": fit.body, "region": fit.region,
        "ease": fit.ease, "clearance_mm": fit.clearance, "drop_mm": fit.drop, "length_mm": length,
        "band_mm": fit.band, "softening": fit.softening,
        "top_girth_mm": fit.rings.first().map(|r| r.skin), "bottom_girth_mm": fit.rings.last().map(|r| r.skin),
        "bounded_rings": bounded_rings, "bounded_points": contact,
    });
    if rings {
        out["rings"] = json!(fit.rings);
    }
    out
}

/// The reply for a cut, with a note when the solver preset is too light to hold an undersized tube.
fn cut_reply(s: &Session, fit: &TightFit, a: &Value) -> Value {
    let mut out = report(fit, a.get("rings").and_then(Value::as_bool).unwrap_or(false));
    if matches!(s.sim.preset.as_str(), "fast" | "light" | "normal") {
        out["note"] = json!("simulate tight panels with sim.settings preset final (or quality): with the fast, light and normal presets a tube under tension can push through the skin and slide off");
    }
    out
}

fn commit(s: &mut Session, label: &str, before: ffb_pattern::Garment) {
    let after = s.garment.clone();
    s.record(Edit::Garment { label: label.into(), before: Box::new(before), after: Box::new(after) });
}

fn cut(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let fabric = a.get("fabric").and_then(Value::as_u64).map(|f| f as u32);
    let st = settings(s, a, None, fabric)?;
    let before = s.garment.clone();
    match install(s, &st, None, a) {
        Ok((fit, _)) => {
            commit(s, "Cut Tight Panel", before);
            Ok(cut_reply(s, &fit, a))
        }
        Err(e) => {
            s.garment = before;
            Err(e)
        }
    }
}

fn fit_of(s: &Session, a: &Value) -> Result<TightFit, CommandError> {
    let id = a.get("panel").and_then(Value::as_u64).ok_or_else(|| bad("panel must be the id of a tight panel"))? as u32;
    s.garment.tight.iter().find(|f| f.panel == id).cloned().ok_or_else(|| CommandError::new("not_found", format!("panel {id} was not cut with tight.cut; tight.list shows the tight panels")))
}

fn set(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let old = fit_of(s, a)?;
    if s.garment.index_of(old.panel).is_none() {
        return Err(CommandError::new("not_found", format!("panel {} is gone; tight.clear drops its record", old.panel)));
    }
    let fabric = s.garment.index_of(old.panel).and_then(|i| s.garment.panels[i].fabric);
    let st = settings(s, a, Some(&old), fabric)?;
    let before = s.garment.clone();
    s.garment.drapes.retain(|d| d.panel != old.panel);
    match install(s, &st, Some(old.panel), a) {
        Ok((fit, _)) => {
            commit(s, "Recut Tight Panel", before);
            Ok(cut_reply(s, &fit, a))
        }
        Err(e) => {
            s.garment = before;
            Err(e)
        }
    }
}

fn list(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let rings = a.get("rings").and_then(Value::as_bool).unwrap_or(false);
    let only = a.get("panel").and_then(Value::as_u64).map(|x| x as u32);
    let fits: Vec<Value> = s.garment.tight.iter().filter(|f| only.is_none_or(|p| p == f.panel)).map(|f| {
        let mut r = report(f, rings);
        r["present"] = json!(s.garment.index_of(f.panel).is_some());
        r
    }).collect();
    if let (Some(p), true) = (only, fits.is_empty()) {
        return Err(CommandError::new("not_found", format!("panel {p} is not a tight panel")));
    }
    Ok(json!({"tight": fits, "regions": REGIONS}))
}

fn clear(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let fit = fit_of(s, a)?;
    let before = s.garment.clone();
    s.garment.tight.retain(|f| f.panel != fit.panel);
    commit(s, "Clear Tight Record", before);
    Ok(json!({"panel": fit.panel, "left": s.garment.tight.len()}))
}

fn cut_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "region": {"type": "string", "enum": REGIONS, "description": "The body region to cut a tube from."},
            "body": {"type": "integer", "description": "Body id; default the first visible body."},
            "ease": {"type": "number", "minimum": -0.4, "maximum": 0.1, "description": "Girth ease as a fraction of the shell girth; negative is smaller than the body. Default -0.20 for legs and arms, -0.10 for the torso."},
            "clearance": {"type": "number", "minimum": 0, "maximum": 5, "unit": "mm", "description": "Shell offset from the skin; default the fabric's thickness, else 0.3."},
            "drop": {"type": "number", "minimum": 0, "maximum": 150, "unit": "mm", "description": "How far below the crotch or armpit the top ring sits. Default 20."},
            "length": {"type": ["number", "null"], "minimum": 50, "maximum": 2000, "unit": "mm", "description": "Tube length from the top ring; default to the ankle, the wrist or just above the crotch."},
            "band": {"type": "number", "minimum": 0, "maximum": 150, "unit": "mm", "description": "Width of the contact band at each open end. Default 25; 0 for none."},
            "softening": {"type": "number", "minimum": 0, "maximum": 20, "description": "How fast the bands' tensile compliance grows with strain (compliance times 1 + softening x strain, growing to at most 1.5 times). Default 2."},
            "fabric": {"type": "integer", "description": "Fabric id for the panel."},
            "name": {"type": "string"},
            "rings": {"type": "boolean", "description": "Include every ring in the reply. Default false."}
        },
        "required": ["region"],
        "additionalProperties": false
    })
}

fn set_schema() -> Value {
    let mut sc = cut_schema();
    sc["properties"]["panel"] = json!({"type": "integer", "description": "The tight panel to cut again."});
    sc["required"] = json!(["panel"]);
    if let Some(p) = sc["properties"].as_object_mut() {
        p.remove("region");
    }
    sc
}

pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "tight.cut",
            mcp: "tight_cut",
            group: Group::Pattern,
            label: "Cut Tight Panel",
            description: "Cut a tight panel from a body's skin: a stocking or legging leg (leg_left, leg_right), a sleeve (arm_left, arm_right) or a bodysuit's torso (torso). The region is sliced into rings across its axis (every 20 mm, 48 points around), each ring the convex line a tape follows; the rings are offset by the fabric's clearance, bounded to half the gap where another body surface comes within about 2 mm (inner thighs, an arm against the torso), and unrolled into one panel whose top and bottom are whole rings and whose two long edges are sewn into one back seam (the underside on sleeves). Each ring's width is the bounded shell girth times 1 + ease; at a ring with bounded points the share of ease those points cannot take is carried to the next ring down. The panel is placed on the shell, ready to simulate, and its open ends become contact bands whose tensile compliance grows linearly with strain, so they hold without biting. The body must stand with straight knees and elbows (body.pose a). One undo step.",
            keys: &[],
            hints: WRITE,
            schema: cut_schema,
            run: cut,
        },
        Command {
            id: "tight.set",
            mcp: "tight_set",
            group: Group::Pattern,
            label: "Recut Tight Panel",
            description: "Cut a tight panel again from its body as it is now (after shape changes, for instance), with any of its settings changed: ease, clearance, drop, length, band, softening. The panel keeps its id, name, fabric and place on the paper; its seam and 3D placement are made again and a drape bake on it is dropped. One undo step.",
            keys: &[],
            hints: SET,
            schema: set_schema,
            run: set,
        },
        Command {
            id: "tight.list",
            mcp: "tight_list",
            group: Group::Pattern,
            label: "Tight Panels",
            description: "The tight panels and the settings they were cut with: region, body, ease, clearance, drop, length, band and softening, the top and bottom skin girths, and how many rings and points were bounded by nearby surfaces; with rings, every ring's place, skin, shell and bounded girths, ease and panel width in millimetres.",
            keys: &[],
            hints: READ,
            schema: || json!({"type": "object", "properties": {"panel": {"type": "integer"}, "rings": {"type": "boolean", "description": "Include every ring. Default false."}}, "required": [], "additionalProperties": false}),
            run: list,
        },
        Command {
            id: "tight.clear",
            mcp: "tight_clear",
            group: Group::Pattern,
            label: "Clear Tight Record",
            description: "Forget that a panel was cut with tight.cut: the panel, its seam and its placement stay, its ends stop being contact bands and tight.set no longer applies to it. One undo step.",
            keys: &[],
            hints: SET,
            schema: || json!({"type": "object", "properties": {"panel": {"type": "integer"}}, "required": ["panel"], "additionalProperties": false}),
            run: clear,
        },
    ]
}

/// The contact-band triangles of each tight panel, by panel: triangles whose centroid lies within the band of
/// the panel's top or bottom edge, with the softening to give them.
pub(crate) fn band_triangles(garment: &ffb_pattern::Garment, meshes: &std::collections::BTreeMap<u32, ffb_mesh::PanelMesh>) -> Vec<(u32, Vec<bool>, f32)> {
    let mut out = Vec::new();
    for fit in garment.tight.iter().filter(|f| f.band > 0.0 && f.softening > 0.0) {
        let Some(m) = meshes.get(&fit.panel) else { continue };
        let (lo, hi) = m.positions.iter().fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
        let marks = m
            .triangles
            .iter()
            .map(|t| {
                let y = t.iter().map(|i| m.positions.get(*i as usize).map_or(0.0, |p| p[1])).sum::<f64>() / 3.0;
                y > hi - fit.band || y < lo + fit.band
            })
            .collect();
        out.push((fit.panel, marks, fit.softening as f32));
    }
    out
}
