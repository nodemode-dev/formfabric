use std::collections::BTreeMap;

use ffb_body::{Body, BodyChange, BodyShape};
use ffb_shape::make::Shaped;
use serde_json::{json, Value};

use crate::{Command, CommandError, Edit, Group, Session, FILE_OUT, READ, SET};

fn bad(message: impl Into<String>) -> CommandError {
    CommandError::new("bad_args", message)
}

fn engine(e: String) -> CommandError {
    CommandError::new("invalid_geometry", e)
}

pub(crate) fn pick(s: &Session, a: &Value) -> Result<usize, CommandError> {
    match a.get("id").and_then(Value::as_u64) {
        Some(id) => s.bodies.iter().position(|b| u64::from(b.id) == id).ok_or_else(|| CommandError::new("not_found", format!("no body with id {id}"))),
        None if a.get("id").is_some_and(|v| !v.is_null()) => Err(bad("id must be a whole number")),
        None => s.bodies.iter().position(|b| b.shape.is_some()).or_else(|| (!s.bodies.is_empty()).then_some(0)).ok_or_else(|| CommandError::new("not_found", "there are no bodies; use body.load_default")),
    }
}

pub(crate) fn shape_of(b: &Body) -> Result<&BodyShape, CommandError> {
    b.shape.as_ref().ok_or_else(|| {
        CommandError::new("not_found", format!("{} has no shape values: with the body pack installed (body.pack), add MPFB2 Female, MPFB2 Male, MHR Female or MHR Male with body.load_default", b.name))
    })
}

fn id_schema() -> Value {
    json!({"type": "object", "properties": {"id": {"type": "integer", "description": "Body id. Defaults to the first body with shape values."}}, "required": [], "additionalProperties": false})
}

pub(crate) fn describe(b: &Body, shape: &BodyShape, s: &Shaped) -> Value {
    let table = &s.table;
    let value = |id: &str, default: f32| shape.sliders.get(id).copied().unwrap_or(default);
    let sliders: Vec<Value> = table
        .sliders
        .iter()
        .map(|d| {
            let v = value(&d.id, d.default);
            let mut out = json!({
                "id": d.id, "name": d.name, "group": d.group, "unit": d.unit, "hint": d.hint,
                "min": d.to_display(d.min), "max": d.to_display(d.max), "default": d.to_display(d.default),
                "value": d.to_display(v), "low": d.low, "high": d.high, "sides": d.sides,
            });
            if d.sides {
                for side in ["left", "right"] {
                    let key = format!("{}.{side}", d.id);
                    out[side] = shape.sliders.get(&key).map_or(Value::Null, |x| json!(d.to_display(*x)));
                }
            }
            if let Some(held) = s.body.limited.get(&d.id) {
                out["limited_to"] = json!(d.to_display(*held));
            }
            out
        })
        .collect();
    json!({
        "id": b.id,
        "name": b.name,
        "model": shape.model,
        "bases": bases(),
        "pack": shape.pack,
        "groups": table.groups.iter().map(|g| json!({"id": g.id, "name": g.name})).collect::<Vec<Value>>(),
        "sliders": sliders,
        "height_mm": f64::from(s.body.height_m) * 1000.0,
        "age_years": s.body.age_years,
        "abduction_deg": {"arms": s.body.abduction.arms_deg, "legs": s.body.abduction.legs_deg},
        "measurements": b.measurements,
        "pins": shape.pins,
    })
}

fn get(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let shape = shape_of(&s.bodies[i])?.clone();
    let shaped = ffb_shape::shaped(&shape).map_err(engine)?;
    Ok(describe(&s.bodies[i], &shape, &shaped))
}

pub(crate) fn apply(s: &mut Session, i: usize, label: &str, shape: BodyShape) -> Result<Value, CommandError> {
    apply_named(s, i, label, shape, None)
}

/// The library name a body made from `model` takes when its base changes: the same preset's name on the other
/// base (MHR Female becomes MPFB2 Female); None for a name the user gave.
fn renamed(name: &str, model: &str) -> Option<String> {
    let rest = name.strip_prefix("MPFB2 ").or_else(|| name.strip_prefix("MHR "))?;
    let next = format!("{} {rest}", if model == "mpfb2" { "MPFB2" } else { "MHR" });
    (ffb_shape::preset(name).is_some() && ffb_shape::preset(&next).is_some() && next != name).then_some(next)
}

fn apply_named(s: &mut Session, i: usize, label: &str, shape: BodyShape, name: Option<String>) -> Result<Value, CommandError> {
    let before = s.bodies[i].clone();
    let mut next = ffb_shape::rebuild(&before, &shape).map_err(engine)?;
    if let Some(n) = name {
        next.name = n;
    }
    let shaped = ffb_shape::shaped(&shape).map_err(engine)?;
    let mut out = describe(&next, &shape, &shaped);
    s.bodies[i] = next.clone();
    let change = BodyChange { id: next.id, index: i, before: Some(Box::new(before)), after: Some(Box::new(next.clone())), light: false };
    let mut edits = vec![Edit::Bodies { label: label.into(), changes: vec![change] }];
    if s.garment.drapes.iter().any(|d| d.body == next.id) {
        let rebuilt = crate::sim_cmds::reconstruct(s, &next);
        out["conformed"] = json!(rebuilt.poses.iter().map(|p| p.0).collect::<Vec<u32>>());
        if !rebuilt.skipped.is_empty() {
            out["not_conformed"] = json!(rebuilt.skipped.iter().map(|(p, why)| json!({"panel": p, "reason": why})).collect::<Vec<Value>>());
        }
        edits.extend(crate::sim_cmds::write_poses(s, &rebuilt.poses, label));
    }
    s.record(if edits.len() == 1 { edits.remove(0) } else { Edit::Many { label: label.into(), edits } });
    Ok(out)
}

fn set(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let mut shape = shape_of(&s.bodies[i])?.clone();
    let given = a.get("sliders").and_then(Value::as_object).ok_or_else(|| bad("sliders must be an object of slider id to value, such as {\"waist\": 20}"))?;
    let stored = a.get("units").and_then(Value::as_str) == Some("stored");
    let table = ffb_shape::pack::sliders().map_err(engine)?;
    if a.get("replace").and_then(Value::as_bool).unwrap_or(false) {
        shape.sliders.clear();
    }
    for (key, v) in given {
        let base = key.split_once('.').map_or(key.as_str(), |(b, _)| b);
        let def = table.slider(base).ok_or_else(|| CommandError::new("not_found", format!("there is no body slider {key}; shape.get lists them")))?;
        match v {
            Value::Null => {
                shape.sliders.remove(key);
            }
            v => {
                let x = v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| bad(format!("{key} must be a number or null")))? as f32;
                let x = if stored { x } else { x / def.display };
                if x < def.min - 1e-4 || x > def.max + 1e-4 {
                    return Err(bad(format!("{key} must be from {} to {}", def.to_display(def.min), def.to_display(def.max))));
                }
                shape.sliders.insert(key.clone(), def.clamp(x));
            }
        }
    }
    ffb_shape::make::check_sliders(&table, &shape.sliders).map_err(bad)?;
    apply(s, i, "Body Shape", shape)
}

fn reset(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let mut shape = shape_of(&s.bodies[i])?.clone();
    let keep: Vec<String> = a.get("keep").and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
    let kept: BTreeMap<String, f32> = shape.sliders.iter().filter(|(k, _)| keep.iter().any(|w| *k == w || k.starts_with(&format!("{w}.")))).map(|(k, v)| (k.clone(), *v)).collect();
    shape.sliders = kept;
    apply(s, i, "Reset Body Shape", shape)
}

fn bases() -> Vec<Value> {
    ffb_shape::BASES.iter().map(|(id, name)| json!({"id": id, "name": name, "license": ffb_shape::make::licence(id)})).collect()
}

fn base(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let mut shape = shape_of(&s.bodies[i])?.clone();
    let model = a.get("model").and_then(Value::as_str).ok_or_else(|| bad("model must be one of mpfb2, mhr-lod1, mhr-lod0"))?;
    if !ffb_shape::BASES.iter().any(|(id, _)| *id == model) {
        return Err(bad(format!("there is no base {model}; the bases are mpfb2, mhr-lod1 and mhr-lod0")));
    }
    if shape.model == model {
        let shaped = ffb_shape::shaped(&shape).map_err(engine)?;
        let mut out = describe(&s.bodies[i], &shape, &shaped);
        out["unchanged"] = json!(true);
        return Ok(out);
    }
    let from = std::mem::replace(&mut shape.model, model.to_string());
    let had_pose = s.bodies[i].pose.len();
    let name = renamed(&s.bodies[i].name, model);
    let mut out = apply_named(s, i, "Body Base", shape.clone(), name)?;
    let kept = s.bodies[i].pose.len();
    out["from"] = json!(from);
    if shape.stance.is_none() && had_pose > kept {
        out["pose_note"] = json!(format!("{} joint rotations had no joint of the same name on {model} and were dropped; a stance carries across bases", had_pose - kept));
    }
    let shaped = ffb_shape::shaped(&shape).map_err(engine)?;
    if let Ok(r) = ffb_shape::make::reduction(&shaped) {
        out["weights"] = json!({"reduced_vertices": r.vertices, "mean_error_mm": r.mean_error_mm, "max_error_mm": r.max_error_mm});
    }
    Ok(out)
}

fn tape_report(b: &Body, shape: &BodyShape, s: &Shaped, lines: bool) -> Result<Value, CommandError> {
    let t = ffb_shape::tapes(s).map_err(engine)?;
    let fitted: BTreeMap<&str, (f32, f32)> = s.fit.as_ref().map(|f| f.pins.iter().map(|(n, _, reached, residual)| (n.as_str(), (*reached, *residual))).collect()).unwrap_or_default();
    let list: Vec<Value> = t
        .readings
        .iter()
        .map(|r| {
            let mut out = json!({"name": r.name, "label": r.label, "group": r.group.name(), "value": f64::from(r.cm) * 10.0});
            if let Some(target) = shape.pins.get(&r.name) {
                out["pinned"] = json!(target);
                if let Some((_, residual)) = fitted.get(r.name.as_str()) {
                    out["residual"] = json!(f64::from(*residual) * 10.0);
                }
            }
            if lines {
                out["points"] = json!(t.lines.iter().find(|(n, _)| *n == r.name).map(|(_, p)| p.clone()).unwrap_or_default());
            }
            out
        })
        .collect();
    let stages: Vec<Value> = s.fit.as_ref().map(|f| f.stages.iter().map(|st| json!({"group": st.group.name(), "pins": st.pins, "variables": st.variables, "worst_mm": f64::from(st.worst_cm) * 10.0})).collect()).unwrap_or_default();
    Ok(json!({"id": b.id, "name": b.name, "model": shape.model, "unit": "mm", "posed": !b.pose.is_empty(), "tapes": list, "stages": stages}))
}

fn tapes(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let shape = shape_of(&s.bodies[i])?.clone();
    let shaped = ffb_shape::shaped(&shape).map_err(engine)?;
    tape_report(&s.bodies[i], &shape, &shaped, a.get("lines").and_then(Value::as_bool).unwrap_or(true))
}

pub(crate) fn pin_tapes(s: &mut Session, i: usize, label: &str, targets: &BTreeMap<String, f64>) -> Result<Value, CommandError> {
    let mut shape = shape_of(&s.bodies[i])?.clone();
    let names = ffb_shape::tape_names();
    for (name, mm) in targets {
        if !names.iter().any(|n| n == name) {
            return Err(CommandError::new("not_found", format!("there is no tape {name}; the tapes are {}", names.join(", "))));
        }
        if !mm.is_finite() || !(50.0..=5000.0).contains(mm) {
            return Err(bad(format!("{name} must be from 50 to 5000 mm")));
        }
        shape.pins.insert(name.clone(), *mm);
    }
    apply(s, i, label, shape)?;
    let shape = shape_of(&s.bodies[i])?.clone();
    let shaped = ffb_shape::shaped(&shape).map_err(engine)?;
    tape_report(&s.bodies[i], &shape, &shaped, false)
}

fn pin(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let given = a.get("tapes").and_then(Value::as_object).ok_or_else(|| bad("tapes must be an object of tape name to millimetres, such as {\"waist\": 700}"))?;
    let mut targets = BTreeMap::new();
    for (k, v) in given {
        targets.insert(k.clone(), v.as_f64().ok_or_else(|| bad(format!("{k} must be a number of millimetres")))?);
    }
    if targets.is_empty() {
        return Err(bad("give at least one tape to pin"));
    }
    pin_tapes(s, i, "Pin Tapes", &targets)
}

fn unpin(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let mut shape = shape_of(&s.bodies[i])?.clone();
    match a.get("tapes").and_then(Value::as_array) {
        Some(list) if !list.is_empty() => {
            for v in list {
                let name = v.as_str().ok_or_else(|| bad("tapes must be tape names"))?;
                if shape.pins.remove(name).is_none() {
                    return Err(CommandError::new("not_found", format!("{name} is not pinned")));
                }
            }
        }
        _ => shape.pins.clear(),
    }
    apply(s, i, "Unpin Tapes", shape)?;
    let shape = shape_of(&s.bodies[i])?.clone();
    let shaped = ffb_shape::shaped(&shape).map_err(engine)?;
    tape_report(&s.bodies[i], &shape, &shaped, false)
}

fn csv_field(x: &str) -> String {
    if x.contains([',', '"', '\n']) {
        format!("\"{}\"", x.replace('"', "\"\""))
    } else {
        x.to_string()
    }
}

fn export_csv(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let path = crate::args::file_path(a, "path", Some("csv"))?;
    let i = pick(s, a)?;
    let shape = shape_of(&s.bodies[i])?.clone();
    let shaped = ffb_shape::shaped(&shape).map_err(engine)?;
    let report = tape_report(&s.bodies[i], &shape, &shaped, false)?;
    let mut out = String::from("kind,name,label,value,unit,pinned,residual\n");
    for t in report["tapes"].as_array().into_iter().flatten() {
        let num = |k: &str| t.get(k).and_then(Value::as_f64).map(|x| format!("{x:.1}")).unwrap_or_default();
        out.push_str(&format!("tape,{},{},{},mm,{},{}\n", csv_field(t["name"].as_str().unwrap_or("")), csv_field(t["label"].as_str().unwrap_or("")), num("value"), num("pinned"), num("residual")));
    }
    for d in &shaped.table.sliders {
        let v = shape.sliders.get(&d.id).copied().unwrap_or(d.default);
        let unit = if d.unit.is_empty() { "" } else { d.unit.as_str() };
        out.push_str(&format!("slider,{},{},{},{},,\n", csv_field(&d.id), csv_field(&d.name), d.to_display(v), unit));
    }
    crate::args::write_atomic(&path, out.as_bytes())?;
    Ok(json!({"path": path, "tapes": report["tapes"].as_array().map_or(0, Vec::len), "sliders": shaped.table.sliders.len()}))
}

pub(crate) fn posed_change(s: &mut Session, i: usize, label: &str, edit: impl FnOnce(&mut Body)) {
    let before = ffb_body::light_copy(&s.bodies[i]);
    edit(&mut s.bodies[i]);
    let b = &mut s.bodies[i];
    b.measurements = ffb_body::measure::measure(b);
    let after = ffb_body::light_copy(&s.bodies[i]);
    if after != before {
        let change = BodyChange { id: s.bodies[i].id, index: i, before: Some(Box::new(before)), after: Some(Box::new(after)), light: true };
        let mut edits = vec![Edit::Bodies { label: label.into(), changes: vec![change] }];
        let body = s.bodies[i].clone();
        if s.garment.drapes.iter().any(|d| d.body == body.id) {
            let rebuilt = crate::sim_cmds::reconstruct(s, &body);
            edits.extend(crate::sim_cmds::write_poses(s, &rebuilt.poses, label));
        }
        s.record(if edits.len() == 1 { edits.remove(0) } else { Edit::Many { label: label.into(), edits } });
    }
}

fn pose_report(b: &Body, shape: &BodyShape) -> Value {
    let stance = ffb_shape::posing::state_of(shape).ok().and_then(|p| p.stance).map(|r| json!({"name": r.name, "amount": r.amount, "mirrored": r.mirrored}));
    json!({"id": b.id, "stance": stance, "offset_mm": b.pose_offset, "posed_joints": b.pose.len(), "measurements": b.measurements})
}

pub(crate) fn stance(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let mut shape = shape_of(&s.bodies[i])?.clone();
    let mut state = ffb_shape::posing::state_of(&shape).map_err(engine)?;
    match a.get("name").and_then(Value::as_str) {
        None | Some("none") => state.stance = None,
        Some(name) => {
            let amount = a.get("amount").and_then(Value::as_f64).unwrap_or(1.0) as f32;
            if !(0.0..=1.5).contains(&amount) {
                return Err(bad("amount must be from 0 to 1.5"));
            }
            state.stance = Some(ffb_shape::posing::stance(name, amount, a.get("mirrored").and_then(Value::as_bool).unwrap_or(false)).map_err(|e| CommandError::new("not_found", e))?);
        }
    }
    if !a.get("keep_deltas").and_then(Value::as_bool).unwrap_or(false) {
        state.deltas.clear();
        state.offset = [0.0; 3];
    }
    let st = ffb_shape::posing::solve(&shape, state).map_err(engine)?;
    shape.stance = if st.state.stance.is_none() && st.state.deltas.is_empty() && st.state.offset == [0.0; 3] { None } else { Some(json!(st.state)) };
    posed_change(s, i, "Stance", |b| {
        ffb_shape::posing::apply(b, &st);
        b.shape = Some(shape.clone());
    });
    Ok(pose_report(&s.bodies[i], &shape))
}

fn state_with_pose(shape: &BodyShape, b: &Body) -> Result<ffb_shape::posing::PoseState, CommandError> {
    let mut state = ffb_shape::posing::state_of(shape).map_err(engine)?;
    if state.stance.is_none() && shape.stance.is_none() {
        state.deltas = ffb_shape::posing::deltas_from(&b.pose);
    }
    Ok(state)
}

fn hip_drag(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let mut shape = shape_of(&s.bodies[i])?.clone();
    let by = a.get("by").and_then(Value::as_array).filter(|l| l.len() == 3).ok_or_else(|| bad("by must be [x, y, z] in millimetres"))?;
    let mut d = [0.0f32; 3];
    for (o, v) in d.iter_mut().zip(by) {
        *o = v.as_f64().filter(|x| x.is_finite() && x.abs() <= 1000.0).ok_or_else(|| bad("by holds numbers up to 1000 mm"))? as f32;
    }
    let mut state = state_with_pose(&shape, &s.bodies[i])?;
    if state.stance.is_none() {
        state.stance = Some(ffb_shape::posing::stance("a_pose", 0.0, false).map_err(engine)?);
    }
    let st = ffb_shape::posing::hip_drag(&shape, state, d).map_err(engine)?;
    shape.stance = Some(json!(st.state));
    posed_change(s, i, "Hip Drag", |b| {
        ffb_shape::posing::apply(b, &st);
        b.shape = Some(shape.clone());
    });
    Ok(pose_report(&s.bodies[i], &shape))
}

fn plant(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let mut shape = shape_of(&s.bodies[i])?.clone();
    let mut state = state_with_pose(&shape, &s.bodies[i])?;
    if state.stance.is_none() {
        state.stance = Some(ffb_shape::posing::stance("a_pose", 0.0, false).map_err(engine)?);
    }
    let st = ffb_shape::posing::solve(&shape, state).map_err(engine)?;
    shape.stance = Some(json!(st.state));
    posed_change(s, i, "Plant Feet", |b| {
        ffb_shape::posing::apply(b, &st);
        b.shape = Some(shape.clone());
    });
    Ok(pose_report(&s.bodies[i], &shape))
}

fn tapes_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": {"type": "integer", "description": "Body id. Defaults to the first body with shape values."},
            "tapes": {"type": "object", "description": "Tape name to target in millimetres: height, shoulder_width, inseam, shoulder_height, neck, chest, waist, hip, arm_length, upper_arm, thigh, calf, wrist, head."}
        },
        "required": ["tapes"],
        "additionalProperties": false
    })
}

fn slider_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": {"type": "integer", "description": "Body id. Defaults to the first body with shape values."},
            "sliders": {"type": "object", "description": "Slider id to value, as shape.get shows them: most from -100 to 100 with 0 the average, height in centimetres (145 to 210), age in years (18 to 90). <id>.left or <id>.right sets one side of a slider with sides. null puts a slider back to its default."},
            "units": {"type": "string", "enum": ["display", "stored"], "description": "display (default) as shown, or stored (-1 to 1 for the -100 to 100 sliders)."},
            "replace": {"type": "boolean", "description": "Start from every slider at its default instead of the current values."}
        },
        "required": ["sliders"],
        "additionalProperties": false
    })
}

pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "shape.get",
            mcp: "shape_get",
            group: Group::Body,
            label: "Body Shape",
            description: "The body sliders of a body made from the form3d body pack: the 30 sliders in five groups (Body, Torso, Legs, Arms, Head and neck) with names, hints, ranges, defaults and values as shown, sides where set, the slider a limit held and where, the pinned height in millimetres, the adult age, the stance abduction the body asks for, and the body's measurements.",
            keys: &[],
            hints: READ,
            schema: id_schema,
            run: get,
        },
        Command {
            id: "shape.set",
            mcp: "shape_set",
            group: Group::Body,
            label: "Set Body Shape",
            description: "Set body sliders and evaluate the body again from the pack, on its base (MPFB2 or MHR; one slider table drives both). Most sliders run from -100 to 100 with 0 the average; height is centimetres and pins the height exactly; age is years and never below 18. The pose, collision settings and visibility stay; a skirt generator that follows the body redrafts. One undo step; wrap a slider drag in pattern.begin_drag and pattern.end_drag.",
            keys: &[],
            hints: SET,
            schema: slider_schema,
            run: set,
        },
        Command {
            id: "shape.reset",
            mcp: "shape_reset",
            group: Group::Body,
            label: "Reset Body Shape",
            description: "Put every body slider back to its default (the average adult at 173 cm and 30 years), except the slider ids listed in keep. One undo step.",
            keys: &[],
            hints: SET,
            schema: || json!({"type": "object", "properties": {"id": {"type": "integer"}, "keep": {"type": "array", "items": {"type": "string"}, "description": "Slider ids to keep, such as [\"height\", \"form\"]."}}, "required": [], "additionalProperties": false}),
            run: reset,
        },
        Command {
            id: "shape.base",
            mcp: "shape_base",
            group: Group::Body,
            label: "Body Base",
            description: "Evaluate a body made from the pack on another base, keeping its sliders, pinned tapes, stance, collision settings and visibility: mpfb2 (MPFB2, CC0), mhr-lod1 (the Momentum Human Rig, Apache-2.0) or mhr-lod0 (MHR's fine mesh). One slider table drives every base, but the bases do not measure alike at the same values (MHR is fuller at the presets); pin tapes with shape.pin to keep measurements across a change. Joint rotations set without a stance are kept only for joints of the same name. Drapes baked on the old mesh are not carried over (the reply lists them); bake again on the new base. One undo step.",
            keys: &[],
            hints: SET,
            schema: || json!({"type": "object", "properties": {"id": {"type": "integer"}, "model": {"type": "string", "enum": ["mpfb2", "mhr-lod1", "mhr-lod0"], "description": "The base to evaluate on."}}, "required": ["model"], "additionalProperties": false}),
            run: base,
        },
        Command {
            id: "shape.tapes",
            mcp: "shape_tapes",
            group: Group::Body,
            label: "Body Tapes",
            description: "The tape measures of a body made from the body pack, in millimetres on the standing body: height, shoulder width, inseam, shoulder height, and the neck, chest, waist, hip, upper arm, thigh, calf, wrist and head girths and the arm length, each with its group (frame, torso, limbs, extremities), its pinned target and residual when pinned, and with lines its points for drawing. stages reports the last solve's largest residual after each stage.",
            keys: &[],
            hints: READ,
            schema: || json!({"type": "object", "properties": {"id": {"type": "integer"}, "lines": {"type": "boolean", "description": "Include each tape's points in millimetres. Default true."}}, "required": [], "additionalProperties": false}),
            run: tapes,
        },
        Command {
            id: "shape.pin",
            mcp: "shape_pin",
            group: Group::Body,
            label: "Pin Tapes",
            description: "Pin tape measures to targets in millimetres and fit the body to them with the staged solver: the frame first (height, shoulders, inseam), then the torso girths, then the limbs, then the wrist and head, each stage holding the pins before it, from the shape the sliders give. Height is pinned exactly; the other pins are met as closely as the body's shape allows and the reply gives each residual. Pins stay while sliders move, so a pinned waist holds when body fat changes. One undo step.",
            keys: &[],
            hints: SET,
            schema: tapes_schema,
            run: pin,
        },
        Command {
            id: "shape.unpin",
            mcp: "shape_unpin",
            group: Group::Body,
            label: "Unpin Tapes",
            description: "Release pinned tapes (all of them when tapes is left out); the body relaxes back toward the shape its sliders give. One undo step.",
            keys: &[],
            hints: SET,
            schema: || json!({"type": "object", "properties": {"id": {"type": "integer"}, "tapes": {"type": "array", "items": {"type": "string"}, "description": "Tape names to release; default all."}}, "required": [], "additionalProperties": false}),
            run: unpin,
        },
        Command {
            id: "shape.export_csv",
            mcp: "shape_export_csv",
            group: Group::Export,
            label: "Export Body Measurements",
            description: "Write a body's tape measures (value, pinned target and residual in millimetres) and its slider values to a CSV file.",
            keys: &[],
            hints: FILE_OUT,
            schema: || json!({"type": "object", "properties": {"id": {"type": "integer"}, "path": {"type": "string", "x-ffb-path": "file", "description": "Absolute path of the .csv file to write."}}, "required": ["path"], "additionalProperties": false}),
            run: export_csv,
        },
        Command {
            id: "body.stance",
            mcp: "body_stance",
            group: Group::Body,
            label: "Stance",
            description: "Pose a body made from the pack in one of form3d's named stances (a_pose, t_pose, relaxed, attention, contrapposto, hands_on_hips, arms_crossed, hands_clasped_front, hands_behind_back, the walk keys walk_contact, walk_down, walk_passing and walk_up, stride, seated_chair, seated_floor, seated_cross_legged, kneeling, kneeling_one_knee, squat, reach_up, arms_up, wave, thinking), scaled by amount and optionally mirrored. Standing stances are planted on the floor with both feet by the two-leg solve, seated ones sit on their seat height, kneeling ones rest on their lowest point; arms and thighs open wider on fuller bodies. Joint limits hold. The stance is kept, so a slider change poses the new body the same way. none clears it. One undo step.",
            keys: &[],
            hints: SET,
            schema: || json!({"type": "object", "properties": {"id": {"type": "integer"}, "name": {"type": "string", "description": "Stance name, or none."}, "amount": {"type": "number", "minimum": 0, "maximum": 1.5, "default": 1}, "mirrored": {"type": "boolean", "default": false}, "keep_deltas": {"type": "boolean", "default": false, "description": "Keep the per-joint changes and hip moves made on top of the stance."}}, "required": ["name"], "additionalProperties": false}),
            run: stance,
        },
        Command {
            id: "body.hip_drag",
            mcp: "body_hip_drag",
            group: Group::Body,
            label: "Hip Drag",
            description: "Move the hips of a body made from the pack by a world offset in millimetres while both feet stay where they are: the pelvis moves rigidly and each leg is solved back to its planted ankle with the foot held flat. Standing, the up and down part goes into the knees; seated or kneeling, it moves the body. One undo step; wrap a drag in pattern.begin_drag and pattern.end_drag.",
            keys: &[],
            hints: SET,
            schema: || json!({"type": "object", "properties": {"id": {"type": "integer"}, "by": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "unit": "mm"}}, "required": ["by"], "additionalProperties": false}),
            run: hip_drag,
        },
        Command {
            id: "body.plant",
            mcp: "body_plant",
            group: Group::Body,
            label: "Plant Feet",
            description: "Stand a posed body made from the pack on the floor with both feet: the legs are solved so each ankle sits at its foot's height above the floor, at the pose's foot angle, and the body is lowered so neither foot floats or sinks. The joint rotations of the pose are kept. One undo step.",
            keys: &[],
            hints: SET,
            schema: || json!({"type": "object", "properties": {"id": {"type": "integer"}}, "required": [], "additionalProperties": false}),
            run: plant,
        },
    ]
}
