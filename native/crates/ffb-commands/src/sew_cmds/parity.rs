use ffb_pattern::sew::next_pleat_stitch_id;
use ffb_pattern::{PleatStitch, StitchRule};
use serde_json::{json, Value};

use super::common::*;
use super::sync::stitch_count;
use crate::{Command, CommandError, Group, Session, DESTROY, SET, WRITE};

pub const MAX_PLEAT_STITCH: f64 = 1.0;

fn pick(props: &mut Value) {
    props["seam"] = panel_id("Seam id as listed by sew.list.");
    props["seams"] = json!({"type": "array", "minItems": 1, "items": {"type": "integer", "minimum": 1}, "description": "Several seam ids."});
}

fn targets(s: &Session, a: &Value) -> Result<Vec<u32>, CommandError> {
    let mut ids = if a.get("seams").is_some() { id_list(a, "seams")? } else { Vec::new() };
    if let Some(one) = id(a, "seam") {
        if !ids.contains(&one) {
            ids.push(one);
        }
    }
    if ids.is_empty() {
        return Err(bad("give seam or seams"));
    }
    for seam in &ids {
        seam_index(s, *seam)?;
    }
    Ok(ids)
}

fn weld_schema() -> Value {
    let mut props = json!({"weld": {"type": "boolean", "description": "true joins the sewn samples of both sides into shared particles in the solver; false keeps them as seam links."}});
    pick(&mut props);
    obj(props, &["weld"])
}

fn weld(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let ids = targets(s, a)?;
    let on = flag(a, "weld").ok_or_else(|| bad("weld is required"))?;
    let changed: Vec<u32> = s.garment.seams.iter().filter(|x| ids.contains(&x.id) && x.weld != on).map(|x| x.id).collect();
    let caches = s.garment.anim.caches.iter().filter(|c| c.kind == ffb_pattern::anim::CacheKind::Pattern).count();
    if changed.is_empty() {
        return Ok(json!({"changed": false, "seams": ids, "weld": on}));
    }
    let before = s.garment.clone();
    for seam in s.garment.seams.iter_mut().filter(|x| changed.contains(&x.id)) {
        seam.weld = on;
    }
    record(s, if on { "Weld Seam" } else { "Unweld Seam" }, before);
    Ok(json!({"changed": true, "seams": changed, "weld": on, "caches_to_rerecord": caches}))
}

fn rule_schema() -> Value {
    let mut props = json!({"spacing": json!({"type": ["number", "null"], "minimum": 1.0, "maximum": 1000.0, "unit": "mm", "description": "Stitch spacing. Both sides get max(round(length a / spacing), round(length b / spacing)) samples, at least one per segment, spread at equal material distance. null removes the rule."})});
    pick(&mut props);
    obj(props, &["spacing"])
}

fn rule(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let ids = targets(s, a)?;
    let spacing = match a.get("spacing") {
        Some(Value::Null) => None,
        Some(v) => Some(v.as_f64().filter(|x| (1.0..=1000.0).contains(x)).ok_or_else(|| bad("spacing must be between 1 and 1000 mm, or null"))?),
        None => return Err(bad("spacing is required")),
    };
    let before = s.garment.clone();
    for seam in s.garment.seams.iter_mut().filter(|x| ids.contains(&x.id)) {
        seam.stitch_rule = spacing.map(|spacing| StitchRule { spacing });
    }
    if s.garment == before {
        return Ok(json!({"changed": false, "seams": ids}));
    }
    let report: Vec<Value> = s
        .garment
        .seams
        .iter()
        .filter(|x| ids.contains(&x.id))
        .map(|x| match stitch_count(&s.garment, x) {
            Some((n, _)) => json!({"seam": x.id, "stitches": n}),
            None if x.stitch_rule.is_some() => json!({"seam": x.id, "stitches": null, "note": "the rule needs both sides on whole outline segments; it is kept but not applied"}),
            None => json!({"seam": x.id, "stitches": null}),
        })
        .collect();
    record(s, "Stitch Rule", before);
    Ok(json!({"changed": true, "seams": report}))
}

fn add_schema() -> Value {
    obj(
        json!({
            "panel": panel_id("Panel that carries both ends of the stitch."),
            "at": xy("First end of the stitch on the panel."),
            "to": xy("Second end of the stitch on the panel."),
            "stiffness": num("Pull of the stitch as a share of the cloth's stretch stiffness, 0 to 1 (default 0.25).", 0.0, MAX_PLEAT_STITCH, None),
            "space": space()
        }),
        &["panel", "at", "to"],
    )
}

fn add(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let panel = required_id(a, "panel")?;
    let p = s.garment.panels.iter().find(|p| p.id == panel).ok_or_else(|| missing(format!("no panel with id {panel}")))?;
    let world = text(a, "space") != Some("local");
    let place = p.placement();
    let conv = |v: [f64; 2]| if world { place.to_local(v) } else { v };
    let at = conv(optional_vec2(a, "at")?.ok_or_else(|| bad("at is required"))?);
    let to = conv(optional_vec2(a, "to")?.ok_or_else(|| bad("to is required"))?);
    if ffb_pattern::geom::dist(at, to) < 1e-6 {
        return Err(bad("the two ends of a pleat stitch must differ"));
    }
    let stiffness = number_or(a, "stiffness", 0.25);
    if !(0.0..=MAX_PLEAT_STITCH).contains(&stiffness) {
        return Err(bad("stiffness must be between 0 and 1"));
    }
    let before = s.garment.clone();
    let stitch = PleatStitch { id: next_pleat_stitch_id(&s.garment), panel, at, to, stiffness };
    let out = serde_json::to_value(&stitch).unwrap_or(Value::Null);
    s.garment.pleat_stitches.push(stitch);
    record(s, "Add Pleat Stitch", before);
    Ok(out)
}

fn delete_schema() -> Value {
    obj(
        json!({
            "stitch": panel_id("Pleat stitch id as listed by sew.list."),
            "stitches": {"type": "array", "minItems": 1, "items": {"type": "integer", "minimum": 1}, "description": "Several pleat stitch ids."},
            "all": {"type": "boolean", "default": false, "description": "Remove every pleat stitch."}
        }),
        &[],
    )
}

fn delete(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let ids: Vec<u32> = if flag(a, "all").unwrap_or(false) {
        s.garment.pleat_stitches.iter().map(|x| x.id).collect()
    } else {
        let mut ids = if a.get("stitches").is_some() { id_list(a, "stitches")? } else { Vec::new() };
        ids.extend(id(a, "stitch"));
        if ids.is_empty() {
            return Err(bad("give stitch, stitches or all"));
        }
        if let Some(gone) = ids.iter().find(|i| !s.garment.pleat_stitches.iter().any(|x| x.id == **i)) {
            return Err(missing(format!("no pleat stitch with id {gone}")));
        }
        ids
    };
    if ids.is_empty() {
        return Ok(json!({"changed": false, "removed": 0, "remaining": 0}));
    }
    let before = s.garment.clone();
    s.garment.pleat_stitches.retain(|x| !ids.contains(&x.id));
    record(s, "Delete Pleat Stitch", before);
    Ok(json!({"changed": true, "removed": ids.len(), "remaining": s.garment.pleat_stitches.len()}))
}

pub(super) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "sew.weld",
            mcp: "sew_weld",
            group: Group::Sew,
            label: "Weld Seam",
            description: "Turn welding on or off for one or several seams. A welded seam joins the sewn samples of both sides into one solver particle each (joined across seams that meet), so the seam cannot gape; panels keep their own UVs and per-panel vertex counts. Off by default. Welding changes the solver's particle count: recorded caches are kept but report weld_changed in anim.get until they are recorded again, and the neural solver builds its graph on the welded mesh. Sides with unequal sample counts weld only where samples line up; give the seam a stitch rule for a full weld.",
            keys: &[],
            hints: SET,
            schema: weld_schema,
            run: weld,
        },
        Command {
            id: "sew.stitch_rule",
            mcp: "sew_stitch_rule",
            group: Group::Sew,
            label: "Stitch Rule",
            description: "Give one or several seams a stitch spacing: both sides are meshed with the same number of samples, the larger of round(length / spacing) over the two sides, at least one per segment, at equal material distance, so unequal sides gather evenly and a weld joins every sample. Needs both sides on whole outline segments. spacing null removes the rule.",
            keys: &[],
            hints: SET,
            schema: rule_schema,
            run: rule,
        },
        Command {
            id: "pleat_stitch.add",
            mcp: "pleat_stitch_add",
            group: Group::Sew,
            label: "Add Pleat Stitch",
            description: "Add a pleat stitch: a short soft link between two points of one panel (nearest mesh vertices), pulled to 0.5 mm, that holds a pleat laid without sewing its lines. Stiffness is a share of the cloth's stretch stiffness, capped at 1.",
            keys: &[],
            hints: WRITE,
            schema: add_schema,
            run: add,
        },
        Command {
            id: "pleat_stitch.delete",
            mcp: "pleat_stitch_delete",
            group: Group::Sew,
            label: "Delete Pleat Stitch",
            description: "Remove one pleat stitch, several, or all of them.",
            keys: &[],
            hints: DESTROY,
            schema: delete_schema,
            run: delete,
        },
    ]
}
