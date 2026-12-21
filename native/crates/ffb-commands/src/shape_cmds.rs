use std::collections::BTreeMap;

use ffb_body::{Body, BodyChange, BodyShape};
use ffb_shape::make::Shaped;
use serde_json::{json, Value};

use crate::{Command, CommandError, Edit, Group, Session, READ, SET};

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
    let out = describe(&next, &shape, &shaped);
    s.bodies[i] = next.clone();
    let change = BodyChange { id: next.id, index: i, before: Some(Box::new(before)), after: Some(Box::new(next)), light: false };
    s.record(Edit::Bodies { label: label.into(), changes: vec![change] });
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
    ]
}
