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
        CommandError::new("not_found", format!("{} has no shape values: with the body pack installed (body.pack), add MPFB2 Female or MPFB2 Male with body.load_default", b.name))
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
    let before = s.bodies[i].clone();
    let next = ffb_shape::rebuild(&before, &shape).map_err(engine)?;
    let shaped = ffb_shape::shaped(&shape).map_err(engine)?;
    let mut out = describe(&next, &shape, &shaped);
    s.bodies[i] = next.clone();
    let change = BodyChange { id: next.id, index: i, before: Some(Box::new(before)), after: Some(Box::new(next.clone())), light: false };
    let mut edits = vec![Edit::Bodies { label: label.into(), changes: vec![change] }];
    if s.garment.drapes.iter().any(|d| d.body == next.id) {
        let rebuilt = crate::sim_cmds::reconstruct(s, &next);
        out["conformed"] = json!(rebuilt.poses.iter().map(|p| p.0).collect::<Vec<u32>>());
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
            description: "Set body sliders and evaluate the body again from the pack: the same values make the same body on the MPFB2 and MHR bases. Most sliders run from -100 to 100 with 0 the average; height is centimetres and pins the height exactly; age is years and never below 18. The pose, collision settings and visibility stay; a skirt generator that follows the body redrafts. One undo step; wrap a slider drag in pattern.begin_drag and pattern.end_drag.",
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
    ]
}
