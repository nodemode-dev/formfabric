mod draft;
mod fit;
mod hang;
mod info;
mod jacket;
mod legs;
mod shoulder;
pub(crate) mod size;

use ffb_pattern::Place3D;
use serde_json::{json, Value};

use crate::{dispatch, Command, CommandError, Edit, Group, Session, DESTROY, READ};

use draft::{Draft, SpanRef};
pub(crate) use info::Info;

/// The samples cut to a letter size, and the fabric each is cut from.
const SIZED: [(&str, &str); 2] = [("tshirt", "cotton_jersey_knit"), ("jacket", "cotton_twill")];

/// How far off the cloth under it a piece that is sewn on top starts, in millimetres.
const LAID: f32 = 2.5;

const NAMES: [(&str, &str, &str); 6] = [
    ("jacket", "Zip Jacket", "Two fronts with slanted hand pockets and a zip from the hem through the standing collar, a back and two sleeves in cotton twill, with knitted cuffs and hem band, drafted from the body bust, hip, shoulder line, arm length and neck, or cut to a letter size."),
    ("trousers", "Straight Trousers", "A front and a back per leg to the ankle, drafted from the body waist, hip and leg girths."),
    ("shorts", "Shorts", "A front and a back per leg to mid thigh, drafted from the body waist, hip and thigh."),
    ("tshirt", "Basic T-Shirt", "Front, back and two set-in sleeves in cotton jersey, drafted from the body bust, hip, shoulder line, arm length and neck, or cut to a letter size."),
    ("skirt", "A-Line Skirt", "Front and back panels with a waistband, drafted from the body waist and hip."),
    ("dress", "Sleeveless Dress", "Front and back dress panels with scooped armholes and neckline, fitted at the bust and flaring from the hip."),
];

fn list_schema() -> Value {
    crate::no_args()
}

fn list(_: &mut Session, _: &Value) -> Result<Value, CommandError> {
    let items: Vec<Value> = NAMES.iter().map(|(n, l, d)| json!({"name": n, "label": l, "description": d})).collect();
    Ok(json!({"samples": items}))
}

fn load_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "name": {"type": "string", "enum": ["tshirt", "jacket", "skirt", "dress", "trousers", "shorts"], "description": "Sample garment, as listed by sample.list."},
            "body": {"type": ["integer", "string"], "description": "Body id in the project, or the name of a library body to load (body.list shows them). Defaults to the first body, or when the project has none to the first library body: Blender Female with the base mesh pack installed, else MPFB2 Female."},
            "size": {"type": "string", "enum": size::LETTERS, "description": "Letter size to cut the T-shirt or the jacket to, worn by the body as it is: a size larger than the body hangs loose, a smaller one is tight. Leave out to cut it to the body's own measurements. T-shirt and jacket only."},
            "size_chart": {"type": "string", "enum": ["women", "men"], "description": "Which size chart the letter is read from. Defaults to men for a body with Male in its name, else women."},
            "force": {"type": "boolean", "default": false, "description": "Replace a project that has unsaved edits. Without it the call fails with the code unsaved_changes so the caller can ask the user to confirm."},
            "particle_distance": {"type": "number", "minimum": 4, "maximum": 40, "description": "Simulation particle spacing of every panel in millimetres; default 22. Smaller gives finer folds and costs time (about four times the points at half the spacing)."}
        },
        "required": ["name"],
        "additionalProperties": false
    })
}

fn bad(message: impl Into<String>) -> CommandError {
    CommandError::new("bad_args", message)
}

fn no_skeleton() -> CommandError {
    CommandError::new("invalid_geometry", "this body has no skeleton with arms and a neck, so a sample cannot be drafted on it")
}

fn pick_body(s: &mut Session, a: &Value) -> Result<usize, CommandError> {
    let kept = |s: &mut Session, i: usize| -> Result<usize, CommandError> {
        if info::Info::new(&s.bodies[i]).is_none() {
            return Err(no_skeleton());
        }
        let bodies = std::mem::take(&mut s.bodies);
        s.reset(crate::fabric_cmds::new_garment());
        s.bodies = bodies;
        Ok(i)
    };
    let fresh = |s: &mut Session, name: &str| -> Result<usize, CommandError> {
        let had = s.bodies.len();
        dispatch(s, "body.load_default", &json!({"name": name}))?;
        if s.bodies.get(had).is_none_or(|b| info::Info::new(b).is_none()) {
            return Err(no_skeleton());
        }
        let mut body = s.bodies.split_off(had);
        dispatch(s, "file.new", &json!({}))?;
        body.iter_mut().for_each(|b| b.id = 1);
        s.bodies = body;
        Ok(0)
    };
    match a.get("body").filter(|v| !v.is_null()) {
        Some(Value::Number(n)) => {
            let id = n.as_u64().ok_or_else(|| bad("body must be a whole body id"))?;
            let i = s.bodies.iter().position(|b| u64::from(b.id) == id).ok_or_else(|| CommandError::new("not_found", format!("no body with id {id}")))?;
            kept(s, i)
        }
        Some(Value::String(name)) => match s.bodies.iter().position(|b| &b.name == name) {
            Some(i) => kept(s, i),
            None => fresh(s, name),
        },
        _ => {
            if s.bodies.is_empty() {
                fresh(s, crate::body_cmds::default_name())
            } else {
                kept(s, 0)
            }
        }
    }
}

fn span_values(ids: &[u32], d: &Draft, refs: &[SpanRef]) -> Vec<Value> {
    let mut out = Vec::new();
    for r in refs {
        let Some((first, count)) = d.panels[r.panel].run(&r.run) else { continue };
        match r.t {
            Some((t0, t1)) => out.push(json!({"panel": ids[r.panel], "segment": first, "t0": t0, "t1": t1})),
            None => {
                for i in first..first + count {
                    out.push(json!({"panel": ids[r.panel], "segment": i, "t0": 0.0, "t1": 1.0}));
                }
            }
        }
    }
    out
}

/// Adds what a draft has besides its panels and seams: its own fabrics, pieces sewn on top of others, the zip and the
/// topstitching. Returns the seams of the pieces and the zip's id.
fn finish(s: &mut Session, draft: &Draft, ids: &[u32]) -> Result<(Vec<Value>, Value), CommandError> {
    let x = &draft.extra;
    let first = s.garment.default_fabric.unwrap_or(1);
    for (k, c) in x.cloths.iter().enumerate() {
        let Some(preset) = ffb_fabric::presets::find(c.preset) else { continue };
        let mut cloth = ffb_fabric::presets::instantiate(&preset, first + k as u32, Some(c.name));
        cloth.look.front.color = c.color;
        let p = &mut cloth.physical;
        for (value, by) in [(&mut p.density, c.plies), (&mut p.thickness, c.plies), (&mut p.bending_weft, c.plies.powi(3)), (&mut p.bending_warp, c.plies.powi(3)), (&mut p.bending_bias, c.plies.powi(3))] {
            *value *= by;
        }
        match s.garment.fabrics.iter_mut().find(|f| f.id == cloth.id) {
            Some(f) => *f = cloth,
            None => s.garment.fabrics.push(cloth),
        }
    }
    for (p, id) in draft.panels.iter().zip(ids) {
        let Some(index) = s.garment.index_of(*id) else { continue };
        if p.cloth > 0 {
            s.garment.panels[index].fabric = Some(first + p.cloth as u32);
        }
        if matches!(p.kind, draft::Kind::Patch(_)) {
            s.garment.panels[index].layer = 1;
        }
    }
    let mut seams = Vec::new();
    for p in &x.patches {
        let line = dispatch(s, "pattern.inner_line", &json!({"panel": ids[p.on], "points": p.line}))?;
        let inner = line["inner"].as_u64().or_else(|| line["id"].as_u64()).unwrap_or(1);
        let on: Vec<Value> = (0..p.line.len() - 1).map(|k| json!({"panel": ids[p.on], "inner": inner, "segment": k, "t0": 0.0, "t1": 1.0})).collect();
        let runs: Vec<SpanRef> = p.runs.iter().map(|r| draft::span(p.piece, r)).collect();
        let r = dispatch(s, "sew.multi", &json!({"a": span_values(ids, draft, &runs), "b": on, "reversed": false}))?;
        seams.push(json!({"name": draft.panels[p.piece].name, "id": r["id"], "mismatch": r["mismatch"]}));
    }
    if !x.stitches.is_empty() {
        let style = dispatch(s, "style.create", &json!({"kind": "topstitch", "name": "Topstitch"}))?["id"].clone();
        for (spans, inside) in &x.stitches {
            dispatch(s, "stitch.add", &json!({"style": style, "spans": span_values(ids, draft, spans), "offset": inside}))?;
        }
    }
    let Some((a, b, closed)) = &x.zip else { return Ok((seams, Value::Null)) };
    let style = dispatch(s, "style.create", &json!({"kind": "zipper", "name": "Front zip", "params": {"preset": "metal"}}))?["id"].clone();
    let z = dispatch(s, "zipper.add", &json!({"style": style, "a": span_values(ids, draft, a), "b": span_values(ids, draft, b), "closed": closed}))?;
    Ok((seams, z))
}

/// Lays a piece on the outside of the panel it is sewn to, point for point as both are drawn, where that panel is now.
fn lay(s: &mut Session, piece: u32, piece_at: [f64; 2], on: u32, on_at: [f64; 2]) -> Option<()> {
    let (pi, oi) = (s.garment.index_of(piece)?, s.garment.index_of(on)?);
    let (small, large) = (s.garment.panels[pi].clone(), s.garment.panels[oi].clone());
    let points = s.mesh.ensure(&small, false).built.ok()?.mesh.positions.clone();
    let under = s.mesh.ensure(&large, false).built.ok()?;
    let pose = large.place3d.as_ref()?.pose.as_ref()?;
    let (flat, triangles) = (&under.mesh.positions, &under.mesh.triangles);
    let v = |i: u32| glam::Vec3::from(pose[i as usize]);
    let mut normals = vec![glam::Vec3::ZERO; pose.len()];
    for t in triangles {
        let n = (v(t[1]) - v(t[0])).cross(v(t[2]) - v(t[0]));
        t.iter().for_each(|i| normals[*i as usize] += n);
    }
    let laid = points
        .iter()
        .map(|p| {
            let q = [p[0] + piece_at[0] - on_at[0], p[1] + piece_at[1] - on_at[1]];
            let share = |t: &[u32; 3]| {
                let [a, b, c] = t.map(|i| flat[i as usize]);
                let cross = |o: [f64; 2], u: [f64; 2], w: [f64; 2]| (u[0] - o[0]) * (w[1] - o[1]) - (u[1] - o[1]) * (w[0] - o[0]);
                let whole = cross(a, b, c);
                [cross(q, b, c) / whole, cross(a, q, c) / whole, cross(a, b, q) / whole]
            };
            let inside = |w: &[f64; 3]| w.iter().copied().fold(f64::MAX, f64::min);
            let (t, w) = triangles.iter().map(|t| (t, share(t))).max_by(|a, b| inside(&a.1).total_cmp(&inside(&b.1)))?;
            let sum = |of: &dyn Fn(u32) -> glam::Vec3| (0..3).map(|k| of(t[k]) * w[k] as f32).sum::<glam::Vec3>();
            Some((sum(&v) + sum(&|i| normals[i as usize].normalize_or_zero()).normalize_or_zero() * LAID).to_array())
        })
        .collect::<Option<Vec<_>>>()?;
    s.garment.panels[pi].place3d.as_mut()?.pose = Some(laid);
    Some(())
}

fn load(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let name = a.get("name").and_then(Value::as_str).ok_or_else(|| bad("name is required"))?;
    if !NAMES.iter().any(|n| n.0 == name) {
        return Err(bad(format!("no sample named {name}; sample.list shows them")));
    }
    let force = a.get("force").and_then(Value::as_bool).unwrap_or(false);
    if !force && !s.garment.panels.is_empty() && s.history.can_undo() {
        return Err(CommandError::new("unsaved_changes", "the open project has edits that a sample would replace together with its undo history; save it first, or call again with force true to replace it"));
    }
    let letter = a.get("size").filter(|v| !v.is_null()).map(|v| v.as_str().filter(|l| size::LETTERS.contains(l)).ok_or_else(|| bad(format!("size must be one of {}", size::LETTERS.join(", "))))).transpose()?;
    let fabric = SIZED.iter().find(|s| s.0 == name).map(|s| s.1);
    if letter.is_some() && fabric.is_none() {
        return Err(bad("size works on the tshirt and jacket samples; the others are cut to the body"));
    }
    let bi = pick_body(s, a)?;
    let info = info::Info::new(&s.bodies[bi]).ok_or_else(|| CommandError::new("invalid_geometry", "this body has no skeleton with arms and a neck, so a sample cannot be drafted on it"))?;
    let men = match a.get("size_chart").and_then(Value::as_str) {
        Some(chart) => chart == "men",
        None => s.bodies[bi].name.to_lowercase().split(|c: char| !c.is_alphabetic()).any(|w| w == "male"),
    };
    let cut = letter.and_then(|l| size::Cut::letter(&info, l, men)).unwrap_or_else(|| size::Cut::body(&info));
    let draft = match name {
        "tshirt" => draft::tshirt(&info, &cut),
        "jacket" => jacket::jacket(&info, &cut),
        "skirt" => draft::skirt(&info),
        "trousers" => legs::draft(&info, true),
        "shorts" => legs::draft(&info, false),
        _ => draft::dress(&info),
    };
    let spacing = match a.get("particle_distance") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_f64().filter(|x| (4.0..=40.0).contains(x)).ok_or_else(|| bad("particle_distance must be a number from 4 to 40"))?),
    };
    if let Some(cloth) = fabric.and_then(ffb_fabric::presets::find) {
        let id = s.garment.fabrics.first().map_or(1, |f| f.id);
        s.garment.fabrics = vec![ffb_fabric::presets::instantiate(&cloth, id, None)];
        s.garment.default_fabric = Some(id);
    }
    let mut ids: Vec<u32> = Vec::new();
    let mut origins: Vec<[f64; 2]> = Vec::new();
    for p in &draft.panels {
        let r = dispatch(s, "pattern.draw_panel", &json!({"points": p.json_points(), "name": p.name, "particle_distance": spacing.unwrap_or(p.pd)}))?;
        ids.push(r["id"].as_u64().unwrap_or(0) as u32);
        let pos = r["position"].as_array().map(|v| [v[0].as_f64().unwrap_or(0.0), v[1].as_f64().unwrap_or(0.0)]).unwrap_or([0.0; 2]);
        origins.push(pos);
    }
    for (pi, p) in draft.panels.iter().enumerate() {
        for (run, t) in &p.notches {
            if let Some((first, count)) = p.run(run) {
                let seg = if *t >= 1.0 { first + count - 1 } else { first };
                let tt = if *t >= 1.0 { 1.0 } else { *t };
                dispatch(s, "pattern.notch_add", &json!({"panel": ids[pi], "segment": seg, "t": tt}))?;
            }
        }
    }
    let mut seams = Vec::new();
    for sd in &draft.seams {
        let (sa, sb) = (span_values(&ids, &draft, &sd.a), span_values(&ids, &draft, &sd.b));
        let r = dispatch(s, "sew.multi", &json!({"a": sa, "b": sb, "reversed": true}))?;
        seams.push(json!({"name": sd.name, "id": r["id"], "mismatch": r["mismatch"]}));
    }
    let (patched, zipper) = finish(s, &draft, &ids)?;
    seams.extend(patched);
    let fitter = fit::Fitter::new(&info, &draft);
    let before = s.garment.clone();
    let mut counts = Vec::new();
    for (pi, id) in ids.iter().enumerate() {
        let index = s.garment.index_of(*id).ok_or_else(|| CommandError::new("not_found", format!("panel {id} vanished")))?;
        let panel = s.garment.panels[index].clone();
        let built = s.mesh.ensure(&panel, false).built.map_err(|e| CommandError::new("invalid_geometry", format!("panel {id} cannot be meshed: {e}")))?;
        let o = origins[pi];
        let pose: Vec<[f32; 3]> = built
            .mesh
            .positions
            .iter()
            .map(|p| {
                let v = fitter.point(pi, [p[0] + o[0], p[1] + o[1]]);
                [v[0] as f32, v[1] as f32, v[2] as f32]
            })
            .collect();
        counts.push(json!({"id": id, "name": panel.name, "vertices": pose.len()}));
        s.garment.panels[index].place3d = Some(Place3D { origin: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], bend: 0.0, pose: Some(pose) });
    }
    for (id, flat) in crate::sim_cmds::ease(s).unwrap_or_default() {
        let Some(index) = s.garment.index_of(id) else { continue };
        if let Some(pose) = s.garment.panels[index].place3d.as_mut().and_then(|p| p.pose.as_mut()).filter(|p| p.len() * 3 == flat.len()) {
            pose.copy_from_slice(flat.as_chunks::<3>().0);
        }
    }
    for p in &draft.extra.patches {
        lay(s, ids[p.piece], origins[p.piece], ids[p.on], origins[p.on]);
    }
    for (id, at) in ids.iter().zip(&draft.extra.table) {
        if let Some(index) = s.garment.index_of(*id) {
            s.garment.panels[index].position = *at;
        }
    }
    s.garment.grade.size = cut.size.map(str::to_string);
    s.garment.grade.chart = cut.chart.map(str::to_string);
    let after = s.garment.clone();
    s.record(Edit::Garment { label: "Place Sample".into(), before: Box::new(before), after: Box::new(after) });
    s.history = Default::default();
    let cuffs: Vec<Value> = (0..draft.panels.len()).filter_map(|pi| fitter.cuff_axial(pi)).map(|c| json!(c)).collect();
    let marks = json!({"body": info.name, "floor": info.y_floor, "crotch": info.y_crotch, "chest": info.y_chest, "waist": info.y_waist, "hip": info.y_hip, "armpit": info.y_armpit, "neck": info.y_neck, "knee": info.y_knee, "shoulder_top": info.y_sp});
    Ok(json!({"history_cleared": true, "sample": name, "title": draft.title, "body": s.bodies[bi].id, "body_name": s.bodies[bi].name, "panels": counts, "seams": seams, "draft": draft.report, "landmarks": marks, "cuff_axial": cuffs, "zipper": zipper}))
}

pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "sample.list",
            mcp: "sample_list",
            group: Group::File,
            label: "Samples",
            description: "List the sample garments: a basic T-shirt, a zip jacket, straight trousers, shorts, an A-line skirt with waistband and a sleeveless dress. Each is drafted from the body measurements.",
            keys: &[],
            hints: READ,
            schema: list_schema,
            run: list,
        },
        Command {
            id: "sample.load",
            mcp: "sample_load",
            group: Group::File,
            label: "Open Sample",
            description: "Replace the garment with a sample drafted on the given or current body: the pattern panels are drawn from the body measurements, sewn, and placed around the body, ready for sim.reset and sim.run. Keeps the body and discards the previous garment and the whole undo history (the result says history_cleared). Fails with the code unsaved_changes when the open project has edits, unless force is true.",
            keys: &[],
            hints: DESTROY,
            schema: load_schema,
            run: load,
        },
    ]
}
