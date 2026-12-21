//! Hair against garments: form3d's frg-hairsim runs a test groom on a body made from the pack, colliding with the
//! head and with one field made from the posed body, the simulated garment and the colliding accessories, so
//! hair that would pass through a collar, a hood or a hat shows before any grooming is done.

use serde_json::{json, Value};

use crate::shape_cmds::{pick, shape_of};
use crate::sim_cmds::surface;
use crate::{Command, CommandError, Group, Session, SET, WRITE};

fn bad(message: impl Into<String>) -> CommandError {
    CommandError::new("bad_args", message)
}

fn num(a: &Value, key: &str, default: f64, lo: f64, hi: f64) -> Result<f64, CommandError> {
    match a.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_f64().filter(|x| x.is_finite() && (lo..=hi).contains(x)).ok_or_else(|| bad(format!("{key} must be a number from {lo} to {hi}"))),
    }
}

fn check(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    shape_of(&s.bodies[i])?;
    let length = num(a, "length", 350.0, 50.0, 900.0)? as f32;
    let guides = num(a, "guides", 160.0, 16.0, 480.0)? as u32;
    let seconds = num(a, "seconds", 1.5, 0.2, 5.0)? as f32;
    let shake = a.get("shake").and_then(Value::as_bool).unwrap_or(false);
    let garment = if s.garment.panels.is_empty() { None } else { crate::sim_cmds::ensure_built(s).ok().and_then(|_| surface::cloth(s)) };
    let body = s.bodies[i].clone();
    let extra: Vec<_> = crate::attach_cmds::worn(&body, true).into_iter().map(|(_, m)| m).collect();
    let c = ffb_shape::hair::check(&body, garment.as_ref(), &extra, length, guides, seconds, shake).map_err(|e| CommandError::new("invalid_geometry", e))?;
    let share = if c.stations == 0 { 0.0 } else { c.inside as f32 / c.stations as f32 };
    let (lo, hi) = c.strands.iter().flatten().fold(([f32::MAX; 3], [f32::MIN; 3]), |(l, h), p| ([l[0].min(p[0]), l[1].min(p[1]), l[2].min(p[2])], [h[0].max(p[0]), h[1].max(p[1]), h[2].max(p[2])]));
    if a.get("show").and_then(Value::as_bool).unwrap_or(true) {
        s.bodies[i].hair = c.strands;
        crate::body_cmds::publish_all(s);
    }
    Ok(json!({
        "body": body.id, "length_mm": length, "guides": c.guides, "seconds": seconds, "steps": c.steps, "shake": shake,
        "garment": garment.is_some(), "accessories": extra.len(), "bounds_mm": {"min": lo, "max": hi},
        "stations": c.stations, "inside": c.inside, "inside_share": (share * 1000.0).round() / 1000.0,
        "worst_penetration_mm": (c.worst_penetration_mm * 10.0).round() / 10.0, "largest_stretch": c.stretch, "tip_offset_mm": (c.tip_offset_mm * 10.0).round() / 10.0,
        "coupling": "one way: the hair collides with the garment, the garment does not feel the hair",
        "verdict": if share > 0.02 { "Some hair ends up inside the garment or the body; the garment's collar or the hair length may need a change." } else { "The hair stays outside the garment and the body." },
        "verdict_code": if share > 0.02 { "hair_inside" } else { "hair_clear" },
    }))
}

fn clear(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let had = s.bodies[i].hair.len();
    s.bodies[i].hair.clear();
    crate::body_cmds::publish_all(s);
    Ok(json!({"body": s.bodies[i].id, "cleared": had}))
}

pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "hair.check",
            mcp: "hair_check",
            group: Group::Sim,
            label: "Hair Check",
            description: "Check hair against the garment: a plain test groom (even length, the given number of guides) is grown by form3d's frg-groom on the head of a body made from the pack and run by form3d's frg-hairsim for the given seconds while the head moves from rest into the body's pose (and, with shake, turns side to side), colliding with the head and with one signed distance field made from the posed body, the garment as the simulation has it now and the colliding accessories (8 mm cells). The reply gives how many guide stations end inside the body, garment or accessories, the deepest penetration during the run and a verdict; with show (the default) the strands are drawn with the body until hair.clear or the next check. One way: the hair collides with the garment, the garment does not feel the hair. The garment is treated as a surface whose outside is the side its triangles face. Not an undo step: it changes nothing but the drawing.",
            keys: &[],
            hints: WRITE,
            schema: || json!({"type": "object", "properties": {
                "id": {"type": "integer", "description": "Body id. Defaults to the first body with shape values."},
                "length": {"type": "number", "minimum": 50, "maximum": 900, "unit": "mm", "default": 350},
                "guides": {"type": "integer", "minimum": 16, "maximum": 480, "default": 160},
                "seconds": {"type": "number", "minimum": 0.2, "maximum": 5, "unit": "s", "default": 1.5},
                "shake": {"type": "boolean", "default": false, "description": "Turn the head side to side after it reaches the pose."},
                "show": {"type": "boolean", "default": true}
            }, "required": [], "additionalProperties": false}),
            run: check,
        },
        Command {
            id: "hair.clear",
            mcp: "hair_clear",
            group: Group::Sim,
            label: "Clear Hair Check",
            description: "Stop drawing the strands of the last hair check on a body.",
            keys: &[],
            hints: SET,
            schema: || json!({"type": "object", "properties": {"id": {"type": "integer"}}, "required": [], "additionalProperties": false}),
            run: clear,
        },
    ]
}
