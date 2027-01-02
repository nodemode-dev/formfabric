//! The garment motion check: a clip from the form3d motion pack, retargeted onto a body made from the body pack
//! by form3d's frg-motion, played on the body while the garment simulates against it, frame by frame, with the
//! garment's penetration and its slide over the skin measured as it goes.

use ffb_body::{light_copy, skin, Body, BodyChange, Tissue};
use serde_json::{json, Value};

use crate::shape_cmds::{pick, shape_of};
use crate::sim_cmds::surface::{self, Slip};
use crate::{Command, CommandError, Edit, Group, Session, READ, WRITE};

const MAX_SECONDS: f64 = 20.0;
const SERIES: usize = 120;
const DEEP_MM: f32 = 5.0;

fn bad(message: impl Into<String>) -> CommandError {
    CommandError::new("bad_args", message)
}

fn engine(e: String) -> CommandError {
    CommandError::new("invalid_geometry", e)
}

fn pack(_: &mut Session, _: &Value) -> Result<Value, CommandError> {
    Ok(ffb_shape::motion::state())
}

fn list(_: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let idx = ffb_shape::motion::index().map_err(|e| CommandError::new("not_found", e))?;
    let category = a.get("category").and_then(Value::as_str);
    let contains = a.get("contains").and_then(Value::as_str).map(str::to_lowercase);
    let limit = a.get("limit").and_then(Value::as_u64).unwrap_or(100).clamp(1, 1000) as usize;
    let hits: Vec<Value> = idx
        .entries
        .iter()
        .filter(|e| category.is_none_or(|c| e.category == c))
        .filter(|e| contains.as_ref().is_none_or(|c| e.name.to_lowercase().contains(c)))
        .take(limit)
        .map(|e| json!({"name": e.name, "category": e.category, "root_motion": e.root_motion.as_str(), "seconds": e.seconds, "frames": e.frames, "fps": e.fps}))
        .collect();
    Ok(json!({"clips": hits, "categories": idx.categories(), "total": idx.entries.len()}))
}

fn nlerp(a: [f32; 4], b: [f32; 4], u: f32) -> [f32; 4] {
    let k = if a.iter().zip(&b).map(|(x, y)| x * y).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
    let q: Vec<f32> = (0..4).map(|c| a[c] * (1.0 - u) + b[c] * k * u).collect();
    let len = q.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    [q[0] / len, q[1] / len, q[2] / len, q[3] / len]
}

fn blend(from: &Body, pose: &std::collections::BTreeMap<String, [f32; 4]>, offset: [f32; 3], u: f32) -> Body {
    const ID: [f32; 4] = [0.0, 0.0, 0.0, 1.0];
    let mut b = Body { tissue: None, hair: Vec::new(), ..from.clone() };
    let names: std::collections::BTreeSet<&String> = from.pose.keys().chain(pose.keys()).collect();
    b.pose = names.into_iter().map(|n| (n.clone(), nlerp(from.pose.get(n).copied().unwrap_or(ID), pose.get(n).copied().unwrap_or(ID), u))).collect();
    for (k, o) in offset.iter().enumerate() {
        b.pose_offset[k] = from.pose_offset[k] * (1.0 - u) + o * u;
    }
    b
}

fn round(x: f32) -> f32 {
    (x * 10.0).round() / 10.0
}

fn check(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let shape = shape_of(&s.bodies[i])?.clone();
    if s.garment.panels.is_empty() {
        return Err(CommandError::new("not_found", "there is no garment to check; draft or open one and place it on the body"));
    }
    let name = a.get("clip").and_then(Value::as_str).ok_or_else(|| bad("clip must be a clip name from motion.list"))?;
    let entry = ffb_shape::motion::entry(name).map_err(|e| CommandError::new("not_found", e))?;
    let start_s = a.get("start").and_then(Value::as_f64).unwrap_or(0.0).max(0.0) as f32;
    let seconds = a.get("seconds").and_then(Value::as_f64).unwrap_or(3.0);
    if !(0.1..=MAX_SECONDS).contains(&seconds) {
        return Err(bad(format!("seconds must be from 0.1 to {MAX_SECONDS}")));
    }
    let lead = a.get("lead").and_then(Value::as_f64).unwrap_or(0.5).clamp(0.0, 3.0);
    let in_place = a.get("in_place").and_then(Value::as_bool).unwrap_or(true);
    let (skel, r) = ffb_shape::motion::retargeted(&shape, &entry).map_err(engine)?;
    surface::begin(s)?;
    let closing = surface::finish_closing(s, 300);
    let dt = f64::from(surface::time_step(s));
    let start = s.bodies[i].clone();
    let triangles = start.triangles.clone();
    let mut tissue: Option<(ffb_shape::tissue::Live, Tissue)> = crate::tissue_cmds::take_live(s, &start, &start);
    let cloth0 = surface::cloth(s).ok_or_else(|| CommandError::new("not_found", "the garment has no simulation; place it on the body first"))?;
    let slip = Slip::start(&skin::posed_positions(&start), &triangles, &cloth0.0);
    let lead_frames = (lead / dt).round() as u32;
    let play_frames = (seconds / dt).round().max(1.0) as u32;
    let total = lead_frames + play_frames;
    let every = ((total as usize).div_ceil(SERIES)).max(1);
    let mut series = Vec::new();
    let (mut worst, mut worst_t, mut deep_frames) = (0.0f32, 0.0f32, 0u32);
    let mut slip_worst = [0.0f32; 3];
    let mut last = start.clone();
    let (mut push, mut stood) = (Vec::new(), Vec::new());
    for k in 0..total {
        let t = start_s + (k as f64 - f64::from(lead_frames)).max(0.0) as f32 * dt as f32;
        let (pose, offset) = ffb_shape::motion::pose_at(&skel, &r.clip, t.min(r.clip.duration()), in_place);
        let u = if lead_frames == 0 { 1.0 } else { ((k + 1) as f32 / lead_frames as f32).min(1.0) };
        let here = blend(&start, &pose, offset, u);
        let mut moved = skin::posed_bare(&here);
        if let Some((live, _)) = tissue.as_mut() {
            if k % crate::tissue_cmds::PRESS_EVERY == 0 {
                push = crate::viz_cmds::push(s, if stood.is_empty() { &moved } else { &stood }, &triangles);
            }
            live.follow(&moved, dt, &push);
            let (v, o) = live.offsets(&moved);
            for (v, d) in v.iter().zip(&o) {
                if let Some(p) = moved.get_mut(*v as usize) {
                    *p = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
                }
            }
        }
        let depth = surface::frame(s, &here, &moved);
        let now = slip.as_ref().zip(surface::cloth(s)).and_then(|(sl, (c, _))| sl.measure(&moved, &triangles, &c));
        if k >= lead_frames {
            if depth > worst {
                worst = depth;
                worst_t = t;
            }
            if depth > DEEP_MM {
                deep_frames += 1;
            }
            if let Some(m) = now {
                for c in 0..3 {
                    slip_worst[c] = slip_worst[c].max(m[c]);
                }
            }
        }
        if (k as usize).is_multiple_of(every) || k + 1 == total {
            series.push(json!({"frame": k, "time_s": t, "playing": k >= lead_frames, "penetration_mm": round(depth), "slip_p95_mm": now.map(|m| round(m[1]))}));
        }
        last = here;
        stood = moved;
    }
    let before = light_copy(&s.bodies[i]);
    {
        let b = &mut s.bodies[i];
        b.pose = last.pose.clone();
        b.pose_offset = last.pose_offset;
        if let Some(sh) = b.shape.as_mut() {
            sh.stance = None;
        }
        b.measurements = ffb_body::measure::measure(b);
    }
    if let Some((live, t)) = tissue.take() {
        let bare = skin::posed_bare(&s.bodies[i]);
        let (v, o) = live.offsets(&bare);
        s.sim.tissue.insert(s.bodies[i].id, live);
        let b = &mut s.bodies[i];
        b.tissue = Some(Tissue { vertices: v, offsets: o, ..t });
        let key = skin::tissue_key(b);
        if let Some(t) = b.tissue.as_mut() {
            t.key = key;
        }
    }
    let after = light_copy(&s.bodies[i]);
    if after != before {
        s.record(Edit::Bodies { label: "Motion Check".into(), changes: vec![BodyChange { id: s.bodies[i].id, index: i, before: Some(Box::new(before)), after: Some(Box::new(after)), light: true }] });
    }
    let rep = &r.report;
    Ok(json!({
        "body": s.bodies[i].id, "clip": entry.name, "category": entry.category, "root_motion": entry.root_motion.as_str(),
        "start_s": start_s, "seconds": seconds, "lead_s": lead, "in_place": in_place, "time_step_s": dt, "frames": total, "closing_frames": closing,
        "retarget": {"scale": rep.scale, "ankle_miss_mm": rep.miss * 1000.0, "plant_drift_mm": rep.drift * 1000.0, "lowered_frames": rep.lowered_frames},
        "penetration": {"worst_mm": round(worst), "at_s": worst_t, "frames_over_5mm": deep_frames},
        "slip": slip.as_ref().map(|_| json!({"mean_mm": round(slip_worst[0]), "p95_mm": round(slip_worst[1]), "max_mm": round(slip_worst[2])})),
        "tissue": s.bodies[i].tissue.is_some(),
        "series": series,
        "verdict": if worst > DEEP_MM { "The garment passes into the body during the clip; try a finer simulation preset, more ease or a lower skin offset." } else if slip_worst[1] > 40.0 { "The garment stays outside the body but slides more than 40 mm over the skin (95th percentile); it rides up or twists in this motion." } else { "The garment stays outside the body and on its place through the clip." },
        "verdict_code": if worst > DEEP_MM { "motion_through" } else if slip_worst[1] > 40.0 { "motion_slides" } else { "motion_holds" },
    }))
}

pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "motion.pack",
            mcp: "motion_pack",
            group: Group::Body,
            label: "Motion Pack",
            description: "The form3d motion pack (the Microsoft Rocketbox clips, MIT, converted for form3d's frg-motion): whether it is installed, where, its record (version, address, SHA-256, size) and how many clips it holds. It is downloaded only when asked, in the Body drawer or with ./formfabric packs motion.",
            keys: &[],
            hints: READ,
            schema: crate::no_args,
            run: pack,
        },
        Command {
            id: "motion.list",
            mcp: "motion_list",
            group: Group::Body,
            label: "Motion Clips",
            description: "The clips of the motion pack with their category (idle, walk, run, turn, sit, talk, gesture, react and others), root motion (in place, ground plane or full), length and frame rate, filtered by category or by part of the name.",
            keys: &[],
            hints: READ,
            schema: || json!({"type": "object", "properties": {"category": {"type": "string"}, "contains": {"type": "string"}, "limit": {"type": "integer", "minimum": 1, "maximum": 1000, "default": 100}}, "required": [], "additionalProperties": false}),
            run: list,
        },
        Command {
            id: "motion.check",
            mcp: "motion_check",
            group: Group::Sim,
            label: "Motion Check",
            description: "Check a garment in motion: a clip from the motion pack is retargeted by form3d's frg-motion onto the body (made from the body pack), the simulation first finishes its seam-closing phase if it is in one, the body moves from its pose into the clip over lead seconds and then plays it, and the garment simulates against the body frame by frame at the simulation's time step (with soft tissue, if the body has it, and colliding accessories). The reply gives the deepest penetration of the garment into the body and when, how many frames went deeper than 5 mm, how far the garment slid over the skin (mean, 95th percentile and largest distance from where it would be had it moved with the skin), the retarget's own report, a series of up to 120 samples and a verdict. The body ends in the clip's last pose (one undo step); the cloth is left as the run left it, as after sim.step.",
            keys: &[],
            hints: WRITE,
            schema: || json!({"type": "object", "properties": {
                "id": {"type": "integer", "description": "Body id. Defaults to the first body with shape values."},
                "clip": {"type": "string", "description": "Clip name from motion.list (spaces or underscores)."},
                "start": {"type": "number", "minimum": 0, "unit": "s", "default": 0},
                "seconds": {"type": "number", "minimum": 0.1, "maximum": MAX_SECONDS, "unit": "s", "default": 3},
                "lead": {"type": "number", "minimum": 0, "maximum": 3, "unit": "s", "default": 0.5, "description": "Time to move from the body's pose into the clip's first pose."},
                "in_place": {"type": "boolean", "default": true, "description": "Keep a walking or turning clip on the spot."}
            }, "required": ["clip"], "additionalProperties": false}),
            run: check,
        },
    ]
}
