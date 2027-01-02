use ffb_pattern::trim::accessory::{build, color_of, kind_named, parts_of, solid, Kind, KINDS, MAX_PARTS, SHAPES};
use ffb_pattern::trim::solid::{finish_named, Solid, FINISHES};
use ffb_pattern::trim::zipparts::{zip_parts, PULLS, TEETH};
use ffb_pattern::trim::{next_hardware_id, next_style_id, param};
use ffb_pattern::{Anchor, Garment, Hardware, Style, StyleKind};
use serde_json::{json, Value};

use super::common::*;
use crate::{Command, CommandError, Group, Session, DESTROY, READ, SET, WRITE};

const PLACED: [StyleKind; 2] = [StyleKind::Button, StyleKind::Trim];
const MAX_ROW: usize = 200;

fn names(l: impl Iterator<Item = &'static str>) -> Vec<&'static str> {
    l.collect()
}

fn kind_prop(what: &str) -> Value {
    json!({"type": "string", "enum": names(KINDS.iter().map(|k| k.id)), "description": what})
}

fn finish_prop() -> Value {
    json!({"type": "string", "enum": names(FINISHES.iter().map(|f| f.name)), "description": "What it is made of. Every part that names no finish of its own takes it; it sets the colour, the shine and the weight."})
}

fn color_prop(what: &str) -> Value {
    json!({"type": "array", "items": {"type": "number", "minimum": 0, "maximum": 1}, "minItems": 3, "maxItems": 3, "description": what})
}

fn parts_prop() -> Value {
    json!({
        "type": "array", "minItems": 1, "maxItems": MAX_PARTS, "items": {"type": "object"},
        "description": "The shapes a custom accessory is built from, in mm, with x and y along the cloth and z out of it (the cloth is z 0). Each is {shape, at: [x, y, z], turn: [x, y, z] in degrees, finish, color} and: disc {radius, depth, dish, holes, hole_radius, spread}; ball {radius, squash}; lathe {profile: [[radius, height], ...] from the foot outward and up, sides, flat}; plate {outline: [[x, y], ...], depth, soft, holes: [[x, y, radius] or [[x, y], ...], ...]}; cuboid {size: [width, height, depth], round, soft, holes}; ring {radius, wire, high}; loop {size: [width, height], round, wire, high}; wire {path: [[x, y, z], ...], wire, high, closed, smooth}. accessory.kinds with a kind gives the parts of a ready-made one to start from."
    })
}

fn look_props(mut props: Value) -> Value {
    props["width"] = num("Size in mm: how wide the accessory is.", 1.0, 300.0, Some("mm"));
    props["finish"] = finish_prop();
    props["color"] = color_prop("Colour as [red, green, blue], each 0 to 1, in place of the finish's own.");
    props
}

fn kinds_schema() -> Value {
    obj(json!({"kind": kind_prop("Give this one kind together with the parts it is built from.")}), &[])
}

fn kind_value(k: &Kind) -> Value {
    json!({"kind": k.id, "label": k.label, "family": k.family, "width": k.width, "finish": k.finish, "fastens_to": k.fastens})
}

fn kinds(_: &mut Session, a: &Value) -> Result<Value, CommandError> {
    if let Some(id) = text(a, "kind") {
        let k = kind_named(id).ok_or_else(|| bad(format!("there is no accessory kind {id}")))?;
        let mut out = kind_value(k);
        out["parts"] = parts_of(k.id, k.width);
        return Ok(out);
    }
    let finishes: Vec<Value> = FINISHES.iter().map(|f| json!({"finish": f.name, "color": f.color, "metal": f.metal, "rough": f.rough, "grams_per_cm3": f.density})).collect();
    Ok(json!({
        "count": KINDS.len(), "kinds": KINDS.iter().map(kind_value).collect::<Vec<_>>(), "finishes": finishes, "shapes": SHAPES,
        "zip": {"teeth": TEETH, "pulls": PULLS, "style_params": "preset (teeth), width, finish, color, tape_color, pull, pull_parts"}
    }))
}

struct Made {
    kind: StyleKind,
    name: String,
    params: Value,
}

/// Writes the size and the weight the simulation reads from the solid itself.
fn measure(params: &mut Value, s: &Solid) {
    let (lo, hi) = s.bounds();
    let round = |x: f64| (x * 100.0).round() / 100.0;
    params["width"] = json!(round(f64::from((hi[0] - lo[0]).max(hi[1] - lo[1]))).clamp(0.5, 300.0));
    params["thickness"] = json!(round(f64::from(hi[2] - lo[2].min(0.0))).clamp(0.1, 200.0));
    params["weight"] = json!(round(s.weight()).clamp(0.01, 500.0));
}

fn look(a: &Value, params: &mut Value) -> Result<(), CommandError> {
    if let Some(f) = text(a, "finish") {
        params["finish"] = json!(finish_named(f).ok_or_else(|| bad(format!("there is no finish {f}; accessory.kinds lists them")))?.name);
        if a.get("color").is_none() {
            params.as_object_mut().map(|m| m.remove("color"));
        }
    }
    if let Some(c) = a.get("color").filter(|c| !c.is_null()) {
        params["color"] = json!(color_of(c).ok_or_else(|| bad("color must be [red, green, blue], each 0 to 1"))?);
    }
    Ok(())
}

fn solid_of(params: &Value) -> Result<Solid, CommandError> {
    let finish = params.get("finish").and_then(Value::as_str).unwrap_or("nickel");
    let mut s = build(&params["parts"], finish, params.get("color").and_then(color_of)).map_err(bad)?;
    s.scale(params.get("scale").and_then(Value::as_f64).unwrap_or(1.0));
    Ok(s)
}

fn make(a: &Value) -> Result<Made, CommandError> {
    let of = text(a, "kind").map(|id| kind_named(id).ok_or_else(|| bad(format!("there is no accessory kind {id}; accessory.kinds lists them")))).transpose()?;
    let custom = a.get("parts").filter(|p| !p.is_null());
    let width = number(a, "width");
    if width.is_some_and(|w| !(1.0..=300.0).contains(&w)) {
        return Err(bad("width must be between 1 and 300"));
    }
    let (parts, finish, label) = match (custom, of) {
        (Some(p), k) => (p.clone(), k.map_or("nickel", |k| k.finish), k.map_or("Accessory", |k| k.label)),
        (None, Some(k)) => (parts_of(k.id, width.unwrap_or(k.width)), k.finish, k.label),
        (None, None) => return Err(bad("give kind for a ready-made accessory, or parts for one of your own")),
    };
    let button = of.is_some_and(|k| k.family == "button");
    let mut params = json!({"parts": parts, "finish": finish, "collision": true, "stiffness": 1.0});
    if let Some(k) = of.filter(|_| custom.is_none()) {
        params["accessory"] = json!(k.id);
    }
    look(a, &mut params)?;
    let mut s = solid_of(&params)?;
    if let (Some(w), true) = (width, custom.is_some()) {
        let (lo, hi) = s.bounds();
        let k = w / f64::from((hi[0] - lo[0]).max(hi[1] - lo[1])).max(1.0e-3);
        params["scale"] = json!(k);
        s.scale(k);
    }
    measure(&mut params, &s);
    if serde_json::to_string(&params).map_or(true, |t| t.len() > 65_536) {
        return Err(bad("the parts are larger than 64 KiB"));
    }
    let name = clean_text(a, "name")?.unwrap_or_else(|| label.to_string());
    Ok(Made { kind: if button { StyleKind::Button } else { StyleKind::Trim }, name, params })
}

fn add_style(g: &mut Garment, m: Made) -> u32 {
    let id = next_style_id(g);
    g.styles.push(Style { id, kind: m.kind, name: m.name, params: m.params, mesh: None });
    id
}

fn summary(g: &Garment, id: u32) -> Value {
    let Some(style) = g.styles.iter().find(|x| x.id == id) else { return Value::Null };
    let triangles = solid(style).map_or(0, |s| s.triangles.len());
    json!({"style": id, "name": style.name, "kind": kind_name(style.kind), "width": param(style, "width", 0.0), "thickness": param(style, "thickness", 0.0), "weight": param(style, "weight", 0.0), "finish": style.params["finish"], "triangles": triangles})
}

fn create_schema() -> Value {
    obj(look_props(json!({"kind": kind_prop("A ready-made accessory. With parts it only names what the custom one is close to."), "parts": parts_prop(), "name": {"type": "string", "description": "Name of the accessory."}})), &[])
}

fn create(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let made = make(a)?;
    let before = s.garment.clone();
    let id = add_style(&mut s.garment, made);
    record(s, "New Accessory", before);
    Ok(summary(&s.garment, id))
}

fn edit_schema() -> Value {
    obj(look_props(json!({"style": ident("Style id of the accessory."), "parts": parts_prop(), "name": {"type": "string", "description": "New name."}})), &["style"])
}

fn edit(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let id = style_of(&s.garment, required_id(a, "style")?, &PLACED)?.id;
    let index = s.garment.styles.iter().position(|x| x.id == id).unwrap_or(0);
    let mut style = s.garment.styles[index].clone();
    if style.mesh.is_some() && (a.get("parts").is_some() || a.get("width").is_some()) {
        return Err(bad("an imported mesh keeps its shape and size; import it again with another scale"));
    }
    look(a, &mut style.params)?;
    if let Some(n) = clean_text(a, "name")? {
        style.name = n;
    }
    if style.mesh.is_none() {
        let old = param(&style, "width", 12.0);
        let wide = number(a, "width");
        if wide.is_some_and(|w| !(1.0..=300.0).contains(&w)) {
            return Err(bad("width must be between 1 and 300"));
        }
        if let Some(p) = a.get("parts").filter(|p| !p.is_null()) {
            style.params["parts"] = p.clone();
            style.params.as_object_mut().map(|m| (m.remove("accessory"), m.remove("scale")));
        } else if style.params.get("parts").is_none() {
            style.params["parts"] = parts_of("button_4_hole", old);
        }
        let own = style.params.get("accessory").and_then(Value::as_str).and_then(kind_named);
        if let (Some(w), Some(k)) = (wide, own) {
            style.params["parts"] = parts_of(k.id, w);
        }
        let mut solid = solid_of(&style.params)?;
        if let (Some(w), None) = (wide, own) {
            let (lo, hi) = solid.bounds();
            let k = w / f64::from((hi[0] - lo[0]).max(hi[1] - lo[1])).max(1.0e-3);
            style.params["scale"] = json!(param(&style, "scale", 1.0) * k);
            solid.scale(k);
        }
        measure(&mut style.params, &solid);
    }
    if style == s.garment.styles[index] {
        return Ok(json!({"changed": false, "accessory": summary(&s.garment, id)}));
    }
    let before = s.garment.clone();
    s.garment.styles[index] = style;
    record(s, "Edit Accessory", before);
    Ok(json!({"changed": true, "accessory": summary(&s.garment, id)}))
}

fn style_or_new(s: &mut Session, a: &Value) -> Result<u32, CommandError> {
    if a.get("style").is_some_and(|x| !x.is_null()) {
        return Ok(style_of(&s.garment, required_id(a, "style")?, &PLACED)?.id);
    }
    let made = make(a)?;
    let same = s.garment.styles.iter().find(|x| x.kind == made.kind && x.params == made.params && (x.name == made.name || a.get("name").is_none())).map(|x| x.id);
    Ok(same.unwrap_or_else(|| add_style(&mut s.garment, made)))
}

fn put(g: &mut Garment, style: u32, panel: u32, local: [f64; 2], rotation: f64) -> Result<u32, CommandError> {
    if !inside(panel_of(g, panel)?, local) {
        return Err(geometry(format!("the point {:.1}, {:.1} lies outside panel {panel}", local[0], local[1])));
    }
    let id = next_hardware_id(g);
    g.hardware.push(Hardware { id, style, anchor: Anchor { panel, point: local }, rotation, fastened_to: None });
    Ok(id)
}

fn join(g: &mut Garment, a: u32, b: u32) {
    for h in g.hardware.iter_mut() {
        if h.id == a || h.id == b {
            h.fastened_to = Some(if h.id == a { b } else { a });
        } else if h.fastened_to == Some(a) || h.fastened_to == Some(b) {
            h.fastened_to = None;
        }
    }
}

fn place_props() -> Value {
    look_props(json!({
        "style": ident("Style id of an accessory that exists. Leave it out to make one from kind or parts."),
        "kind": kind_prop("A ready-made accessory, when style is not given."),
        "parts": parts_prop(),
        "name": {"type": "string", "description": "Name of a new accessory."},
        "panel": ident("Panel it is attached to."),
        "space": space(),
        "rotation": num("Turn about the surface normal.", -360.0, 360.0, Some("deg"))
    }))
}

fn add_schema() -> Value {
    let mut props = place_props();
    props["point"] = xy("Where on the panel; it must lie inside the outline.");
    obj(props, &["panel", "point"])
}

fn undoing<T>(s: &mut Session, run: impl FnOnce(&mut Session) -> Result<T, CommandError>, label: &str) -> Result<T, CommandError> {
    let before = s.garment.clone();
    match run(s) {
        Ok(out) => {
            record(s, label, before);
            Ok(out)
        }
        Err(e) => {
            s.garment = before;
            Err(e)
        }
    }
}

fn add(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    undoing(
        s,
        |s| {
            let style = style_or_new(s, a)?;
            let panel = panel_of(&s.garment, required_id(a, "panel")?)?;
            let point = optional_vec2(a, "point")?.ok_or_else(|| bad("point is required"))?;
            let (id, local) = (panel.id, local_point(panel, point, text(a, "space") != Some("local")));
            let hardware = put(&mut s.garment, style, id, local, number_or(a, "rotation", 0.0))?;
            Ok(json!({"hardware": hardware, "anchor": {"panel": id, "point": local}, "accessory": summary(&s.garment, style)}))
        },
        "Add Accessory",
    )
}

fn row_schema() -> Value {
    let mut props = place_props();
    props["from"] = xy("Where the first one goes.");
    props["to"] = xy("Where the last one goes.");
    props["count"] = int("How many.", 1.0, MAX_ROW as f64);
    props["partner"] = json!({
        "type": "object",
        "description": "The other half of each pair, such as buttonholes or stud halves: {kind or style, panel, from, to, rotation}. kind buttonhole makes buttonholes as long as the buttons need. Each half fastens to the one it meets unless fasten is false.",
        "properties": {
            "style": ident("Style id of the partner; a buttonhole, button or trim style."),
            "kind": {"type": "string", "description": "buttonhole, or an accessory kind."},
            "panel": ident("Panel of the partners."), "from": xy("Where the first partner goes."), "to": xy("Where the last partner goes."),
            "rotation": num("Turn of the partners.", -360.0, 360.0, Some("deg"))
        },
        "required": ["panel", "from", "to"], "additionalProperties": false
    });
    props["fasten"] = json!({"type": "boolean", "default": true, "description": "Fasten every pair."});
    obj(props, &["panel", "from", "to", "count"])
}

fn line(s: &mut Session, a: &Value, style: u32, count: usize) -> Result<Vec<u32>, CommandError> {
    let panel = panel_of(&s.garment, required_id(a, "panel")?)?;
    let world = text(a, "space") != Some("local");
    let end = |key: &str| optional_vec2(a, key)?.map(|p| local_point(panel, p, world)).ok_or_else(|| bad(format!("{key} is required")));
    let (from, to, id) = (end("from")?, end("to")?, panel.id);
    let turn = number_or(a, "rotation", 0.0);
    (0..count)
        .map(|k| {
            let t = if count > 1 { k as f64 / (count - 1) as f64 } else { 0.0 };
            put(&mut s.garment, style, id, [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t], turn)
        })
        .collect()
}

fn hole_for(g: &mut Garment, style: u32) -> u32 {
    let need = g.styles.iter().find(|x| x.id == style).map_or(14.0, |x| param(x, "width", 12.0) + param(x, "thickness", 3.0).min(6.0));
    let length = (need * 2.0).round() / 2.0;
    if let Some(x) = g.styles.iter().find(|x| x.kind == StyleKind::Buttonhole && (param(x, "length", 0.0) - length).abs() < 0.01) {
        return x.id;
    }
    let mut params = ffb_pattern::trim::defaults(StyleKind::Buttonhole);
    params["length"] = json!(length.clamp(1.0, 100.0));
    add_style(g, Made { kind: StyleKind::Buttonhole, name: format!("Buttonhole {length} mm"), params })
}

fn row(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let count = count(a, "count").filter(|c| (1..=MAX_ROW).contains(c)).ok_or_else(|| bad(format!("count must be from 1 to {MAX_ROW}")))?;
    undoing(
        s,
        |s| {
            let style = style_or_new(s, a)?;
            let made = line(s, a, style, count)?;
            let mut out = json!({"hardware": made, "accessory": summary(&s.garment, style)});
            if let Some(p) = a.get("partner").filter(|p| p.is_object()) {
                let mut p = p.clone();
                if let Some(space) = a.get("space") {
                    p["space"] = space.clone();
                }
                let other = if p.get("style").is_some() {
                    style_of(&s.garment, required_id(&p, "style")?, &[StyleKind::Buttonhole, StyleKind::Button, StyleKind::Trim])?.id
                } else if text(&p, "kind").unwrap_or("buttonhole") == "buttonhole" {
                    hole_for(&mut s.garment, style)
                } else {
                    for key in ["finish", "color", "width"] {
                        if let Some(v) = a.get(key) {
                            p[key] = v.clone();
                        }
                    }
                    style_or_new(s, &p)?
                };
                let met = line(s, &p, other, count)?;
                if flag(a, "fasten").unwrap_or(true) {
                    made.iter().zip(&met).for_each(|(x, y)| join(&mut s.garment, *x, *y));
                }
                out["partners"] = json!(met);
            }
            Ok(out)
        },
        "Add Row of Accessories",
    )
}

fn fasten_schema() -> Value {
    obj(
        json!({
            "a": ident("Hardware id of one half: a button, a snap half, a hook, a buckle half, a ring."),
            "b": ident("Hardware id of the other half. Leave out with unfasten."),
            "unfasten": {"type": "boolean", "default": false, "description": "Open the pair instead."}
        }),
        &["a"],
    )
}

fn fasten(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let one = required_id(a, "a")?;
    let at = |g: &Garment, id: u32| g.hardware.iter().find(|h| h.id == id).cloned().ok_or_else(|| missing(format!("no hardware with id {id}")));
    let first = at(&s.garment, one)?;
    if flag(a, "unfasten").unwrap_or(false) {
        let Some(other) = first.fastened_to else { return Ok(json!({"changed": false, "a": one})) };
        let before = s.garment.clone();
        s.garment.hardware.iter_mut().filter(|h| h.id == one || h.id == other).for_each(|h| h.fastened_to = None);
        record(s, "Unfasten", before);
        return Ok(json!({"changed": true, "a": one, "b": other, "fastened": false}));
    }
    let two = required_id(a, "b")?;
    at(&s.garment, two)?;
    if one == two {
        return Err(bad("a and b must be two different pieces of hardware"));
    }
    if first.fastened_to == Some(two) {
        return Ok(json!({"changed": false, "a": one, "b": two, "fastened": true}));
    }
    let before = s.garment.clone();
    join(&mut s.garment, one, two);
    record(s, "Fasten", before);
    Ok(json!({"changed": true, "a": one, "b": two, "fastened": true}))
}

fn mesh_schema() -> Value {
    obj(look_props(json!({"style": ident("Style id of a button, a trim or a zipper style. Leave it out to look at a kind or parts that are not in the garment."), "kind": kind_prop("A ready-made accessory to look at."), "parts": parts_prop()})), &[])
}

pub(super) fn mesh_value(s: &Solid) -> Value {
    let round = |x: &f32| (f64::from(*x) * 1000.0).round() / 1000.0;
    json!({
        "positions": s.positions.iter().flatten().map(round).collect::<Vec<_>>(),
        "normals": s.normals.iter().flatten().map(round).collect::<Vec<_>>(),
        "triangles": s.triangles.iter().flatten().collect::<Vec<_>>(),
        "groups": s.groups.iter().map(|g| json!({"first": g.first, "count": g.count, "finish": g.finish, "color": g.color, "metal": g.metal, "rough": g.rough})).collect::<Vec<_>>()
    })
}

fn mesh(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    if a.get("style").is_none_or(Value::is_null) {
        let made = make(a)?;
        return Ok(json!({"solid": mesh_value(&solid_of(&made.params)?), "width": made.params["width"], "thickness": made.params["thickness"], "weight": made.params["weight"]}));
    }
    let style = style_of(&s.garment, required_id(a, "style")?, &[StyleKind::Button, StyleKind::Trim, StyleKind::Zipper])?;
    if let Some(z) = zip_parts(style) {
        return Ok(json!({"style": style.id, "zip": {"tooth": z.tooth.as_ref().map(mesh_value), "stop": z.stop.as_ref().map(mesh_value), "slider": mesh_value(&z.slider), "pitch": z.pitch, "tape": z.tape, "tape_color": z.tape_color}}));
    }
    let solid = solid(style).ok_or_else(|| missing(format!("style {} has no solid", style.id)))?;
    Ok(json!({"style": style.id, "solid": mesh_value(&solid)}))
}

fn delete_schema() -> Value {
    obj(json!({"style": ident("Style id of the accessory.")}), &["style"])
}

fn delete(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let id = style_of(&s.garment, required_id(a, "style")?, &PLACED)?.id;
    let before = s.garment.clone();
    let gone: Vec<u32> = s.garment.hardware.iter().filter(|h| h.style == id).map(|h| h.id).collect();
    s.garment.hardware.retain(|h| h.style != id);
    s.garment.hardware.iter_mut().filter(|h| h.fastened_to.is_some_and(|x| gone.contains(&x))).for_each(|h| h.fastened_to = None);
    s.garment.styles.retain(|x| x.id != id);
    record(s, "Delete Accessory", before);
    Ok(json!({"changed": true, "removed": id, "hardware": gone}))
}

pub(super) fn commands() -> Vec<Command> {
    let command = |id, mcp, label, description, hints, schema, run| Command { id, mcp, group: Group::Sew, label, description, keys: &[], hints, schema, run };
    vec![
        command("accessory.kinds", "accessory_kinds", "List Accessories", "Lists the ready-made buttons, snaps, studs, rings, buckles, hooks, clasps, cord parts and ornaments with their usual size, their finish and what each fastens to, the finishes, and the teeth and pulls of a zip. With kind it also gives the parts that one is built from, to change into a custom accessory.", READ, kinds_schema, kinds),
        command("accessory.create", "accessory_create", "New Accessory", "Makes an accessory as a style of the garment: a ready-made kind in the size, finish and colour asked for, or a custom one built from parts. It is a real solid in the 3D View and in exports, and its size and weight go into the simulation. Place it with accessory.add, keep it for other garments with library.save.", WRITE, create_schema, create),
        command("accessory.edit", "accessory_edit", "Edit Accessory", "Changes the parts, size, finish, colour or name of an accessory. Every place it is used follows.", SET, edit_schema, edit),
        command("accessory.add", "accessory_add", "Add Accessory", "Puts an accessory on a panel: one that exists, or a new one made from kind or parts in the same step. It is a rigid piece held at that point of the cloth.", WRITE, add_schema, add),
        command("accessory.row", "accessory_row", "Add Row of Accessories", "Puts a row of accessories in even steps along a line on a panel, such as shirt buttons, and with partner the matching buttonholes or other halves on another panel, fastened in pairs. One undo step.", WRITE, row_schema, row),
        command("accessory.fasten", "accessory_fasten", "Fasten Accessories", "Fastens two pieces of hardware to each other, such as snap halves, a hook and its eye, or a buckle: the simulation then holds the two points together. unfasten opens the pair.", SET, fasten_schema, fasten),
        command("accessory.mesh", "accessory_mesh", "Accessory Mesh", "The solid of a button, trim or zipper style, or of a kind or parts before they are added, as flat lists of positions, normals and triangles in mm, with the colour and finish of each part.", READ, mesh_schema, mesh),
        command("accessory.delete", "accessory_delete", "Delete Accessory", "Removes an accessory and every place it is used.", DESTROY, delete_schema, delete),
    ]
}
