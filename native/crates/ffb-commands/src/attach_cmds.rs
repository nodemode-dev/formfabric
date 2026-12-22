//! Accessories worn on a body made from the pack (bracelet, necklace, belt, hat, glasses), bound through form3d's
//! frg-attach so they follow every pose and shape, drawn with the body and, when they collide, in the way of
//! garments and hair.

use ffb_body::{light_copy, Accessory, Body, BodyChange};
use ffb_shape::attach::{self, Mesh, Posed, KINDS};
use serde_json::{json, Value};

use crate::shape_cmds::{pick, shape_of};
use crate::{Command, CommandError, Edit, Group, Session, READ, SET, WRITE};

const HAIR_WIDTH: f32 = 2.5;

fn bad(message: impl Into<String>) -> CommandError {
    CommandError::new("bad_args", message)
}

fn engine(e: String) -> CommandError {
    CommandError::new("invalid_geometry", e)
}

/// Every visible accessory's world mesh on the body as posed now; one that cannot be placed is left out.
pub(crate) fn worn(body: &Body, colliding_only: bool) -> Vec<(u32, Mesh)> {
    if body.accessories.is_empty() {
        return Vec::new();
    }
    let p = Posed::of(body);
    body.accessories.iter().filter(|a| a.visible && (!colliding_only || a.collide)).filter_map(|a| attach::place(&p, a).ok().map(|m| (a.id, m))).collect()
}

fn ribbons(strands: &[Vec<[f32; 3]>], out: &mut Mesh) {
    for s in strands {
        if s.len() < 2 {
            continue;
        }
        let base = out.0.len() as u32;
        for (i, q) in s.iter().enumerate() {
            let (a, b) = (s[i.saturating_sub(1)], s[(i + 1).min(s.len() - 1)]);
            let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let side = ffb_body::math::normalize(ffb_body::math::cross(d, [0.0, 0.0, 1.0]));
            let side = if side.iter().all(|x| x.is_finite()) && ffb_body::math::length(side) > 0.5 { side } else { [1.0, 0.0, 0.0] };
            let w = HAIR_WIDTH * (1.0 - 0.7 * i as f32 / (s.len() - 1) as f32);
            out.0.push([q[0] - side[0] * w, q[1] - side[1] * w, q[2] - side[2] * w]);
            out.0.push([q[0] + side[0] * w, q[1] + side[1] * w, q[2] + side[2] * w]);
        }
        for i in 0..(s.len() as u32 - 1) {
            let (a, b, c, d) = (base + 2 * i, base + 2 * i + 1, base + 2 * i + 3, base + 2 * i + 2);
            out.1.push([a, b, c]);
            out.1.push([a, c, d]);
            out.1.push([a, c, b]);
            out.1.push([a, d, c]);
        }
    }
}

/// What is drawn with the body beyond its skin: its accessories and the strands of its last hair check, as one
/// mesh whose vertices follow the body's own.
pub(crate) fn extras(body: &Body) -> Mesh {
    let mut out: Mesh = (Vec::new(), Vec::new());
    for (_, (pos, tri)) in worn(body, false) {
        let base = out.0.len() as u32;
        out.0.extend(pos);
        out.1.extend(tri.into_iter().map(|t| [t[0] + base, t[1] + base, t[2] + base]));
    }
    ribbons(&body.hair, &mut out);
    if let Some((pos, tri)) = ffb_shape::look::mesh(body) {
        let base = out.0.len() as u32;
        out.0.extend(pos);
        out.1.extend(tri.into_iter().map(|t| t.map(|v| v + base)));
    }
    out
}

pub(crate) const SKIN_RGB: [u8; 3] = [222, 179, 153];
const HAIR_RGB: [u8; 3] = [66, 44, 30];

fn accessory_rgb(kind: &str) -> [u8; 3] {
    match kind {
        "bracelet" | "necklace" => [201, 162, 74],
        "belt" => [92, 58, 38],
        "hat" => [58, 52, 48],
        _ => [28, 28, 30],
    }
}

/// One colour per vertex of `extras`, in its order: each accessory in its own material colour, the hair check's
/// strands in a hair colour, so neither reads as skin.
pub(crate) fn extra_colors(body: &Body) -> Vec<[u8; 3]> {
    let mut out = Vec::new();
    if !body.accessories.is_empty() {
        let p = Posed::of(body);
        for a in body.accessories.iter().filter(|a| a.visible) {
            if let Ok((pos, _)) = attach::place(&p, a) {
                out.extend(std::iter::repeat_n(accessory_rgb(&a.kind), pos.len()));
            }
        }
    }
    let strands: usize = body.hair.iter().filter(|s| s.len() >= 2).map(|s| 2 * s.len()).sum();
    out.extend(std::iter::repeat_n(HAIR_RGB, strands));
    out.extend(ffb_shape::look::colors(body));
    out
}

fn record(s: &mut Session, i: usize, label: &str, before: Body) {
    let after = light_copy(&s.bodies[i]);
    if after != before {
        let change = BodyChange { id: s.bodies[i].id, index: i, before: Some(Box::new(before)), after: Some(Box::new(after)), light: true };
        s.record(Edit::Bodies { label: label.into(), changes: vec![change] });
    }
}

fn describe(body: &Body, a: &Accessory, p: &Posed) -> Value {
    let binding = a.attachment.get("binding").cloned().unwrap_or(Value::Null);
    let mut out = json!({"accessory": a.id, "name": a.name, "kind": a.kind, "size_mm": a.size, "collide": a.collide, "visible": a.visible, "binding": binding});
    match attach::place(p, a) {
        Ok((pos, tri)) => {
            let n = pos.len().max(1) as f32;
            let c = pos.iter().fold([0.0f32; 3], |m, q| [m[0] + q[0] / n, m[1] + q[1] / n, m[2] + q[2] / n]);
            out["centre_mm"] = json!(c);
            out["triangles"] = json!(tri.len());
        }
        Err(e) => out["error"] = json!(e),
    }
    out["body"] = json!(body.id);
    out
}

fn index_of(b: &Body, a: &Value) -> Result<usize, CommandError> {
    let id = a.get("accessory").and_then(Value::as_u64).ok_or_else(|| bad("accessory must be an accessory id from attach.list"))? as u32;
    b.accessories.iter().position(|x| x.id == id).ok_or_else(|| CommandError::new("not_found", format!("body {} has no accessory {id}", b.id)))
}

fn add(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    shape_of(&s.bodies[i])?;
    let kind = a.get("kind").and_then(Value::as_str).ok_or_else(|| bad(format!("kind must be one of {}", KINDS.join(", "))))?;
    let side = a.get("side").and_then(Value::as_str).unwrap_or("left");
    if side != "left" && side != "right" {
        return Err(bad("side must be left or right"));
    }
    let clearance = match a.get("clearance").and_then(Value::as_f64) {
        Some(x) if (0.0..=50.0).contains(&x) => x as f32,
        Some(_) => return Err(bad("clearance must be from 0 to 50 mm")),
        None => match kind {
            "belt" => 12.0,
            "glasses" => 0.0,
            _ => 3.0,
        },
    };
    let (att, size, profile) = attach::fit(&s.bodies[i], kind, side, clearance).map_err(engine)?;
    let before = light_copy(&s.bodies[i]);
    let b = &mut s.bodies[i];
    let id = b.accessories.iter().map(|x| x.id).max().unwrap_or(0) + 1;
    let name = a.get("name").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| if kind == "bracelet" { format!("{kind} ({side})") } else { kind.to_string() });
    b.accessories.push(Accessory {
        id,
        name,
        kind: kind.into(),
        size,
        profile,
        attachment: serde_json::to_value(&att).map_err(|e| engine(e.to_string()))?,
        collide: a.get("collide").and_then(Value::as_bool).unwrap_or(true),
        visible: true,
    });
    let p = Posed::of(&s.bodies[i]);
    let out = describe(&s.bodies[i], s.bodies[i].accessories.last().unwrap_or(&Accessory::default()), &p);
    record(s, i, "Add Accessory", before);
    Ok(out)
}

fn list(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let b = &s.bodies[i];
    let p = Posed::of(b);
    Ok(json!({"body": b.id, "accessories": b.accessories.iter().map(|x| describe(b, x, &p)).collect::<Vec<Value>>(), "kinds": KINDS}))
}

fn set(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let k = index_of(&s.bodies[i], a)?;
    if a.get("scale").and_then(Value::as_f64).is_some_and(|v| !(0.5..=2.0).contains(&v)) {
        return Err(bad("scale must be from 0.5 to 2"));
    }
    let before = light_copy(&s.bodies[i]);
    {
        let x = &mut s.bodies[i].accessories[k];
        if let Some(n) = a.get("name").and_then(Value::as_str) {
            x.name = n.to_string();
        }
        if let Some(v) = a.get("collide").and_then(Value::as_bool) {
            x.collide = v;
        }
        if let Some(v) = a.get("visible").and_then(Value::as_bool) {
            x.visible = v;
        }
        if let Some(v) = a.get("scale").and_then(Value::as_f64) {
            x.size = x.size.map(|c| c * v as f32);
            x.profile.iter_mut().for_each(|r| *r *= v as f32);
        }
    }
    record(s, i, "Accessory", before);
    let p = Posed::of(&s.bodies[i]);
    Ok(describe(&s.bodies[i], &s.bodies[i].accessories[k], &p))
}

fn remove(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let k = index_of(&s.bodies[i], a)?;
    let before = light_copy(&s.bodies[i]);
    let gone = s.bodies[i].accessories.remove(k);
    record(s, i, "Remove Accessory", before);
    Ok(json!({"body": s.bodies[i].id, "removed": gone.id, "left": s.bodies[i].accessories.len()}))
}

fn id_prop() -> Value {
    json!({"type": "integer", "description": "Body id. Defaults to the first body with shape values."})
}

pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "attach.add",
            mcp: "attach_add",
            group: Group::Body,
            label: "Add Accessory",
            description: "Put an accessory on a body made from the pack, fitted to it where it goes and bound through form3d's frg-attach so it follows every pose, stance and shape change: bracelet (round the wrist, bound to the forearm; side left or right), necklace (round the base of the neck), belt (a band round the waist, bound to the pelvis), hat (a crown and brim round the head above the brow) or glasses (two lenses, a bridge and temples, bound to the surface of the nose bridge). Each is sized from the body where it goes plus clearance: bracelet, necklace and belt follow the outline of the wrist, neck base or waist (the nearest surface in each direction, so hanging arms are not counted), the hat the head's girth. It is drawn with the body and, with collide on (the default), garments and hair collide with it. One undo step.",
            keys: &[],
            hints: WRITE,
            schema: || json!({"type": "object", "properties": {"id": id_prop(), "kind": {"type": "string", "enum": KINDS}, "side": {"type": "string", "enum": ["left", "right"], "default": "left"}, "name": {"type": "string"}, "clearance": {"type": "number", "minimum": 0, "maximum": 50, "unit": "mm", "description": "Gap to the skin. Default 3, the belt 12 (room for a fitted garment under it), glasses 0."}, "collide": {"type": "boolean", "default": true}}, "required": ["kind"], "additionalProperties": false}),
            run: add,
        },
        Command {
            id: "attach.list",
            mcp: "attach_list",
            group: Group::Body,
            label: "Accessories",
            description: "A body's accessories: id, name, kind, size in millimetres, whether it collides and shows, its frg-attach binding (a joint, or a triangle and barycentric point), and where its centre is on the body as posed now.",
            keys: &[],
            hints: READ,
            schema: || json!({"type": "object", "properties": {"id": id_prop()}, "required": [], "additionalProperties": false}),
            run: list,
        },
        Command {
            id: "attach.set",
            mcp: "attach_set",
            group: Group::Body,
            label: "Accessory",
            description: "Change an accessory: its name, whether it collides with garments and hair, whether it shows, or its size by a scale factor. One undo step.",
            keys: &[],
            hints: SET,
            schema: || json!({"type": "object", "properties": {"id": id_prop(), "accessory": {"type": "integer"}, "name": {"type": "string"}, "collide": {"type": "boolean"}, "visible": {"type": "boolean"}, "scale": {"type": "number", "minimum": 0.5, "maximum": 2}}, "required": ["accessory"], "additionalProperties": false}),
            run: set,
        },
        Command {
            id: "attach.remove",
            mcp: "attach_remove",
            group: Group::Body,
            label: "Remove Accessory",
            description: "Take an accessory off its body. One undo step.",
            keys: &[],
            hints: WRITE,
            schema: || json!({"type": "object", "properties": {"id": id_prop(), "accessory": {"type": "integer"}}, "required": ["accessory"], "additionalProperties": false}),
            run: remove,
        },
    ]
}
