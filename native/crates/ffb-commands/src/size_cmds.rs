mod regrade;

use ffb_pattern::{Garment, Place3D};
use serde_json::{json, Value};

use crate::sample_cmds::size::{girths, LETTERS};
use crate::sample_cmds::Info;
use crate::{dispatch, file_cmds, args, Command, CommandError, Edit, Group, Session, FILE_OUT, READ, WRITE};
use regrade::{regrade, Change, Worn};

const GIRTHS: [&str; 3] = ["bust", "waist", "hip"];

fn bad(message: impl Into<String>) -> CommandError {
    CommandError::new("bad_args", message)
}

fn body_index(s: &Session, a: &Value) -> Result<usize, CommandError> {
    match a.get("body").and_then(Value::as_u64).or(s.garment.grade.body.map(u64::from)) {
        Some(id) => s.bodies.iter().position(|b| u64::from(b.id) == id).ok_or_else(|| CommandError::new("not_found", format!("no body with id {id}"))),
        None => s.bodies.iter().position(|b| b.visible).or((!s.bodies.is_empty()).then_some(0)).ok_or_else(|| CommandError::new("not_found", "a garment is sized on a body, and the project has none; load one with body.load_default and put the pieces round it")),
    }
}

fn men(s: &Session, a: &Value, body: usize) -> bool {
    match a.get("size_chart").and_then(Value::as_str).or(s.garment.grade.chart.as_deref()) {
        Some(chart) => chart == "men",
        None => s.bodies[body].name.to_lowercase().split(|c: char| !c.is_alphabetic()).any(|w| w == "male"),
    }
}

fn letter(a: &Value, key: &str) -> Result<Option<&'static str>, CommandError> {
    a.get(key).filter(|v| !v.is_null()).map(|v| v.as_str().and_then(|v| LETTERS.iter().find(|l| **l == v)).copied().ok_or_else(|| bad(format!("{key} must be one of {}", LETTERS.join(", "))))).transpose()
}

struct Plan {
    change: Change,
    from: Option<&'static str>,
    to: Option<&'static str>,
    men: bool,
}

/// What to change: from the size the garment has, or else the body it is on, to a letter size or to a person's girths.
fn plan(s: &Session, a: &Value, info: &Info, body: usize, to: Option<&'static str>) -> Result<Plan, CommandError> {
    let men = men(s, a, body);
    let stored = s.garment.grade.size.as_deref().and_then(|x| LETTERS.iter().find(|l| **l == x)).copied();
    let from = letter(a, "from")?.or(stored);
    let own = [info.measure("bust").max(600.0), info.measure("waist").max(450.0), info.measure("hip").max(700.0)];
    let of = |size: &str| girths(size, men).map(|[b, h]| [b, own[1] + b - own[0], h]);
    let base = from.and_then(of).unwrap_or(own);
    let mut goal = match to {
        Some(size) => of(size).unwrap_or(base),
        None => base,
    };
    if let Some(m) = a.get("measures").and_then(Value::as_object) {
        for (key, v) in m {
            let k = GIRTHS.iter().position(|g| g == key).ok_or_else(|| bad(format!("measures takes {}, not {key}", GIRTHS.join(", "))))?;
            goal[k] = v.as_f64().filter(|x| (300.0..=2500.0).contains(x)).ok_or_else(|| bad(format!("measures.{key} must be a girth from 300 to 2500 mm")))?;
        }
        if !m.contains_key("bust") {
            if let (None, Some(k)) = (to, ["hip", "waist"].iter().find_map(|g| m.contains_key(*g).then(|| GIRTHS.iter().position(|x| x == g)).flatten())) {
                goal[0] = base[0] + goal[k] - base[k];
            }
        }
        if !m.contains_key("waist") {
            goal[1] = base[1] + goal[0] - base[0];
        }
        if !m.contains_key("hip") && to.is_none() {
            goal[2] = base[2] + goal[0] - base[0];
        }
    } else if to.is_none() {
        return Err(bad("give size, a letter from the size chart, or measures, the girths of the person in mm"));
    }
    let length = if a.get("length").and_then(Value::as_bool).unwrap_or(true) { 1.0 } else { 0.0 };
    Ok(Plan { change: Change { bust: goal[0] - base[0], waist: goal[1] - base[1], hip: goal[2] - base[2], length }, from, to, men })
}

fn sized(s: &mut Session, a: &Value, to: Option<&'static str>) -> Result<(Garment, Value), CommandError> {
    if s.garment.panels.is_empty() {
        return Err(CommandError::new("not_found", "there is no garment to make in another size"));
    }
    let body = body_index(s, a)?;
    let info = Info::new(&s.bodies[body]).ok_or_else(|| CommandError::new("invalid_geometry", "this body has no skeleton with arms and a neck, so a garment cannot be sized on it"))?;
    let plan = plan(s, a, &info, body, to)?;
    let ids: Vec<u32> = s.garment.panels.iter().filter(|p| !p.state.disabled).map(|p| p.id).collect();
    let mut worn = Vec::new();
    for id in ids {
        let Some(index) = s.garment.index_of(id) else { continue };
        let built = s.mesh.ensure(&s.garment.panels[index], false).built.map_err(|e| CommandError::new("invalid_geometry", format!("panel {id} cannot be meshed: {e}")))?;
        worn.push(Worn { id, flat: built.mesh.positions.clone(), at: crate::sim_cmds::current_positions(s, id)? });
    }
    let (mut garment, mut report) = regrade(&info, &s.garment, &worn, &plan.change).map_err(|e| CommandError::new("invalid_geometry", e))?;
    garment.grade.size = plan.to.map(str::to_string);
    garment.grade.chart = plan.to.map(|_| if plan.men { "men" } else { "women" }.to_string());
    report["from"] = json!(plan.from.unwrap_or("the body's own girths"));
    report["size"] = json!(plan.to);
    report["size_chart"] = json!(if plan.men { "men" } else { "women" });
    report["girth_change_mm"] = json!({"bust": plan.change.bust, "waist": plan.change.waist, "hip": plan.change.hip});
    Ok((garment, report))
}

fn common_props() -> Value {
    json!({
        "from": {"type": "string", "enum": LETTERS, "description": "The size the garment is now. Defaults to the size it was made in, else the body it is on is taken as its size."},
        "size_chart": {"type": "string", "enum": ["women", "men"], "description": "Which chart the letters are read from. Defaults to the garment's own chart, else men for a body with Male in its name, else women."},
        "length": {"type": "boolean", "default": true, "description": "Grade the lengths too. Off changes only the girths and the widths."},
        "body": {"type": "integer", "minimum": 1, "description": "Body the garment is on. Defaults to the grading body, else the first visible one."}
    })
}

fn size_schema() -> Value {
    let mut props = common_props();
    props["size"] = json!({"type": "string", "enum": LETTERS, "description": "The size to make."});
    props["measures"] = json!({"type": "object", "properties": {"bust": {"type": "number", "unit": "mm"}, "waist": {"type": "number", "unit": "mm"}, "hip": {"type": "number", "unit": "mm"}}, "additionalProperties": false, "description": "Made to measure: the girths of the person in mm, in place of size or on top of it. A girth left out changes as much as the bust does."});
    json!({"type": "object", "properties": props, "required": [], "additionalProperties": false})
}

fn size(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let to = letter(a, "size")?;
    let (after, mut report) = sized(s, a, to)?;
    if after == s.garment {
        report["changed"] = json!(false);
        return Ok(report);
    }
    let before = std::mem::replace(&mut s.garment, after.clone());
    s.record(Edit::Garment { label: to.map_or("Make to Measure".to_string(), |l| format!("Make Size {l}")), before: Box::new(before), after: Box::new(after) });
    report["changed"] = json!(true);
    Ok(report)
}

fn run_schema() -> Value {
    let mut props = common_props();
    props["sizes"] = json!({"type": "array", "minItems": 1, "maxItems": LETTERS.len(), "items": {"type": "string", "enum": LETTERS}, "description": "The sizes to make."});
    props["path"] = json!({"type": "string", "x-ffb-path": "file", "description": "Absolute path of a .ffbrc project file to name the run after. Each size is written beside it with its letter added: jacket.ffbrc becomes jacket S.ffbrc, jacket M.ffbrc and so on. Nothing that is there already is replaced."});
    props["drape_frames"] = json!({"type": "integer", "minimum": 0, "maximum": 240, "default": 0, "description": "Drape each size for this many frames before it is saved, so it opens draped. 60 settles most garments and takes about a minute a size."});
    json!({"type": "object", "properties": props, "required": ["sizes", "path"], "additionalProperties": false})
}

fn run(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let mut sizes: Vec<&'static str> = Vec::new();
    for v in a.get("sizes").and_then(Value::as_array).ok_or_else(|| bad("sizes must be a list of letter sizes"))? {
        let l = letter(&json!({"sizes": v}), "sizes")?.ok_or_else(|| bad("sizes must be a list of letter sizes"))?;
        if !sizes.contains(&l) {
            sizes.push(l);
        }
    }
    let path = std::path::PathBuf::from(args::file_path(a, "path", Some(ffb_io::EXTENSION))?);
    let stem = path.file_stem().and_then(|n| n.to_str()).ok_or_else(|| bad("path needs a file name"))?.to_string();
    let file = |size: &str| path.with_file_name(format!("{stem} {size}.{}", ffb_io::EXTENSION));
    if let Some(there) = sizes.iter().map(|l| file(l)).find(|f| std::fs::symlink_metadata(f).is_ok()) {
        return Err(CommandError::new("exists", format!("{} is there already, and a size run replaces nothing; give another name", there.display())));
    }
    let frames = a.get("drape_frames").and_then(Value::as_u64).unwrap_or(0);
    let mut garment = s.garment.clone();
    for p in garment.panels.iter_mut().filter(|p| !p.state.disabled) {
        let pose = crate::sim_cmds::current_positions(s, p.id)?;
        p.place3d = Some(Place3D { origin: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], bend: 0.0, pose: Some(pose) });
    }
    let mut made = Vec::new();
    let mut failed = None;
    for size in sizes {
        let mut ask = a.clone();
        if let Some(m) = ask.as_object_mut() {
            m.retain(|k, _| ["from", "size_chart", "length", "body"].contains(&k.as_str()));
        }
        ask["size"] = json!(size);
        let one = (|| -> Result<Value, CommandError> {
            let s = &mut Session { garment: garment.clone(), bodies: s.bodies.clone(), unknown: s.unknown.clone(), ..Session::default() };
            let report = dispatch(s, "garment.size", &ask)?;
            let mut done = 0;
            while done < frames {
                done += dispatch(s, "sim.step", &json!({"frames": (frames - done).min(60)}))?["frames_done"].as_u64().unwrap_or(1).max(1);
            }
            if frames > 0 {
                dispatch(s, "sim.apply", &json!({}))?;
            }
            let text = file(size).to_str().ok_or_else(|| bad("the folder name is not valid text"))?.to_string();
            let bytes = file_cmds::save_data(s)?;
            args::write_atomic(&text, &bytes)?;
            Ok(json!({"size": size, "path": text, "bytes": bytes.len(), "girth_change_mm": report["girth_change_mm"], "largest_seam_drift": report["largest_seam_drift"]}))
        })();
        match one {
            Ok(v) => made.push(v),
            Err(e) => {
                failed = Some((size, e));
                break;
            }
        }
    }
    match failed {
        Some((size, e)) if made.is_empty() => Err(CommandError::new(e.code, format!("size {size}: {}", e.message))),
        Some((size, e)) => Ok(json!({"made": made, "stopped_at": size, "why": e.message})),
        None => Ok(json!({"made": made})),
    }
}

fn chart_schema() -> Value {
    json!({"type": "object", "properties": {}, "additionalProperties": false})
}

fn chart(s: &mut Session, _: &Value) -> Result<Value, CommandError> {
    let table = |men: bool| LETTERS.iter().filter_map(|l| girths(l, men).map(|[b, h]| json!({"size": l, "bust_mm": b, "hip_mm": h}))).collect::<Vec<_>>();
    Ok(json!({"garment_size": s.garment.grade.size, "garment_chart": s.garment.grade.chart, "women": table(false), "men": table(true)}))
}

pub(crate) fn commands() -> Vec<Command> {
    let command = |id, mcp, label, description, hints, schema, run| Command { id, mcp, group: Group::Pattern, label, description, keys: &[], hints, schema, run };
    vec![
        command("garment.size", "garment_size", "Make Another Size", "Makes the open garment in another size, whoever drafted it: give a letter size or a person's girths. Where each piece sits on the body says how it is graded: body pieces at the neck, shoulder, side and length, sleeves and legs round and along, and collars, cuffs, bands and zips follow the seams they are sewn to, so seams keep matching. Pockets keep their size, and pockets, buttons and prints keep their place on the piece. The body stays as it is. Drape again afterwards. One undo step.", WRITE, size_schema, size),
        command("garment.size_run", "garment_size_run", "Make a Size Run", "Makes the open garment in several sizes and writes one project file for each, draped if asked. Files that are there already are never replaced, and the open garment stays as it is.", FILE_OUT, run_schema, run),
        command("garment.sizes", "garment_sizes", "Size Chart", "The letter sizes with their bust and hip girths for women and men, and the size the open garment is made in, if it is known.", READ, chart_schema, chart),
    ]
}
