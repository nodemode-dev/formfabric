//! Soft tissue under tight garments, on bodies made from the pack, through form3d's frg-tissue. Both ways: the
//! tissue follows the body's pose and gravity, the cloth collides against its surface, and the cloth's pressure
//! (`viz_cmds::push`) presses the tissue in.

use std::collections::BTreeMap;

use ffb_body::{light_copy, skin, Body, BodyChange, Tissue};
use ffb_shape::tissue::{Live, REGIONS};
use serde_json::{json, Value};

use crate::shape_cmds::{pick, shape_of};
use crate::sim_cmds::surface;
use crate::{Command, CommandError, Edit, Group, Session, READ, SET, WRITE};

const MAX_FRAMES: u64 = 600;
/// Frames between two readings of how hard the garment presses.
pub(crate) const PRESS_EVERY: u32 = 2;

fn bad(message: impl Into<String>) -> CommandError {
    CommandError::new("bad_args", message)
}

fn engine(e: String) -> CommandError {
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

fn regions_of(a: &Value, old: Option<&Tissue>) -> Result<Vec<String>, CommandError> {
    match a.get("regions") {
        None | Some(Value::Null) => Ok(old.map_or_else(|| REGIONS.iter().map(|r| r.to_string()).collect(), |t| t.regions.clone())),
        Some(Value::String(s)) if s == "all" => Ok(REGIONS.iter().map(|r| r.to_string()).collect()),
        Some(Value::Array(list)) => {
            let mut out: Vec<String> = Vec::new();
            for v in list {
                let name = v.as_str().ok_or_else(|| bad("regions holds region names"))?;
                if !REGIONS.contains(&name) {
                    return Err(bad(format!("there is no soft-tissue region {name}; the regions are {}", REGIONS.join(", "))));
                }
                if !out.iter().any(|r| r == name) {
                    out.push(name.to_string());
                }
            }
            if out.is_empty() {
                return Err(bad("name at least one region, or turn the tissue off with enabled false"));
            }
            out.sort_by_key(|r| REGIONS.iter().position(|x| x == r));
            Ok(out)
        }
        Some(_) => Err(bad("regions must be a list of region names or all")),
    }
}

fn largest(t: &Tissue) -> f32 {
    t.offsets.iter().map(|d| (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()).fold(0.0, f32::max)
}

fn report(b: &Body, sag: &[(String, f32)], steps: usize) -> Value {
    let Some(t) = &b.tissue else {
        return json!({"id": b.id, "enabled": false, "regions": REGIONS});
    };
    let sag: BTreeMap<&str, f32> = sag.iter().map(|(n, x)| (n.as_str(), (x * 100.0).round() / 100.0)).collect();
    json!({
        "id": b.id, "enabled": true, "regions": t.regions, "gravity": t.gravity, "settle_s": t.settle,
        "vertices": t.vertices.len(), "largest_offset_mm": (largest(t) * 100.0).round() / 100.0,
        "sag_mm": sag, "steps": steps, "current": t.key == skin::tissue_key(b),
        "coupling": "both ways: the tissue follows pose and gravity, garments collide against it, and their pressure presses it in",
    })
}

/// What the garment presses on the body's skin with, as both stand now. Nothing without a simulated garment.
fn pressed(s: &mut Session, body: &Body, surface: &[[f32; 3]]) -> Vec<(u32, [f64; 3])> {
    if surface::cloth(s).is_none() {
        return Vec::new();
    }
    crate::viz_cmds::push(s, surface, &body.triangles)
}

/// Settles the body's tissue in its current pose and stores the offsets, keyed to that pose and shape. `worn` lets
/// the garment press on it, which only holds while the garment rests on the body as it stands.
pub(crate) fn refresh(s: &mut Session, i: usize, worn: bool) -> Result<Value, CommandError> {
    let body = s.bodies[i].clone();
    let push = if worn { pressed(s, &body, &skin::posed_positions(&body)) } else { Vec::new() };
    let Some(t) = body.tissue.clone() else { return Ok(report(&body, &[], 0)) };
    let shape = shape_of(&body)?;
    let sig = ffb_shape::tissue::signature(shape, &t.regions, t.gravity);
    let mut live = match s.sim.tissue.remove(&body.id) {
        Some(l) if l.sig == sig => l,
        _ => Live::build(&body, &t.regions, t.gravity).map_err(engine)?,
    };
    let r = live.settle(&skin::posed_bare(&body), t.settle, &push);
    s.sim.tissue.insert(body.id, live);
    let b = &mut s.bodies[i];
    b.tissue = Some(Tissue { vertices: r.vertices, offsets: r.offsets, ..t });
    let key = skin::tissue_key(b);
    if let Some(t) = b.tissue.as_mut() {
        t.key = key;
    }
    Ok(report(b, &r.largest, r.steps))
}

/// The body's live tissue, settled where `start` stands, taken out of the session cache (put it back after).
pub(crate) fn take_live(s: &mut Session, body: &Body, start: &Body) -> Option<(Live, Tissue)> {
    let t = body.tissue.clone()?;
    let shape = body.shape.as_ref()?;
    let sig = ffb_shape::tissue::signature(shape, &t.regions, t.gravity);
    let mut live = match s.sim.tissue.remove(&body.id) {
        Some(l) if l.sig == sig => l,
        _ => Live::build(body, &t.regions, t.gravity).ok()?,
    };
    live.settle(&skin::posed_bare(start), t.settle, &[]);
    Some((live, t))
}

fn record(s: &mut Session, i: usize, label: &str, before: Body, amend: bool) {
    let after = light_copy(&s.bodies[i]);
    if after == before {
        return;
    }
    let edit = Edit::Bodies { label: label.into(), changes: vec![BodyChange { id: s.bodies[i].id, index: i, before: Some(Box::new(before)), after: Some(Box::new(after)), light: true }] };
    if amend {
        s.history.amend_last(edit);
    } else {
        s.record(edit);
    }
}

/// Settles the tissue again on every body whose pose or shape moved since its offsets were made, inside the
/// command's undo step.
pub(crate) fn after_change(s: &mut Session, command: &str) {
    if command.starts_with("history.") || command.starts_with("file.") || command.starts_with("tissue.") {
        return;
    }
    for i in 0..s.bodies.len() {
        let stale = s.bodies[i].tissue.as_ref().is_some_and(|t| t.key != skin::tissue_key(&s.bodies[i]));
        if !stale {
            continue;
        }
        let before = light_copy(&s.bodies[i]);
        if refresh(s, i, false).is_ok() {
            record(s, i, "Soft Tissue", before, true);
        }
    }
}

fn set(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    shape_of(&s.bodies[i])?;
    let before = light_copy(&s.bodies[i]);
    if !a.get("enabled").and_then(Value::as_bool).unwrap_or(true) {
        s.bodies[i].tissue = None;
        s.sim.tissue.remove(&s.bodies[i].id);
        record(s, i, "Soft Tissue Off", before, false);
        return Ok(report(&s.bodies[i], &[], 0));
    }
    let old = s.bodies[i].tissue.clone();
    let regions = regions_of(a, old.as_ref())?;
    let gravity = num(a, "gravity", old.as_ref().map_or(1.0, |t| t.gravity), 0.0, 2.0)?;
    let settle = num(a, "settle", old.as_ref().map_or(0.5, |t| t.settle), 0.1, 3.0)?;
    s.bodies[i].tissue = Some(Tissue { regions, gravity, settle, ..Tissue::default() });
    match refresh(s, i, true) {
        Ok(out) => {
            record(s, i, "Soft Tissue", before, false);
            Ok(out)
        }
        Err(e) => {
            s.bodies[i].tissue = old;
            Err(e)
        }
    }
}

fn get(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let b = &s.bodies[i];
    let mut out = report(b, &[], 0);
    out["made_from_pack"] = json!(b.shape.is_some());
    out["available"] = json!(REGIONS);
    Ok(out)
}

/// The body on its way between two poses: the joints along the route, the whole-body offset linearly.
fn between(from: &Body, to: &Body, route: &ffb_body::route::Route, u: f32) -> Body {
    let mut b = Body { tissue: None, ..to.clone() };
    b.pose = route.at(to, u);
    for k in 0..3 {
        b.pose_offset[k] = from.pose_offset[k] * (1.0 - u) + to.pose_offset[k] * u;
    }
    b
}

fn simulate(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let t = s.bodies[i].tissue.clone().ok_or_else(|| CommandError::new("not_found", "this body has no soft tissue; turn it on with tissue.set"))?;
    let frames = a.get("frames").and_then(Value::as_u64).unwrap_or(90).clamp(1, MAX_FRAMES) as u32;
    let blend = a.get("blend").and_then(Value::as_u64).unwrap_or(30).clamp(1, MAX_FRAMES) as u32;
    let with_cloth = a.get("cloth").and_then(Value::as_bool).unwrap_or(true) && !s.garment.panels.is_empty();
    let start = s.bodies[i].clone();
    let id = start.id;
    let cloth = with_cloth && surface::begin(s).is_ok();
    if let Some(name) = a.get("stance").and_then(Value::as_str) {
        let mut args = json!({"id": id, "name": name});
        for key in ["amount", "mirrored"] {
            if let Some(v) = a.get(key) {
                args[key] = v.clone();
            }
        }
        crate::shape_cmds::stance(s, &args)?;
    }
    let target = s.bodies[i].clone();
    let shape = shape_of(&target)?.clone();
    let sig = ffb_shape::tissue::signature(&shape, &t.regions, t.gravity);
    let mut live = match s.sim.tissue.remove(&id) {
        Some(l) if l.sig == sig => l,
        _ => Live::build(&target, &t.regions, t.gravity).map_err(engine)?,
    };
    live.settle(&skin::posed_bare(&start), t.settle, &[]);
    let dt = if cloth { f64::from(surface::time_step(s)) } else { ffb_shape::tissue::STEP };
    let mut peak: BTreeMap<String, f32> = BTreeMap::new();
    let mut depth = 0.0f32;
    let mut last = (Vec::new(), Vec::new());
    let (mut push, mut stood) = (Vec::new(), Vec::new());
    let route = ffb_body::route::Route::plan(&target, &start.pose, &target.pose);
    for k in 0..frames {
        let u = ffb_body::math::smoothstep((k + 1) as f32 / blend as f32);
        let here = between(&start, &target, &route, u);
        let bare = skin::posed_bare(&here);
        if cloth && k % PRESS_EVERY == 0 {
            push = pressed(s, &here, if stood.is_empty() { &bare } else { &stood });
        }
        for (name, x) in live.follow(&bare, dt, &push) {
            let e = peak.entry(name).or_insert(0.0);
            *e = e.max(x);
        }
        last = live.offsets(&bare);
        let mut moved = bare;
        for (v, d) in last.0.iter().zip(&last.1) {
            if let Some(p) = moved.get_mut(*v as usize) {
                *p = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
            }
        }
        if cloth {
            depth = surface::frame(s, &here, &moved);
        } else {
            surface::surface_only(s, &here, &moved);
        }
        stood = moved;
    }
    s.sim.tissue.insert(id, live);
    let before = light_copy(&s.bodies[i]);
    let b = &mut s.bodies[i];
    b.tissue = Some(Tissue { vertices: last.0, offsets: last.1, ..t });
    let key = skin::tissue_key(b);
    if let Some(t) = b.tissue.as_mut() {
        t.key = key;
    }
    let moved = start.pose != target.pose || start.pose_offset != target.pose_offset || start.shape != target.shape;
    record(s, i, "Soft Tissue", before, moved);
    let mut out = report(&s.bodies[i], &[], frames as usize);
    out["frames"] = json!(frames);
    out["blend"] = json!(blend);
    out["time_step_s"] = json!(dt);
    out["peak_mm"] = json!(peak.into_iter().map(|(n, x)| (n, (x * 100.0).round() / 100.0)).collect::<BTreeMap<String, f32>>());
    out["cloth"] = json!(cloth);
    if cloth {
        out["max_penetration_mm"] = json!((depth * 100.0).round() / 100.0);
    }
    Ok(out)
}

fn set_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": {"type": "integer", "description": "Body id. Defaults to the first body with shape values."},
            "enabled": {"type": "boolean", "default": true, "description": "false removes the tissue."},
            "regions": {"description": "Regions that carry tissue: breast_l, breast_r, glute_l, glute_r, belly, thigh_l, thigh_r, upperarm_l, upperarm_r, or all. Default all, or the regions it has.", "oneOf": [{"type": "array", "items": {"type": "string", "enum": REGIONS}}, {"type": "string", "enum": ["all"]}]},
            "gravity": {"type": "number", "minimum": 0, "maximum": 2, "default": 1, "description": "Gravity on the tissue as a share of the Earth's."},
            "settle": {"type": "number", "minimum": 0.1, "maximum": 3, "default": 0.5, "unit": "s", "description": "Time the tissue settles in each pose."}
        },
        "required": [],
        "additionalProperties": false
    })
}

fn simulate_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": {"type": "integer", "description": "Body id. Defaults to the first body with shape values."},
            "stance": {"type": "string", "description": "Stance to move to (the names of body.stance). Default: stay in the current pose."},
            "amount": {"type": "number", "minimum": 0, "maximum": 1.5, "default": 1},
            "mirrored": {"type": "boolean", "default": false},
            "frames": {"type": "integer", "minimum": 1, "maximum": MAX_FRAMES, "default": 90, "description": "Frames to run, at the simulation's time step."},
            "blend": {"type": "integer", "minimum": 1, "maximum": MAX_FRAMES, "default": 30, "description": "Frames over which the body moves from its pose to the stance."},
            "cloth": {"type": "boolean", "default": true, "description": "Step the garment with the moving surface. Off, or with no panels, only the tissue runs."}
        },
        "required": [],
        "additionalProperties": false
    })
}

pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "tissue.set",
            mcp: "tissue_set",
            group: Group::Body,
            label: "Soft Tissue",
            description: "Give a body made from the pack soft tissue under the skin, through form3d's frg-tissue: two layers of tetrahedra in any of nine regions (breasts, glutes, belly, thighs, upper arms) whose depth fades to the region's border, carried by the posed body and settled under gravity in the body's pose. The settled skin replaces the body's surface for display, for the collider garments simulate against, for skin anchors and for measurements; the sag the tissue takes at the rest pose counts as zero. It settles again after every pose or shape change, in that change's undo step. Both ways: garments collide against the tissue, and a tight one that is already draped presses it in by the pressure the pressure map shows; call it again after draping to let it. enabled false removes it. One undo step.",
            keys: &[],
            hints: SET,
            schema: set_schema,
            run: set,
        },
        Command {
            id: "tissue.get",
            mcp: "tissue_get",
            group: Group::Body,
            label: "Soft Tissue Report",
            description: "A body's soft tissue: its regions, gravity and settle time, how many skin vertices it moves, the largest offset from the skinned surface (mm), whether it was settled for the body's current pose, and the regions available.",
            keys: &[],
            hints: READ,
            schema: || json!({"type": "object", "properties": {"id": {"type": "integer"}}, "required": [], "additionalProperties": false}),
            run: get,
        },
        Command {
            id: "tissue.simulate",
            mcp: "tissue_simulate",
            group: Group::Body,
            label: "Simulate Soft Tissue",
            description: "Run a body's soft tissue in time: starting settled in the current pose, the body moves to a stance over blend frames (or stays), the tissue follows it with its own inertia and gravity, and the garment simulates against the moving tissue surface frame by frame. The body ends in the stance with the tissue as the last frame left it. Both ways: the garment collides with the tissue and its pressure presses the tissue in. The stance and the tissue are one undo step; the cloth result is the simulation's, as after sim.step.",
            keys: &[],
            hints: WRITE,
            schema: simulate_schema,
            run: simulate,
        },
    ]
}
