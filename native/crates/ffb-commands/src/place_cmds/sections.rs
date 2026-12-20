use ffb_body::measure::Slicer;
use ffb_body::section_place::{half_loops, walk, HalfLoops};
use ffb_body::skin;
use ffb_pattern::{BodySide, Place3D, SectionPlace};
use serde_json::{json, Value};

use super::common::{bad, body_schema, missing, obj, pick};
use crate::{Command, CommandError, Edit, Group, Session, READ, WRITE};

const STEP: f32 = 10.0;
const DEFAULT_EASE: f64 = 10.0;
const MAX_HEIGHTS: usize = 64;
const PREVIEW_POINTS: usize = 48;

fn sections_schema() -> Value {
    obj(
        json!({
            "panels": {"type": "array", "minItems": 1, "items": {"type": "integer", "minimum": 1}, "description": "Panels to place."},
            "body": body_schema(),
            "side": {"type": "string", "enum": ["auto", "front", "back"], "default": "auto", "description": "Half of the body each panel goes on. auto keeps the half its current 3D placement is on, front when it has none."},
            "top": {"type": "number", "minimum": 0, "maximum": 3000, "unit": "mm", "description": "Height above the floor of the panels' top edge. Default the body's waist."},
            "ease": {"type": "number", "minimum": 0, "maximum": 200, "unit": "mm", "description": "Distance the panels are held off the skin along the section's outward normal. Default 10."}
        }),
        &["panels"],
    )
}

fn preview_schema() -> Value {
    obj(
        json!({
            "body": body_schema(),
            "heights": {"type": "array", "minItems": 1, "maxItems": MAX_HEIGHTS, "items": {"type": "number", "minimum": 0, "maximum": 3000}, "unit": "mm", "description": "Heights above the floor to cut the body at."}
        }),
        &["heights"],
    )
}

struct Stack {
    y0: f32,
    loops: Vec<Option<HalfLoops>>,
}

impl Stack {
    fn new(slicer: &Slicer, lo: f32, hi: f32) -> Stack {
        let n = ((hi - lo) / STEP).ceil().max(0.0) as usize + 1;
        Stack { y0: lo, loops: (0..n).map(|k| half_loops(slicer, lo + k as f32 * STEP)).collect() }
    }

    fn at(&self, y: f32) -> Option<&HalfLoops> {
        let k = (((y - self.y0) / STEP).round().max(0.0) as usize).min(self.loops.len().saturating_sub(1));
        (0..self.loops.len()).flat_map(|d| [k.checked_sub(d), Some(k + d)]).flatten().filter(|i| *i < self.loops.len()).find_map(|i| self.loops[i].as_ref())
    }
}

fn side_of(panel: &ffb_pattern::Panel, centre_z: f32) -> BodySide {
    let z = panel.place3d.as_ref().map(|p| match &p.pose {
        Some(pose) if !pose.is_empty() => pose.iter().map(|q| q[2]).sum::<f32>() / pose.len() as f32,
        _ => p.origin[2] as f32,
    });
    match z {
        Some(z) if z < centre_z => BodySide::Back,
        _ => BodySide::Front,
    }
}

fn place_sections(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let ids: Vec<u32> = a.get("panels").and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_u64).map(|x| x as u32).collect()).unwrap_or_default();
    if ids.is_empty() {
        return Err(bad("panels must list panel ids"));
    }
    let bi = pick(s, a)?;
    let ease = a.get("ease").and_then(Value::as_f64).unwrap_or(DEFAULT_EASE);
    let wanted = a.get("side").and_then(Value::as_str).unwrap_or("auto");
    let body = s.bodies[bi].clone();
    let pos = skin::posed_positions(&body);
    let slicer = Slicer::new(&pos, &body.triangles);
    let top = match a.get("top").and_then(Value::as_f64) {
        Some(t) => t,
        None => crate::sample_cmds::Info::new(&body).map(|i| i.y_waist).ok_or_else(|| CommandError::new("invalid_geometry", "this body has no skeleton to find the waist on; give top"))?,
    };
    let (lo, hi) = slicer.range();
    let mut edits = Vec::new();
    let mut report = Vec::new();
    for id in &ids {
        let index = s.garment.index_of(*id).ok_or_else(|| missing(format!("no panel with id {id}")))?;
        let panel = s.garment.panels[index].clone();
        let built = s.mesh.ensure(&panel, false).built.map_err(|e| CommandError::new("invalid_geometry", format!("panel {id} cannot be meshed: {e}")))?;
        let b = ffb_pattern::path::bounds(&panel.outline, true).ok_or_else(|| CommandError::new("invalid_geometry", format!("panel {id} has no outline")))?;
        let (y_top, xc) = (b[1][1], 0.5 * (b[0][0] + b[1][0]));
        let low = (top - (y_top - b[0][1])) as f32;
        let stack = Stack::new(&slicer, low.max(lo), (top as f32).min(hi));
        let probe = stack.at(top as f32).ok_or_else(|| CommandError::new("invalid_geometry", format!("the body has no torso section near {top:.0} mm")))?;
        let side = match wanted {
            "front" => BodySide::Front,
            "back" => BodySide::Back,
            _ => side_of(&panel, probe.mid_z),
        };
        let mut widest = 0.0f32;
        let mut opened = 0usize;
        let pose: Vec<[f32; 3]> = built
            .mesh
            .positions
            .iter()
            .map(|p| {
                let y = (top - (y_top - p[1])) as f32;
                let Some(h) = stack.at(y) else { return [p[0] as f32, y, probe.mid_z] };
                let (line, len) = match side {
                    BodySide::Front => (&h.front, h.front_length()),
                    BodySide::Back => (&h.back, h.back_length()),
                };
                let ends = (line.first().copied().unwrap_or([0.0, 0.0]), line.last().copied().unwrap_or([0.0, 0.0]));
                let centre = [0.5 * (ends.0[0] + ends.1[0]), h.mid_z];
                let dx = (p[0] - xc) as f32;
                let s_arc = 0.5 * len + if side == BodySide::Front { dx } else { -dx };
                if s_arc < 0.0 || s_arc > len {
                    opened += 1;
                }
                widest = widest.max(len);
                let (q, n) = walk(line, centre, s_arc);
                [q[0] + n[0] * ease as f32, y, q[1] + n[1] * ease as f32]
            })
            .collect();
        let before = panel.clone();
        let mut after = panel.clone();
        after.place3d = Some(Place3D { origin: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], bend: 0.0, pose: Some(pose) });
        after.section = Some(SectionPlace { body: body.id, top_mm: top, side, ease_mm: ease });
        s.garment.panels[index] = after.clone();
        edits.push(Edit::Panel { label: "Place on Sections".into(), index, before: Some(Box::new(before)), after: Some(Box::new(after)) });
        report.push(json!({"panel": id, "side": side, "vertices": built.mesh.positions.len(), "beyond_sides": opened, "half_length": (f64::from(widest) * 10.0).round() / 10.0}));
    }
    s.record(Edit::Many { label: "Place on Sections".into(), edits });
    Ok(json!({"body": body.id, "top": top, "ease": ease, "panels": report}))
}

fn thin(line: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let step = (line.len() / PREVIEW_POINTS).max(1);
    let mut out: Vec<[f32; 2]> = line.iter().step_by(step).copied().collect();
    if let (Some(last), Some(kept)) = (line.last(), out.last()) {
        if kept != last {
            out.push(*last);
        }
    }
    out.iter().map(|p| [(p[0] * 10.0).round() / 10.0, (p[1] * 10.0).round() / 10.0]).collect()
}

fn preview(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let bi = pick(s, a)?;
    let heights: Vec<f64> = a.get("heights").and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
    if heights.is_empty() || heights.len() > MAX_HEIGHTS {
        return Err(bad(format!("heights must hold 1 to {MAX_HEIGHTS} numbers")));
    }
    let body = &s.bodies[bi];
    let pos = skin::posed_positions(body);
    let slicer = Slicer::new(&pos, &body.triangles);
    let loops: Vec<Value> = heights
        .iter()
        .map(|y| match half_loops(&slicer, *y as f32) {
            Some(h) => json!({"y": y, "mid_z": h.mid_z, "front": thin(&h.front), "back": thin(&h.back), "front_length": h.front_length(), "back_length": h.back_length()}),
            None => json!({"y": y, "front": null, "back": null}),
        })
        .collect();
    Ok(json!({"body": body.id, "sections": loops}))
}

pub(super) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "place.sections",
            mcp: "place_sections",
            group: Group::Body,
            label: "Place on Body Sections",
            description: "Place panels from horizontal sections of the posed body: at each height the torso section is split at its mid-depth into a front and a back half, and each panel row is walked along its half at even arc length from the half's middle, so side seams meet on asymmetric bodies and lengths are kept; a row wider than the half carries on past the side, straight out, instead of folding onto the side point. The panel's top edge goes to top (default the waist), each row as far below it as on the paper, held off the skin by ease. Writes each panel's 3D placement and its section record. One undo step.",
            keys: &[],
            hints: WRITE,
            schema: sections_schema,
            run: place_sections,
        },
        Command {
            id: "place.section_preview",
            mcp: "place_section_preview",
            group: Group::Body,
            label: "Body Section Preview",
            description: "Read the front and back half sections of the posed body at the given heights (points as [x, z] in millimetres, at most 48 each, left to right) with their arc lengths and the mid-depth they were split at, for drawing and for planning a placement. Read only.",
            keys: &[],
            hints: READ,
            schema: preview_schema,
            run: preview,
        },
    ]
}
