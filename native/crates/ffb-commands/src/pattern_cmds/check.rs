use ffb_pattern::sew::{end_valid, side_length};
use ffb_pattern::{path, polygon, EdgeKind, Garment, SeamEnd};
use serde_json::{json, Value};

use super::input::*;
use super::schema as sc;
use crate::{Command, CommandError, Edit, Group, Session, READ, WRITE};

const COORD_LIMIT: f64 = 50_000.0;
const NAME_LIMIT: usize = 80;
const CUT_GAP: f64 = 20.0;

fn issue(list: &mut Vec<Value>, severity: &str, kind: &str, id: u32, message: String) {
    list.push(json!({"severity": severity, "kind": kind, "id": id, "message": message}));
}

pub(crate) fn validate_garment(g: &Garment) -> Vec<Value> {
    let mut out = Vec::new();
    for p in &g.panels {
        if p.outline.len() < 3 {
            issue(&mut out, "error", "panel", p.id, format!("panel {} has an open outline of {} points", p.name, p.outline.len()));
            continue;
        }
        if p.outline.iter().flat_map(|q| [q.p[0], q.p[1]]).chain([p.position[0], p.position[1]]).any(|v| !v.is_finite() || v.abs() > COORD_LIMIT) {
            issue(&mut out, "error", "panel", p.id, format!("panel {} has a coordinate beyond {COORD_LIMIT} mm", p.name));
        }
        if p.name.chars().count() > NAME_LIMIT || p.name.trim().is_empty() {
            issue(&mut out, "warning", "panel", p.id, format!("panel {} needs a name of 1 to {NAME_LIMIT} characters", p.id));
        }
        if !(0.8..=700.0).contains(&p.particle_distance) {
            issue(&mut out, "error", "panel", p.id, format!("panel {} has particle distance {} mm, outside 0.8 to 700", p.name, p.particle_distance));
        }
        let ring = path::flatten_segments(&p.outline, true, 0.5);
        if !polygon::self_intersections(&ring, true).is_empty() {
            issue(&mut out, "error", "panel", p.id, format!("panel {} has an outline that crosses itself", p.name));
        }
        if polygon::signed_area(&path::flatten(&p.outline, true, 0.5)).abs() < 1.0 {
            issue(&mut out, "error", "panel", p.id, format!("panel {} has no area", p.name));
        }
    }
    for s in &g.seams {
        if s.a.is_empty() || s.b.is_empty() || !s.a.iter().chain(&s.b).all(|e| end_valid(g, e)) {
            issue(&mut out, "error", "seam", s.id, format!("seam {} refers to a missing panel, line or segment", s.id));
            continue;
        }
        let (la, lb) = (side_length(g, &s.a).unwrap_or(0.0), side_length(g, &s.b).unwrap_or(0.0));
        if la < 0.5 || lb < 0.5 {
            issue(&mut out, "error", "seam", s.id, format!("seam {} has a side shorter than 0.5 mm", s.id));
        }
        if !(0.05..=20.0).contains(&s.ratio) || !(0.0..=20.0).contains(&s.tension) {
            issue(&mut out, "error", "seam", s.id, format!("seam {} has ratio {} or tension {} out of range", s.id, s.ratio, s.tension));
        }
        if crate::sew_cmds::same_place(&s.a, &s.b) {
            issue(&mut out, "error", "seam", s.id, format!("seam {} sews a span onto itself", s.id));
        }
        if s.stitch_rule.is_some() && crate::sew_cmds::stitch_count(g, s).is_none() {
            issue(&mut out, "warning", "seam", s.id, format!("seam {} has a stitch rule but a side is not on whole outline segments, so the rule is not applied", s.id));
        }
        if s.weld && s.stitch_rule.is_none() && (s.ratio - 1.0).abs() > 1e-9 {
            issue(&mut out, "warning", "seam", s.id, format!("seam {} is welded with ratio {}; without a stitch rule only lined-up samples weld", s.id, s.ratio));
        }
        if s.gather.is_some() && s.ratio <= 1.0 {
            issue(&mut out, "warning", "seam", s.id, format!("seam {} has a gather profile but no gather (ratio {})", s.id, s.ratio));
        }
    }
    let live = |id: u32| g.panels.iter().find(|p| p.id == id);
    for t in &g.tacks {
        if [&t.a, &t.b].iter().any(|e| e.panel.is_some_and(|p| live(p).is_none())) {
            issue(&mut out, "error", "tack", t.id, format!("tack {} refers to a missing panel", t.id));
        }
    }
    for st in &g.pleat_stitches {
        match live(st.panel) {
            None => issue(&mut out, "error", "pleat_stitch", st.id, format!("pleat stitch {} refers to a missing panel", st.id)),
            Some(p) => {
                let ring = path::flatten(&p.outline, true, 0.5);
                if !polygon::contains(&ring, st.at) || !polygon::contains(&ring, st.to) {
                    issue(&mut out, "warning", "pleat_stitch", st.id, format!("pleat stitch {} has an end outside panel {}", st.id, p.name));
                }
            }
        }
    }
    for f in g.finishes.iter().filter(|f| f.kind == EdgeKind::Hem) {
        if f.layers == 0 || f.width <= 0.0 {
            issue(&mut out, "warning", "finish", f.id, format!("hem {} has no layers or depth and adds nothing", f.id));
        }
    }
    out
}

fn validate(s: &mut Session, _a: &Value) -> Result<Value, CommandError> {
    let issues = validate_garment(&s.garment);
    let errors = issues.iter().filter(|i| i["severity"] == "error").count();
    Ok(json!({"ok": errors == 0, "errors": errors, "warnings": issues.len() - errors, "issues": issues}))
}

fn cut_schema() -> Value {
    sc::obj(
        json!({
            "panel": sc::panel(),
            "from": sc::xy("A point on the cut line."),
            "to": sc::xy("A second point on the cut line; the line runs through both, across the whole panel."),
            "gap": sc::mm("How far the new piece is moved away from the cut on the pattern plane.", 0.0, 10_000.0, Some(CUT_GAP)),
            "space": sc::text("world: points on the pattern plane. local: points inside the panel before its position, rotation and mirror apply.", &["world", "local"])
        }),
        &["panel", "from", "to"],
    )
}

fn cut(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    check(cut_schema, a)?;
    let id = required_id(a, "panel")?;
    let index = s.garment.index_of(id).ok_or_else(|| missing(format!("no panel with id {id}")))?;
    let panel = s.garment.panels[index].clone();
    if panel.link.is_some() || s.garment.panels.iter().any(|p| p.link.as_ref().is_some_and(|l| l.source == id)) {
        return Err(bad("unlink the panel before cutting it"));
    }
    let sp = space(a);
    let from = to_local(&panel, sp, optional_vec2(a, "from")?.ok_or_else(|| bad("from is required"))?);
    let to = to_local(&panel, sp, optional_vec2(a, "to")?.ok_or_else(|| bad("to is required"))?);
    let pieces = ffb_pattern::cut::cut(&panel.outline, from, to).map_err(geometry)?;
    let gap = number_or(a, "gap", CUT_GAP);
    let before = s.garment.clone();
    let dir = ffb_pattern::geom::unit(ffb_pattern::geom::sub(to, from)).unwrap_or([1.0, 0.0]);
    let normal = [-dir[1], dir[0]];
    let side = |pts: &[ffb_pattern::Point]| -> f64 { pts.iter().map(|q| ffb_pattern::geom::dot(normal, ffb_pattern::geom::sub(q.p, from))).sum::<f64>() };
    let away = if side(&pieces.second) >= 0.0 { 1.0 } else { -1.0 };
    let shift_local = ffb_pattern::geom::mul(normal, away * gap);
    let ring_b = path::flatten(&pieces.second, true, 0.5);
    let mut first = panel.clone();
    first.outline = pieces.first.clone();
    first.notches.clear();
    first.place3d = None;
    let mut second = panel.clone();
    let mut next = s.garment.next_id();
    second.id = next;
    next += 1;
    second.name = format!("{} 2", panel.name);
    second.outline = pieces.second.iter().map(|q| ffb_pattern::Point { p: ffb_pattern::geom::add(q.p, shift_local), ..q.clone() }).collect();
    second.notches.clear();
    second.place3d = None;
    second.prints.clear();
    let (keep_a, keep_b): (Vec<_>, Vec<_>) = panel.inner.iter().cloned().partition(|inner| {
        let pts = path::flatten(&inner.points, inner.closed, 0.5);
        let mid = pts.get(pts.len() / 2).copied().unwrap_or([0.0, 0.0]);
        !polygon::contains(&ring_b, mid)
    });
    first.inner = keep_a;
    let mut gone_over: Vec<(u32, u32)> = Vec::new();
    second.inner = keep_b
        .into_iter()
        .map(|mut inner| {
            gone_over.push((inner.id, next));
            inner.id = next;
            next += 1;
            for q in inner.points.iter_mut() {
                q.p = ffb_pattern::geom::add(q.p, shift_local);
            }
            inner
        })
        .collect();
    let second_id = second.id;
    crate::sim_cmds::carry::part(s, &panel, [(&mut first, [0.0; 2]), (&mut second, shift_local)]);
    s.garment.panels[index] = first;
    s.garment.panels.insert(index + 1, second);
    let seams_before = s.garment.seams.len();
    let moved = |e: &SeamEnd| -> Vec<SeamEnd> {
        match (e.panel == id, e.inner) {
            (false, _) => vec![e.clone()],
            (true, None) => pieces.ends(e, [id, second_id]),
            (true, Some(line)) => vec![gone_over.iter().find(|g| g.0 == line).map_or_else(|| e.clone(), |g| SeamEnd { panel: second_id, inner: Some(g.1), ..e.clone() })],
        }
    };
    for seam in &mut s.garment.seams {
        seam.a = seam.a.iter().flat_map(moved).collect();
        seam.b = seam.b.iter().flat_map(moved).collect();
    }
    s.garment.tacks.retain(|t| t.a.panel != Some(id) && t.b.panel != Some(id));
    s.garment.pins.retain(|p| p.panel != id);
    s.garment.pleat_stitches.retain(|p| p.panel != id);
    ffb_pattern::sew::prune(&mut s.garment);
    let seams_removed = seams_before - s.garment.seams.len();
    ffb_pattern::trim::prune(&mut s.garment);
    ffb_pattern::sew::note_unfit(id, None, ffb_pattern::grade::Unfit::Cut);
    let after = s.garment.clone();
    s.record(Edit::Garment { label: "Cut Panel".into(), before: Box::new(before), after: Box::new(after) });
    Ok(json!({"panels": [id, second_id], "cut_length": pieces.length, "seams_removed": seams_removed}))
}

pub(super) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "pattern.validate",
            mcp: "pattern_validate",
            group: Group::Pattern,
            label: "Validate Pattern",
            description: "Check the whole garment without changing it: open or self-crossing outlines, panels without area, coordinates beyond 50,000 mm, names over 80 characters, particle distances out of range, seams that refer to missing lines or segments, have a side under 0.5 mm, sew a span onto itself or carry a stitch rule, weld or gather profile that cannot apply, tacks and pleat stitches on missing panels, and hems that add nothing. Returns ok, the error and warning counts and each issue with its kind and id.",
            keys: &[],
            hints: READ,
            schema: crate::no_args,
            run: validate,
        },
        Command {
            id: "pattern.cut",
            mcp: "pattern_cut",
            group: Group::Pattern,
            label: "Cut Panel",
            description: "Cut a panel in two along the straight line through from and to, where that line crosses the panel nearest the middle of the two points. The panel keeps its id and one piece; the other piece becomes a new panel, moved gap mm away from the cut on the paper. Inner lines go to the piece holding their middle. Seams stay on the lines they were on, and in 3D both pieces stay where the panel was, draped if it was draped; the cut itself is left open. Notches, tacks, pins and pleat stitches on the panel are removed, and its grade rules are marked as no longer fitting. One undo step.",
            keys: &[],
            hints: WRITE,
            schema: cut_schema,
            run: cut,
        },
    ]
}
