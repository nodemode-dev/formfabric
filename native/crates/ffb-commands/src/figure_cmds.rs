//! The figure round the garment: its hair, brows, lashes and eyes, the library poses to fit in, and the finished
//! garment as a file another app can put on the same body.

use ffb_body::{light_copy, BodyChange, LibraryPose};
use ffb_shape::{glb, library, look, trial};
use serde_json::{json, Value};

use crate::shape_cmds::{pick, posed_change, shape_of};
use crate::{Command, CommandError, Edit, Group, Session, FILE_OUT, READ, SET};

fn bad(message: impl Into<String>) -> CommandError {
    CommandError::new("bad_args", message)
}

fn engine(e: String) -> CommandError {
    CommandError::new("invalid_geometry", e)
}

fn missing(e: String) -> CommandError {
    CommandError::new("not_found", e)
}

fn id_prop() -> Value {
    json!({"type": "integer", "description": "Body id. Defaults to the first library body."})
}

fn looks(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let mut out = match look::styles() {
        Ok(v) => json!({"installed": true, "styles": v}),
        Err(e) => json!({"installed": false, "reason": e}),
    };
    if let Ok(i) = pick(s, a) {
        let b = &s.bodies[i];
        out["body"] = json!(b.id);
        out["look"] = json!(b.look);
        out["problem"] = json!(look::problem(b));
    }
    Ok(out)
}

fn set_look(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    shape_of(&s.bodies[i])?;
    let before = light_copy(&s.bodies[i]);
    let mut l = s.bodies[i].look.clone().unwrap_or_default();
    for (k, (key, _)) in look::KINDS.iter().enumerate() {
        if let Some(id) = a.get(*key).and_then(Value::as_str) {
            look::known(k, id).map_err(missing)?;
            *[&mut l.hair, &mut l.brows, &mut l.lashes][k] = id.to_string();
        }
    }
    for (key, slot) in [("depth", &mut l.depth), ("red", &mut l.red), ("grey", &mut l.grey)] {
        if let Some(v) = a.get(key).filter(|v| !v.is_null()) {
            *slot = v.as_f64().filter(|x| (0.0..=100.0).contains(x)).ok_or_else(|| bad(format!("{key} must be from 0 to 100")))? as f32 / 100.0;
        }
    }
    if let Some(v) = a.get("show_hair").and_then(Value::as_bool) {
        l.show_hair = v;
    }
    s.bodies[i].look = Some(l);
    if let Some(why) = look::problem(&s.bodies[i]) {
        s.bodies[i].look = before.look.clone();
        return Err(engine(why));
    }
    let after = light_copy(&s.bodies[i]);
    if after != before {
        let change = BodyChange { id: s.bodies[i].id, index: i, before: Some(Box::new(before)), after: Some(Box::new(after)), light: true };
        s.record(Edit::Bodies { label: "Hair and Face".into(), changes: vec![change] });
    }
    Ok(json!({"body": s.bodies[i].id, "look": s.bodies[i].look}))
}

fn poses(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let shape = pick(s, a).ok().and_then(|i| s.bodies[i].shape.clone().map(|x| (s.bodies[i].id, x)));
    let skel = shape.as_ref().and_then(|(_, x)| ffb_shape::posing::skeleton(x).ok());
    let mut out = library::list(skel.as_ref()).map_err(missing)?;
    if let Some((id, x)) = shape {
        out["body"] = json!(id);
        out["applied"] = json!(x.library.map(|l| json!({"full": l.full, "hands": l.hands})));
    }
    Ok(out)
}

fn pose(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let shape = shape_of(&s.bodies[i])?.clone();
    let id = a.get("pose").and_then(Value::as_str).ok_or_else(|| bad("pose must be a pose id from body.library_poses"))?;
    let amount = a.get("amount").map_or(Some(100.0), Value::as_f64).filter(|x| (0.0..=100.0).contains(x)).ok_or_else(|| bad("amount must be from 0 to 100"))?;
    let side = a.get("side").and_then(Value::as_str).unwrap_or("both");
    if !["left", "right", "both"].contains(&side) {
        return Err(bad("side must be left, right or both"));
    }
    let wanted = LibraryPose { id: id.into(), amount: amount as f32 / 100.0, mirrored: a.get("mirrored").and_then(Value::as_bool).unwrap_or(false), side: side.into() };
    let (next, st) = library::set(&shape, wanted).map_err(engine)?;
    let applied = next.library.clone();
    posed_change(s, i, "Library Pose", |b| {
        ffb_shape::posing::apply(b, &st);
        b.shape = Some(next.clone());
    });
    let b = &s.bodies[i];
    Ok(json!({"id": b.id, "applied": applied.map(|l| json!({"full": l.full, "hands": l.hands})), "offset_mm": b.pose_offset, "measurements": b.measurements}))
}

fn garment(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let shape = shape_of(&s.bodies[i])?.clone();
    let path = crate::args::file_path(a, "path", Some("glb"))?;
    if !s.bodies[i].pose.is_empty() || s.bodies[i].pose_offset != [0.0; 3] {
        return Err(bad("the garment is taken on the standing body: set the body back to its rest pose, let the cloth settle, and call again"));
    }
    let cloth = crate::sim_cmds::surface::cloth(s).filter(|c| !c.1.is_empty()).ok_or_else(|| missing("there is no draped garment; draft or open one and run the simulation".into()))?;
    let num = |key: &str, fallback: f64, lo: f64, hi: f64| a.get(key).filter(|v| !v.is_null()).map_or(Some(fallback), Value::as_f64).filter(|x| (lo..=hi).contains(x)).ok_or_else(|| bad(format!("{key} must be from {lo} to {hi}")));
    let (thickness, clearance) = (num("thickness", 1.2, 0.2, 10.0)?, num("clearance", 4.5, 1.0, 15.0)?);
    let rounds = num("rounds", 2.0, 1.0, 6.0)? as usize;
    let name = a.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()).unwrap_or("Garment").to_string();
    let body = &s.bodies[i];
    let (kept, found) = trial::hold(body, &cloth, thickness as f32, clearance as f32, rounds).map_err(engine)?;
    let passed = found.failed.is_empty();
    let numbers = json!({
        "frames": found.frames, "drawn_crossings": found.crossings, "drawn_crossings_in_sight": found.seen, "visible_skin": found.showing, "inside_out": found.torn,
        "hidden_skin_out_mm": found.proud, "hidden_skin_triangles": kept.hide.len(), "failed_in": found.failed,
    });
    if passed || a.get("anyway").and_then(Value::as_bool).unwrap_or(false) {
        let extras = json!({"base": shape.model, "sliders": shape.sliders, "checked": numbers, "passed": passed});
        crate::args::write_atomic(&path, &glb::write(body, &kept, trial::raised(body), &name, [0.25, 0.4, 0.6], extras))?;
        return Ok(json!({"path": path, "written": true, "passed": passed, "points": kept.points.len(), "triangles": kept.triangles.len(), "check": numbers}));
    }
    Ok(json!({"path": path, "written": false, "passed": false, "check": numbers, "why": "skin comes through the cloth, or cloth shows inside out, in the poses listed; loosen the garment there, raise clearance, or pass anyway to write it as it is"}))
}

pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "body.looks",
            mcp: "body_looks",
            group: Group::Body,
            label: "Hairstyles",
            description: "The hairstyles, brows and lashes of the form3d hair pack (id, name, description, length) and what the body wears: style ids, hair colour (depth, red and grey, 0 to 1) and whether the hair is shown. installed is false until the hair pack is downloaded; eyes are drawn without it.",
            keys: &[],
            hints: READ,
            schema: || json!({"type": "object", "properties": {"id": id_prop()}, "required": [], "additionalProperties": false}),
            run: looks,
        },
        Command {
            id: "body.look",
            mcp: "body_look",
            group: Group::Body,
            label: "Hair and Face",
            description: "Set a library body's hair, brows and lashes by style id from body.looks (an empty id takes them off), the hair's colour, and whether the hair is shown while a garment is fitted. They are drawn with the body and follow its pose; cloth never collides with them and no measurement counts them. Only what is given changes. One undo step.",
            keys: &[],
            hints: SET,
            schema: || json!({"type": "object", "properties": {"id": id_prop(), "hair": {"type": "string"}, "brows": {"type": "string"}, "lashes": {"type": "string"}, "depth": {"type": "number", "minimum": 0, "maximum": 100, "description": "0 blond, 100 black."}, "red": {"type": "number", "minimum": 0, "maximum": 100}, "grey": {"type": "number", "minimum": 0, "maximum": 100}, "show_hair": {"type": "boolean"}}, "required": [], "additionalProperties": false}),
            run: set_look,
        },
        Command {
            id: "body.library_poses",
            mcp: "body_library_poses",
            group: Group::Body,
            label: "Pose Library",
            description: "The poses of the form3d pose pack, adapted from Blender Studio's Ellie Pose Library (CC BY): id, name, category (full, hands or face), tags, whether the body can take each (face poses need expressions, which these bodies do not have), and which are applied. Give the credit line where work made with them is shown.",
            keys: &[],
            hints: READ,
            schema: || json!({"type": "object", "properties": {"id": id_prop()}, "required": [], "additionalProperties": false}),
            run: poses,
        },
        Command {
            id: "body.library_pose",
            mcp: "body_library_pose",
            group: Group::Body,
            label: "Library Pose",
            description: "Put a library body in a full-body or hand pose from body.library_poses by amount, over the stance it stood in; amount 0 takes the pose off. A full pose and a hand pose can be on at once. Drapes that are baked follow the body; otherwise run the simulation to let the cloth follow. One undo step.",
            keys: &[],
            hints: SET,
            schema: || json!({"type": "object", "properties": {"id": id_prop(), "pose": {"type": "string"}, "amount": {"type": "number", "minimum": 0, "maximum": 100, "default": 100}, "mirrored": {"type": "boolean", "default": false}, "side": {"type": "string", "enum": ["left", "right", "both"], "default": "both", "description": "For hand poses."}}, "required": ["pose"], "additionalProperties": false}),
            run: pose,
        },
        Command {
            id: "export.wearable",
            mcp: "export_wearable",
            group: Group::Export,
            label: "Export Wearable Garment",
            description: "Write the draped garment as a skinned GLB other apps can put on the same body: two layers with a thickness, weights from the body smoothed over the cloth, a clearance per point (_CLEARANCE), the body parts each point answers to (_PARTS) and the skin to hide under it (extras.hide_skin). First it is worn through the library's five full poses at 50 and 100 percent and mirrored, a range-of-motion clip and a walk, moved clear of the skin after skinning in each, and fitted for up to rounds rounds; the file is written only when no drawn skin comes through and no cloth shows inside out in any of them, unless anyway is true. An app that plays other poses has to apply the same collision step, or bake it for its clips. Needs a library body in its rest pose with the cloth settled on it, and the pose and motion packs. Takes a few minutes.",
            keys: &[],
            hints: FILE_OUT,
            schema: || json!({"type": "object", "properties": {"id": id_prop(), "path": {"type": "string", "x-ffb-path": "file", "description": "Absolute path ending in .glb."}, "name": {"type": "string"}, "thickness": {"type": "number", "minimum": 0.2, "maximum": 10, "default": 1.2, "unit": "mm"}, "clearance": {"type": "number", "minimum": 1, "maximum": 15, "default": 4.5, "unit": "mm"}, "rounds": {"type": "integer", "minimum": 1, "maximum": 6, "default": 2}, "anyway": {"type": "boolean", "default": false, "description": "Write the file even when skin comes through; its extras say so."}}, "required": ["path"], "additionalProperties": false}),
            run: garment,
        },
    ]
}
