use std::collections::BTreeMap;

use ffb_pattern::grade::{self, GradeAxis, GradeRule, Unfit};
use ffb_pattern::sew::Op;
use serde_json::{json, Value};

use crate::{Command, CommandError, Edit, Group, Session, READ, SET, WRITE};

const FOLLOWS: [&str; 6] = ["body.resize", "shape.set", "shape.reset", "shape.pin", "shape.unpin", "body.load_default"];

fn bad(message: impl Into<String>) -> CommandError {
    CommandError::new("bad_args", message)
}

fn missing(message: impl Into<String>) -> CommandError {
    CommandError::new("not_found", message)
}

fn body_index(s: &Session, wanted: Option<u64>) -> Result<usize, CommandError> {
    let wanted = wanted.or(s.garment.grade.body.map(u64::from));
    match wanted {
        Some(id) => s.bodies.iter().position(|b| u64::from(b.id) == id).ok_or_else(|| missing(format!("no body with id {id}"))),
        None => s.bodies.iter().position(|b| b.visible).or_else(|| (!s.bodies.is_empty()).then_some(0)).ok_or_else(|| missing("there is no body; use body.load_default")),
    }
}

pub(crate) fn measures(s: &Session, bi: usize) -> BTreeMap<String, f64> {
    let b = &s.bodies[bi];
    let mut out = b.measurements.clone();
    if let Some(shape) = &b.shape {
        if let Ok(t) = ffb_shape::shaped(shape).and_then(|sh| ffb_shape::tapes(&sh)) {
            for r in t.readings {
                out.insert(r.name, f64::from(r.cm) * 10.0);
            }
        }
    }
    out
}

fn commit(s: &mut Session, label: &str, before: ffb_pattern::Garment) {
    if s.garment != before {
        let after = s.garment.clone();
        s.record(Edit::Garment { label: label.into(), before: Box::new(before), after: Box::new(after) });
    }
}

fn rule_json(r: &GradeRule) -> Value {
    json!({"id": r.id, "panel": r.panel, "points": r.points, "measure": r.measure, "axis": r.axis, "fraction": r.fraction, "base_mm": r.base, "unfit": r.unfit.map(Unfit::why)})
}

fn news(garment: &ffb_pattern::Garment, r: &GradeRule, state: &str, why: &str) -> Value {
    let name = garment.panels.iter().find(|p| p.id == r.panel).map(|p| p.name.as_str());
    json!({"rule": r.id, "panel": r.panel, "panel_name": name, "measure": r.measure, "state": state, "why": why})
}

pub(crate) fn tell(s: &mut Session, result: &mut Result<Value, CommandError>) {
    let news = std::mem::take(&mut s.grade_news);
    if let (false, Ok(Value::Object(reply))) = (news.is_empty(), result) {
        reply.insert("grade_rules".into(), Value::Array(news));
    }
}

pub(crate) fn follow(s: &mut Session, ops: &[Op]) {
    if s.garment.grade.rules.is_empty() {
        return;
    }
    let rules = s.garment.grade.rules.clone();
    grade::follow(&mut s.garment, ops);
    if s.garment.grade.rules == rules {
        return;
    }
    for (old, new) in rules.iter().zip(&s.garment.grade.rules) {
        if let (None, Some(unfit)) = (old.unfit, new.unfit) {
            s.grade_news.push(news(&s.garment, new, "unfit", unfit.why()));
        }
    }
    let after = s.garment.clone();
    let mut before = after.clone();
    before.grade.rules = rules;
    s.history.amend_last(Edit::Garment { label: "Grade Rules".into(), before: Box::new(before), after: Box::new(after) });
}

fn rule_add(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let panel = a.get("panel").and_then(Value::as_u64).ok_or_else(|| bad("panel must be a panel id"))? as u32;
    let index = s.garment.index_of(panel).ok_or_else(|| missing(format!("no panel with id {panel}")))?;
    let points: Vec<u32> = a.get("points").and_then(Value::as_array).ok_or_else(|| bad("points must be a list of outline point indices"))?.iter().map(|v| v.as_u64().map(|x| x as u32).ok_or_else(|| bad("points must be whole numbers"))).collect::<Result<_, _>>()?;
    let measure = a.get("measure").and_then(Value::as_str).ok_or_else(|| bad("measure must name a body measurement, such as waist or hip"))?.to_string();
    let axis = match a.get("axis").and_then(Value::as_str).unwrap_or("x") {
        "x" => GradeAxis::X,
        "y" => GradeAxis::Y,
        _ => return Err(bad("axis is x or y")),
    };
    let fraction = a.get("fraction").and_then(Value::as_f64).unwrap_or(0.25);
    let bi = body_index(s, a.get("body").and_then(Value::as_u64))?;
    let m = measures(s, bi);
    let base = *m.get(&measure).ok_or_else(|| missing(format!("the body has no measurement {measure}; it has {}", m.keys().cloned().collect::<Vec<_>>().join(", "))))?;
    let rule = GradeRule { id: s.garment.grade.next_id(), panel, points, measure, axis, fraction, base, outline: s.garment.panels[index].outline.len(), unfit: None };
    grade::check_rule(&s.garment.panels[index], &rule).map_err(bad)?;
    let before = s.garment.clone();
    let body = s.bodies[bi].id;
    s.garment.grade.body.get_or_insert(body);
    s.garment.grade.rules.push(rule.clone());
    commit(s, "Add Grade Rule", before);
    Ok(rule_json(&rule))
}

fn rule_remove(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let id = a.get("id").and_then(Value::as_u64).ok_or_else(|| bad("id must be a grade rule id"))? as u32;
    let before = s.garment.clone();
    s.garment.grade.rules.retain(|r| r.id != id);
    if s.garment.grade.rules.len() == before.grade.rules.len() {
        return Err(missing(format!("no grade rule {id}")));
    }
    commit(s, "Remove Grade Rule", before);
    Ok(json!({"removed": id, "left": s.garment.grade.rules.len()}))
}

fn apply(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let bi = body_index(s, a.get("body").and_then(Value::as_u64))?;
    if s.garment.grade.rules.is_empty() {
        return Err(missing("there are no grade rules; add them with grade.rule_add"));
    }
    if s.garment.grade.rules.iter().all(|r| r.unfit.is_some()) {
        return Err(missing("no grade rule fits its panel any more; see grade.report, then remove them and add them again with grade.rule_add"));
    }
    let m = measures(s, bi);
    let before = s.garment.clone();
    let moved = grade::apply(&mut s.garment, &m).map_err(|e| {
        CommandError::new("invalid_geometry", e)
    });
    let moved = match moved {
        Ok(m) => m,
        Err(e) => {
            s.garment = before;
            return Err(e);
        }
    };
    commit(s, "Grade to Body", before);
    let left_out: Vec<Value> = s.garment.grade.rules.iter().filter_map(|r| r.unfit.map(|u| news(&s.garment, r, "unfit", u.why()))).collect();
    Ok(json!({"body": s.bodies[bi].id, "moved": moved, "left_out": left_out}))
}

fn fit(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let bi = body_index(s, a.get("body").and_then(Value::as_u64))?;
    let targets = a.get("targets").and_then(Value::as_object).ok_or_else(|| bad("targets must be an object of measurement to ease in millimetres, such as {\"waist\": 20, \"hip\": 40}"))?;
    let m = measures(s, bi);
    let before = s.garment.clone();
    let mut out = Vec::new();
    for (measure, ease) in targets {
        let ease = ease.as_f64().filter(|x| x.is_finite() && (-200.0..=800.0).contains(x)).ok_or_else(|| bad(format!("the ease for {measure} must be from -200 to 800 mm")))?;
        let body = match m.get(measure) {
            Some(v) => *v,
            None => {
                s.garment = before;
                return Err(missing(format!("the body has no measurement {measure}")));
            }
        };
        match grade::fit(&mut s.garment, measure, body, ease) {
            Ok(f) => out.push(f),
            Err(e) => {
                s.garment = before;
                return Err(CommandError::new("invalid_geometry", e));
            }
        }
    }
    commit(s, "Fit Pattern to Body", before);
    Ok(json!({"body": s.bodies[bi].id, "fitted": out}))
}

fn report(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let rules: Vec<Value> = s.garment.grade.rules.iter().map(rule_json).collect();
    let bi = body_index(s, a.get("body").and_then(Value::as_u64)).ok();
    let m = bi.map(|i| measures(s, i)).unwrap_or_default();
    let pending: Vec<Value> = s
        .garment
        .grade
        .rules
        .iter()
        .filter(|r| r.unfit.is_none())
        .map(|r| {
            let now = m.get(&r.measure).copied();
            json!({"rule": r.id, "measure": r.measure, "now_mm": now, "change_mm": now.map(|v| v - r.base), "move_mm": now.map(|v| (v - r.base) * r.fraction)})
        })
        .collect();
    let mut girths = serde_json::Map::new();
    let names: std::collections::BTreeSet<String> = s.garment.grade.rules.iter().filter(|r| r.axis == GradeAxis::X).map(|r| r.measure.clone()).collect();
    for name in names {
        let refs: Vec<&GradeRule> = s.garment.grade.rules.iter().filter(|r| r.measure == name && r.axis == GradeAxis::X).collect();
        let whole = refs.iter().all(|r| r.unfit.is_none());
        girths.insert(name.clone(), json!({"garment_mm": whole.then(|| grade::garment_girth(&s.garment, &refs)), "body_mm": m.get(&name)}));
    }
    Ok(json!({"auto": s.garment.grade.auto, "body": s.garment.grade.body, "rules": rules, "pending": pending, "girths": girths}))
}

fn auto(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let on = a.get("on").and_then(Value::as_bool).ok_or_else(|| bad("on must be true or false"))?;
    let before = s.garment.clone();
    s.garment.grade.auto = on;
    if let Some(id) = a.get("body").and_then(Value::as_u64) {
        let bi = body_index(s, Some(id))?;
        s.garment.grade.body = Some(s.bodies[bi].id);
    }
    commit(s, "Grade Automatically", before);
    Ok(json!({"auto": on, "body": s.garment.grade.body}))
}

pub(crate) fn after_change(s: &mut Session, command: &str) {
    if s.garment.grade.rules.is_empty() || command.starts_with("grade.") || command.starts_with("history.") || command.starts_with("file.") {
        return;
    }
    let before = s.garment.clone();
    let live: Vec<u32> = s.garment.panels.iter().map(|p| p.id).collect();
    for r in s.garment.grade.rules.iter().filter(|r| !live.contains(&r.panel)) {
        s.grade_news.push(news(&s.garment, r, "removed", "its panel was removed"));
    }
    s.garment.grade.rules.retain(|r| live.contains(&r.panel));
    if s.garment.grade.auto && FOLLOWS.contains(&command) {
        if let Ok(bi) = body_index(s, None) {
            let m = measures(s, bi);
            if grade::apply(&mut s.garment, &m).is_err() {
                s.garment = before;
                return;
            }
        }
    }
    if s.garment != before {
        let after = s.garment.clone();
        s.history.amend_last(Edit::Garment { label: "Regrade".into(), before: Box::new(before), after: Box::new(after) });
    }
}

fn id() -> Value {
    json!({"type": "integer", "minimum": 1, "description": "Body to measure. Defaults to the grading body, else the first visible body."})
}

pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "grade.rule_add",
            mcp: "grade_rule_add",
            group: Group::Pattern,
            label: "Add Grade Rule",
            description: "Bind outline points of a panel to a body measurement: when the measurement changes by d millimetres, grade.apply moves the points by fraction times d along x or y on the paper (handles keep their shape). The measurement's value now is stored as the rule's base. Measurement names are those of body.measure and, on a body made from the pack, its tapes (waist, hip, chest, thigh and the rest). The rule keeps to its points when points are added, deleted or rounded, and when the panel is mirrored; when an edit leaves it nothing to hold on to, it is marked as no longer fitting and named in that command's reply under grade_rules. One undo step.",
            keys: &[],
            hints: WRITE,
            schema: || json!({"type": "object", "properties": {"panel": {"type": "integer", "minimum": 1}, "points": {"type": "array", "items": {"type": "integer", "minimum": 0}, "minItems": 1, "description": "Outline point indices."}, "measure": {"type": "string"}, "axis": {"type": "string", "enum": ["x", "y"], "default": "x"}, "fraction": {"type": "number", "minimum": -4, "maximum": 4, "default": 0.25, "description": "Share of the measurement change the points move; negative moves the other way. A girth split over four side seams is 0.25 each side."}, "body": id()}, "required": ["panel", "points", "measure"], "additionalProperties": false}),
            run: rule_add,
        },
        Command {
            id: "grade.rule_remove",
            mcp: "grade_rule_remove",
            group: Group::Pattern,
            label: "Remove Grade Rule",
            description: "Remove a grade rule. One undo step.",
            keys: &[],
            hints: WRITE,
            schema: || json!({"type": "object", "properties": {"id": {"type": "integer", "minimum": 1}}, "required": ["id"], "additionalProperties": false}),
            run: rule_remove,
        },
        Command {
            id: "grade.apply",
            mcp: "grade_apply",
            group: Group::Pattern,
            label: "Grade to Body",
            description: "Regrade every bound panel to the body's measurements now: each rule moves its points by fraction times the change since its base, then takes the new value as its base. A rule that no longer fits its panel moves nothing and is listed under left_out. A grade that would make an outline cross itself is refused and nothing moves. One undo step.",
            keys: &[],
            hints: WRITE,
            schema: || json!({"type": "object", "properties": {"body": id()}, "required": [], "additionalProperties": false}),
            run: apply,
        },
        Command {
            id: "grade.fit",
            mcp: "grade_fit",
            group: Group::Pattern,
            label: "Fit Pattern to Body",
            description: "Fit the pattern's girths to the body plus ease, from the paper, without a simulation: for each measurement, the garment girth is the width of the panels its x rules sit on, at the height of their points (each mirrored or linked copy of a panel counts too), and the rules' points move out or in so that girth equals the body's plus the ease. The rules' fractions are then set so the garment girth follows the body one to one. One undo step.",
            keys: &[],
            hints: WRITE,
            schema: || json!({"type": "object", "properties": {"targets": {"type": "object", "description": "Measurement to ease in millimetres, such as {\"waist\": 20, \"hip\": 40}."}, "body": id()}, "required": ["targets"], "additionalProperties": false}),
            run: fit,
        },
        Command {
            id: "grade.report",
            mcp: "grade_report",
            group: Group::Pattern,
            label: "Grading",
            description: "The grade rules with their bases, what each would move now on the body, and per measurement the garment girth from the paper against the body's. unfit says why a rule no longer fits its panel; a girth with such a rule is not measured, and grade.fit refuses it until the rule is removed.",
            keys: &[],
            hints: READ,
            schema: || json!({"type": "object", "properties": {"body": id()}, "required": [], "additionalProperties": false}),
            run: report,
        },
        Command {
            id: "grade.auto",
            mcp: "grade_auto",
            group: Group::Pattern,
            label: "Grade Automatically",
            description: "Regrade automatically after every change to the grading body (a slider, a pinned tape, a resize), inside the same undo step. Off by default, so nothing on the paper moves without asking.",
            keys: &[],
            hints: SET,
            schema: || json!({"type": "object", "properties": {"on": {"type": "boolean"}, "body": id()}, "required": ["on"], "additionalProperties": false}),
            run: auto,
        },
    ]
}
