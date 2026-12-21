mod build;

use ffb_pattern::generate::{self, SkirtKind};
use ffb_pattern::GeneratorRecord;
use serde_json::{json, Map, Value};

use build::{bad, body_index, install, place, report, spec_for, OVERRIDES};
use crate::{Command, CommandError, Edit, Group, Session, READ, SET, WRITE};

const KIND: &str = "skirt";
const FOLLOWS: [&str; 7] = ["body.resize", "body.load_default", "body.import", "shape.set", "shape.reset", "shape.pin", "shape.unpin"];

fn fields(props: &mut Value) {
    let num = |d: &str, lo: f64, hi: f64, unit: Option<&str>| {
        let mut v = json!({"type": "number", "minimum": lo, "maximum": hi, "description": d});
        if let Some(u) = unit {
            v["unit"] = json!(u);
        }
        v
    };
    props["waist"] = num("Waist girth. Default the body's measured waist.", 300.0, 2500.0, Some("mm"));
    props["hip"] = num("Hip girth. Default the body's measured hip.", 300.0, 3000.0, Some("mm"));
    props["hip_depth"] = num("Waist to hip line. Default from the body.", 50.0, 600.0, Some("mm"));
    props["length"] = num("Waist to hem. Default waist to knee of the body.", 100.0, 1800.0, Some("mm"));
    props["ease"] = num("Ease added to the hip girth (at most 15 mm of it at the waist). Default 40.", 0.0, 400.0, Some("mm"));
    props["flare"] = num("A-line and gored: angle each side seam opens below the hip. Default 8 (A-line) or 10 (gored).", 0.0, 40.0, Some("deg"));
    props["gores"] = json!({"type": "integer", "minimum": 2, "maximum": 24, "description": "Gored: number of panels (default 6, at least 3). Circle family: number of sections (default 2)."});
    props["pleats"] = json!({"type": "integer", "minimum": 2, "maximum": 64, "description": "Knife and box: pleats around the skirt, half in front and half in back. Default 16 knife, 8 box."});
    props["depth"] = num("Knife and box: depth of one fold. Default 25.", 3.0, 45.0, Some("mm"));
    props["ratio"] = num("Dirndl: skirt width over waist. Default 2.", 1.1, 4.0, None);
    props["open"] = num("Knife, box and dirndl: how folded the skirt starts, 0 flat to 1 fully laid. Default 0.6.", 0.0, 1.0, None);
    props["band"] = num("Knife, box and dirndl: waistband height; 0 leaves it out. Default 35.", 0.0, 120.0, Some("mm"));
    props["particle_distance"] = num("Simulation spacing. Default 15, or two fifths of the pleat depth for pleats so each pleat has five lattice columns.", 4.0, 40.0, Some("mm"));
}

fn skirt_schema() -> Value {
    let mut props = json!({
        "kind": {"type": "string", "enum": SkirtKind::NAMES, "description": "straight, a_line, circle, half_circle, quarter_circle, gored, knife (pleated), box (pleated) or dirndl (gathered)."},
        "body": {"type": "integer", "minimum": 1, "description": "Body to measure and place on. Default the first body."},
        "place": {"type": "boolean", "default": true, "description": "Wrap the new panels around the body at the waist, ready to drape."}
    });
    fields(&mut props);
    json!({"type": "object", "properties": props, "required": ["kind"], "additionalProperties": false})
}

fn update_schema() -> Value {
    let mut props = json!({
        "id": {"type": "integer", "minimum": 1, "description": "Generator id as listed by generate.list."},
        "kind": {"type": "string", "enum": SkirtKind::NAMES, "description": "Change the kind."}
    });
    fields(&mut props);
    for key in OVERRIDES {
        if let Some(d) = props[key]["description"].as_str() {
            props[key]["description"] = json!(format!("{d} Give null to go back to the default."));
            props[key]["type"] = json!([props[key]["type"].clone(), "null"]);
        }
    }
    json!({"type": "object", "properties": props, "required": ["id"], "additionalProperties": false})
}

fn id_schema(description: &str) -> Value {
    json!({"type": "object", "properties": {"id": {"type": "integer", "minimum": 1, "description": description}}, "required": ["id"], "additionalProperties": false})
}

fn overrides_of(a: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    for key in std::iter::once("kind").chain(OVERRIDES) {
        if let Some(v) = a.get(key) {
            out.insert(key.into(), v.clone());
        }
    }
    out
}

fn regenerate(s: &mut Session, rec: &GeneratorRecord) -> Result<(GeneratorRecord, Value), CommandError> {
    let body = body_index(s, rec.body);
    let (spec, measured) = spec_for(s, &rec.params, body)?;
    let gen = generate::skirt(&spec).map_err(|e| CommandError::new("invalid_geometry", e))?;
    let done = install(s, &gen, Some(rec));
    let mut out = report(&gen, &measured);
    if let (true, Some(b)) = (rec.place, body) {
        out["placed_vertices"] = json!(place(s, &gen, &done.panels, b)?);
    }
    let next = GeneratorRecord { panels: done.panels, seams: done.seams, stitches: done.stitches, ..rec.clone() };
    if let Some(slot) = s.garment.generators.iter_mut().find(|g| g.id == rec.id) {
        *slot = next.clone();
    }
    Ok((next, out))
}

fn commit(s: &mut Session, label: &str, before: ffb_pattern::Garment) {
    let after = s.garment.clone();
    s.record(Edit::Garment { label: label.into(), before: Box::new(before), after: Box::new(after) });
}

fn skirt(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let body_id = a.get("body").and_then(Value::as_u64).map(|x| x as u32);
    let body = body_index(s, body_id);
    if body_id.is_some() && body.is_none() {
        return Err(CommandError::new("not_found", format!("no body with id {}", body_id.unwrap_or(0))));
    }
    let params = Value::Object(overrides_of(a));
    let place_it = a.get("place").and_then(Value::as_bool).unwrap_or(true) && body.is_some();
    let before = s.garment.clone();
    let id = s.garment.generators.iter().map(|g| g.id).max().unwrap_or(0) + 1;
    let rec = GeneratorRecord { id, kind: KIND.into(), params, body: body.map(|i| s.bodies[i].id), follow_body: body.is_some(), place: place_it, ..GeneratorRecord::default() };
    s.garment.generators.push(rec.clone());
    match regenerate(s, &rec) {
        Ok((rec, out)) => {
            commit(s, "Generate Skirt", before);
            Ok(json!({"id": rec.id, "panels": rec.panels, "seams": rec.seams, "pleat_stitches": rec.stitches, "follow_body": rec.follow_body, "report": out}))
        }
        Err(e) => {
            s.garment = before;
            Err(e)
        }
    }
}

fn record_of(s: &Session, a: &Value) -> Result<GeneratorRecord, CommandError> {
    let id = a.get("id").and_then(Value::as_u64).ok_or_else(|| bad("id is required"))? as u32;
    s.garment.generators.iter().find(|g| g.id == id).cloned().ok_or_else(|| CommandError::new("not_found", format!("no generator with id {id}")))
}

fn update(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let mut rec = record_of(s, a)?;
    let mut params = rec.params.as_object().cloned().unwrap_or_default();
    for (k, v) in overrides_of(a) {
        if v.is_null() {
            params.remove(&k);
        } else {
            params.insert(k, v);
        }
    }
    rec.params = Value::Object(params);
    let before = s.garment.clone();
    if let Some(slot) = s.garment.generators.iter_mut().find(|g| g.id == rec.id) {
        *slot = rec.clone();
    }
    match regenerate(s, &rec) {
        Ok((rec, out)) => {
            commit(s, "Update Generator", before);
            Ok(json!({"id": rec.id, "panels": rec.panels, "seams": rec.seams, "pleat_stitches": rec.stitches, "report": out}))
        }
        Err(e) => {
            s.garment = before;
            Err(e)
        }
    }
}

fn list(s: &mut Session, _a: &Value) -> Result<Value, CommandError> {
    let items: Vec<Value> = s
        .garment
        .generators
        .iter()
        .map(|g| {
            let resolved = spec_for(s, &g.params, body_index(s, g.body)).ok().map(|(spec, measured)| json!({"spec": spec.resolved(), "measured": measured}));
            json!({"id": g.id, "kind": g.kind, "params": g.params, "panels": g.panels, "seams": g.seams, "pleat_stitches": g.stitches, "body": g.body, "follow_body": g.follow_body, "place": g.place, "resolved": resolved})
        })
        .collect();
    Ok(json!({"count": items.len(), "generators": items}))
}

fn detach(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let rec = record_of(s, a)?;
    let before = s.garment.clone();
    s.garment.generators.retain(|g| g.id != rec.id);
    commit(s, "Detach Generator", before);
    Ok(json!({"id": rec.id, "panels": rec.panels, "detached": true}))
}

pub(crate) fn after_change(s: &mut Session, command: &str) {
    if s.garment.generators.is_empty() || command.starts_with("generate.") || command.starts_with("history.") || command.starts_with("file.") {
        return;
    }
    let live: Vec<u32> = s.garment.panels.iter().map(|p| p.id).collect();
    let before = s.garment.clone();
    for g in s.garment.generators.iter_mut() {
        g.panels.retain(|p| live.contains(p));
    }
    s.garment.generators.retain(|g| !g.panels.is_empty());
    if FOLLOWS.contains(&command) {
        let records: Vec<GeneratorRecord> = s.garment.generators.iter().filter(|g| g.follow_body).cloned().collect();
        for rec in records {
            if body_index(s, rec.body).is_some() && regenerate(s, &rec).is_err() {
                s.garment = before.clone();
                return;
            }
        }
    }
    if s.garment != before {
        let after = s.garment.clone();
        s.history.amend_last(Edit::Garment { label: "Generator Update".into(), before: Box::new(before), after: Box::new(after) });
    }
}

pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "generate.skirt",
            mcp: "generate_skirt",
            group: Group::Pattern,
            label: "New Skirt from Generator",
            description: "Draft a skirt from numbers as real panels and seams: straight, a_line, circle, half_circle, quarter_circle, gored, knife or box pleated, or dirndl. Waist, hip, hip depth and length come from the body unless given. Pleated skirts get crease lines with torsion, pleat stitches at the waist and hip, a lattice mesh with five columns per pleat and a waistband sewn with a pleat gather; the dirndl a gathered waistband seam. With place the panels are wrapped around the body at the waist, length kept, pleats laid by open. The generator is stored, so generate.update changes it and a body resize redrafts it while follow_body holds. One undo step.",
            keys: &[],
            hints: WRITE,
            schema: skirt_schema,
            run: skirt,
        },
        Command {
            id: "generate.list",
            mcp: "generate_list",
            group: Group::Pattern,
            label: "Generators",
            description: "List the stored generators: kind, the values given, the values in use after the body's measurements and defaults, and the panels, seams and pleat stitches each one owns. Read only.",
            keys: &[],
            hints: READ,
            schema: crate::no_args,
            run: list,
        },
        Command {
            id: "generate.update",
            mcp: "generate_update",
            group: Group::Pattern,
            label: "Update Generator",
            description: "Change values of a stored generator and redraft its panels in place: panel ids and paper positions are kept where the panel count allows, its own seams and pleat stitches are rebuilt, other seams on its panels are kept while their segments exist. null puts a value back to its default or the body's measurement. One undo step.",
            keys: &[],
            hints: WRITE,
            schema: update_schema,
            run: update,
        },
        Command {
            id: "generate.detach",
            mcp: "generate_detach",
            group: Group::Pattern,
            label: "Detach Generator",
            description: "Forget a generator; its panels, seams and pleat stitches stay as ordinary pattern pieces and no longer redraft.",
            keys: &[],
            hints: SET,
            schema: || id_schema("Generator id as listed by generate.list."),
            run: detach,
        },
    ]
}
