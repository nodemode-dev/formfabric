use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use ffb_body::section_place::{bind, topology_hash};
use ffb_body::{skin, Body};
use ffb_pattern::{DrapeBake, Garment};
use serde_json::{json, Value};

use super::apply::posed_panels;
use super::build::rebuild;
use super::drape::rigid_fit;
use super::runtime::{lock, publish};
use crate::{Command, CommandError, Edit, Group, Session, WRITE};

const CELL: f32 = 40.0;
const CACHE_LIMIT: usize = 16;

fn bad(message: impl Into<String>) -> CommandError {
    CommandError::new("bad_args", message)
}

fn missing(message: impl Into<String>) -> CommandError {
    CommandError::new("not_found", message)
}

type V3 = [f32; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(a: V3) -> Option<V3> {
    let l = dot(a, a).sqrt();
    (l > 1e-12).then(|| [a[0] / l, a[1] / l, a[2] / l])
}

fn frame(pos: &[V3], t: [u32; 3]) -> Option<(V3, [V3; 3])> {
    let (a, b, c) = (*pos.get(t[0] as usize)?, *pos.get(t[1] as usize)?, *pos.get(t[2] as usize)?);
    let e1 = unit(sub(b, a))?;
    let n = unit(cross(sub(b, a), sub(c, a)))?;
    let e2 = cross(n, e1);
    Some((a, [e1, e2, n]))
}

fn point(pos: &[V3], t: [u32; 3], bary: [f32; 3]) -> Option<V3> {
    let (a, b, c) = (*pos.get(t[0] as usize)?, *pos.get(t[1] as usize)?, *pos.get(t[2] as usize)?);
    Some([0, 1, 2].map(|k| a[k] * bary[0] + b[k] * bary[1] + c[k] * bary[2]))
}

struct Finder<'a> {
    pos: &'a [V3],
    triangles: &'a [[u32; 3]],
    cells: HashMap<[i32; 3], Vec<u32>>,
}

fn key(p: V3) -> [i32; 3] {
    [(p[0] / CELL).floor() as i32, (p[1] / CELL).floor() as i32, (p[2] / CELL).floor() as i32]
}

impl<'a> Finder<'a> {
    fn new(pos: &'a [V3], triangles: &'a [[u32; 3]]) -> Finder<'a> {
        let mut cells: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        for (i, t) in triangles.iter().enumerate() {
            let Some(c) = point(pos, *t, [1.0 / 3.0; 3]) else { continue };
            cells.entry(key(c)).or_default().push(i as u32);
        }
        Finder { pos, triangles, cells }
    }

    fn nearest(&self, p: V3) -> Option<(u32, [f32; 3])> {
        let c = key(p);
        for ring in [1i32, 2, 4, 8] {
            let mut ids = Vec::new();
            for dx in -ring..=ring {
                for dy in -ring..=ring {
                    for dz in -ring..=ring {
                        if let Some(list) = self.cells.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                            ids.extend_from_slice(list);
                        }
                    }
                }
            }
            if ids.is_empty() {
                continue;
            }
            let tris: Vec<[u32; 3]> = ids.iter().map(|i| self.triangles[*i as usize]).collect();
            if let Some((k, bary, _)) = bind(self.pos, &tris, p) {
                return Some((ids[k as usize], bary));
            }
        }
        bind(self.pos, self.triangles, p).map(|(t, bary, _)| (t, bary))
    }
}

pub(crate) type Poses = Vec<(u32, Vec<V3>)>;
type Baked = (Vec<u32>, Vec<[f32; 2]>, Vec<V3>);

pub(crate) fn bake_points(body_pos: &[V3], triangles: &[[u32; 3]], cloth: &[V3]) -> Option<Baked> {
    let finder = Finder::new(body_pos, triangles);
    let mut tris = Vec::with_capacity(cloth.len());
    let mut bary = Vec::with_capacity(cloth.len());
    let mut offsets = Vec::with_capacity(cloth.len());
    for p in cloth {
        let (t, b) = finder.nearest(*p)?;
        let tri = triangles[t as usize];
        let q = point(body_pos, tri, b)?;
        let (_, axes) = frame(body_pos, tri)?;
        let d = sub(*p, q);
        tris.push(t);
        bary.push([b[0], b[1]]);
        offsets.push([dot(d, axes[0]), dot(d, axes[1]), dot(d, axes[2])]);
    }
    Some((tris, bary, offsets))
}

pub(crate) fn rebuild_points(bake: &DrapeBake, body_pos: &[V3], triangles: &[[u32; 3]]) -> Option<Vec<V3>> {
    bake.triangles
        .iter()
        .zip(&bake.bary)
        .zip(&bake.offsets)
        .map(|((t, b), o)| {
            let tri = *triangles.get(*t as usize)?;
            let q = point(body_pos, tri, [b[0], b[1], 1.0 - b[0] - b[1]])?;
            let (_, axes) = frame(body_pos, tri)?;
            Some([0, 1, 2].map(|k| q[k] + axes[0][k] * o[0] + axes[1][k] * o[1] + axes[2][k] * o[2]))
        })
        .collect()
}

fn body_index(s: &Session, a: &Value) -> Result<usize, CommandError> {
    match a.get("body").and_then(Value::as_u64) {
        Some(id) => s.bodies.iter().position(|b| u64::from(b.id) == id).ok_or_else(|| missing(format!("no body with id {id}"))),
        None => s.bodies.iter().position(|b| b.visible && !b.triangles.is_empty()).ok_or_else(|| missing("there is no visible body; use body.load_default")),
    }
}

fn panel_ids(s: &Session, a: &Value) -> Result<Vec<u32>, CommandError> {
    match a.get("panels").and_then(Value::as_array) {
        Some(list) if !list.is_empty() => list
            .iter()
            .map(|v| {
                let id = v.as_u64().ok_or_else(|| bad("panels must be panel ids"))? as u32;
                s.garment.index_of(id).map(|_| id).ok_or_else(|| missing(format!("no panel with id {id}")))
            })
            .collect(),
        _ => Ok(s.garment.panels.iter().filter(|p| !p.state.disabled).map(|p| p.id).collect()),
    }
}

fn bake(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let bi = body_index(s, a)?;
    let ids = panel_ids(s, a)?;
    let body = s.bodies[bi].clone();
    let posed = skin::posed_positions(&body);
    let topology = topology_hash(&body.triangles);
    let mut made = Vec::new();
    for id in &ids {
        let cloth = super::current_positions(s, *id)?;
        let (triangles, bary, offsets) = bake_points(&posed, &body.triangles, &cloth).ok_or_else(|| CommandError::new("invalid_geometry", format!("panel {id} could not be bound to the body")))?;
        let far = offsets.iter().map(|o| o[2].abs()).fold(0.0f32, f32::max);
        made.push((DrapeBake { panel: *id, body: body.id, topology, triangles, bary, offsets }, far));
    }
    let before = s.garment.clone();
    let mut report = Vec::new();
    for (b, far) in made {
        report.push(json!({"panel": b.panel, "vertices": b.triangles.len(), "farthest_mm": far}));
        s.garment.drapes.retain(|d| d.panel != b.panel);
        s.garment.drapes.push(b);
    }
    s.garment.drapes.sort_by_key(|d| d.panel);
    let after = s.garment.clone();
    if after != before {
        s.record(Edit::Garment { label: "Bake Drape".into(), before: Box::new(before), after: Box::new(after) });
    }
    Ok(json!({"body": body.id, "topology": topology, "panels": report}))
}

fn bake_clear(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let before = s.garment.clone();
    match a.get("panels").and_then(Value::as_array) {
        Some(list) if !list.is_empty() => {
            let ids: Vec<u64> = list.iter().filter_map(Value::as_u64).collect();
            s.garment.drapes.retain(|d| !ids.contains(&u64::from(d.panel)));
        }
        _ => s.garment.drapes.clear(),
    }
    let removed = before.drapes.len() - s.garment.drapes.len();
    let after = s.garment.clone();
    if after != before {
        s.record(Edit::Garment { label: "Clear Drape Bakes".into(), before: Box::new(before), after: Box::new(after) });
    }
    Ok(json!({"removed": removed, "left": s.garment.drapes.len()}))
}

pub(crate) struct Rebuilt {
    pub poses: Vec<(u32, Vec<V3>)>,
    pub skipped: Vec<(u32, &'static str)>,
}

pub(crate) fn reconstruct(s: &mut Session, body: &Body) -> Rebuilt {
    let posed = skin::posed_positions(body);
    let topology = topology_hash(&body.triangles);
    let mut out = Rebuilt { poses: Vec::new(), skipped: Vec::new() };
    let bakes = s.garment.drapes.clone();
    for b in &bakes {
        let Some(index) = s.garment.index_of(b.panel) else {
            out.skipped.push((b.panel, "the panel is gone"));
            continue;
        };
        if b.topology != topology {
            out.skipped.push((b.panel, "baked on a body with another mesh"));
            continue;
        }
        let n = s.mesh.ensure(&s.garment.panels[index], false).built.map(|m| m.mesh.positions.len()).unwrap_or(0);
        if n != b.triangles.len() {
            out.skipped.push((b.panel, "the panel was remeshed since the bake"));
            continue;
        }
        match rebuild_points(b, &posed, &body.triangles) {
            Some(p) => out.poses.push((b.panel, p)),
            None => out.skipped.push((b.panel, "the bake does not fit this body")),
        }
    }
    out
}

pub(crate) fn write_poses(s: &mut Session, poses: &[(u32, Vec<V3>)], label: &str) -> Vec<Edit> {
    let mut edits = Vec::new();
    for (id, pose) in poses {
        let Some(index) = s.garment.index_of(*id) else { continue };
        let Ok(built) = s.mesh.ensure(&s.garment.panels[index], false).built else { continue };
        let rest: Vec<[f32; 2]> = built.mesh.positions.iter().map(|p| [p[0] as f32, p[1] as f32]).collect();
        let tris: Vec<[u32; 3]> = built.mesh.triangles.clone();
        let before = s.garment.panels[index].clone();
        let mut after = before.clone();
        let mut place = after.place3d.clone().unwrap_or_default();
        if let Some((origin, rotation)) = rigid_fit(&rest, pose, &tris) {
            place.origin = origin;
            place.rotation = rotation;
            place.bend = 0.0;
        }
        place.pose = Some(pose.clone());
        after.place3d = Some(place);
        if after != before {
            s.garment.panels[index] = after.clone();
            edits.push(Edit::Panel { label: label.into(), index, before: Some(Box::new(before)), after: Some(Box::new(after)) });
        }
    }
    edits
}

fn signature(g: &Garment, posed: &[V3], settle: &Value) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_string(&g.drapes).unwrap_or_default().hash(&mut h);
    serde_json::to_string(&g.fabrics).unwrap_or_default().hash(&mut h);
    serde_json::to_string(&g.seams).unwrap_or_default().hash(&mut h);
    settle.to_string().hash(&mut h);
    for p in posed {
        for x in p {
            ((x * 10.0).round() as i64).hash(&mut h);
        }
    }
    h.finish()
}

pub(crate) fn conform_to(s: &mut Session, bi: usize, settle: Option<Value>, label: &str) -> Result<Value, CommandError> {
    if s.garment.drapes.is_empty() {
        return Err(missing("there is no drape bake; drape the garment and run drape.bake first"));
    }
    let body = s.bodies[bi].clone();
    let posed = skin::posed_positions(&body);
    let key = settle.as_ref().map(|a| signature(&s.garment, &posed, a));
    if let Some(hit) = key.and_then(|k| s.sim.conformed.get(&k).cloned()) {
        let edits = write_poses(s, &hit, label);
        if !edits.is_empty() {
            s.record(Edit::Many { label: label.into(), edits });
        }
        return Ok(json!({"body": body.id, "panels": hit.iter().map(|p| p.0).collect::<Vec<u32>>(), "cached": true, "settled": true}));
    }
    let rebuilt = reconstruct(s, &body);
    if rebuilt.poses.is_empty() {
        let why: Vec<Value> = rebuilt.skipped.iter().map(|(p, w)| json!({"panel": p, "reason": w})).collect();
        return Err(CommandError::new("invalid_geometry", format!("no bake fits this body: {}", serde_json::to_string(&why).unwrap_or_default())));
    }
    let mut edits = write_poses(s, &rebuilt.poses, label);
    let mut report = json!({"body": body.id, "panels": rebuilt.poses.iter().map(|p| p.0).collect::<Vec<u32>>(), "skipped": rebuilt.skipped.iter().map(|(p, w)| json!({"panel": p, "reason": w})).collect::<Vec<Value>>(), "cached": false, "settled": false});
    if let Some(args) = settle {
        rebuild(s)?;
        let start = {
            let mut c = lock(&s.sim.core);
            c.reset();
            let depth = c.stepper.as_ref().map_or(0.0, |st| st.max_penetration());
            if let Some(st) = c.stepper.as_mut() {
                st.push_out(1.0);
            }
            depth
        };
        let settled = super::settle::settle(s, &args)?;
        let inside = lock(&s.sim.core).stepper.as_ref().map_or(0.0, |st| st.max_penetration());
        let mut settled_poses = Vec::new();
        for (index, _, after) in posed_panels(s)? {
            if let Some(p) = after.place3d.as_ref().and_then(|q| q.pose.clone()) {
                if rebuilt.poses.iter().any(|(id, _)| *id == after.id) {
                    settled_poses.push((s.garment.panels[index].id, p));
                }
            }
        }
        edits.extend(write_poses(s, &settled_poses, label));
        if let Some(k) = key {
            if s.sim.conformed.len() >= CACHE_LIMIT {
                s.sim.conformed.clear();
            }
            s.sim.conformed.insert(k, settled_poses);
        }
        let snapshot = lock(&s.sim.core).snapshot();
        publish(&s.sink, &snapshot);
        report["settled"] = json!(true);
        report["inside_start_mm"] = json!(start);
        report["inside_mm"] = json!(inside);
        report["settle"] = settled.get("settle").cloned().unwrap_or(Value::Null);
    }
    if !edits.is_empty() {
        s.record(Edit::Many { label: label.into(), edits });
    }
    Ok(report)
}

fn conform(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let bi = body_index(s, a)?;
    let settle = a.get("settle").and_then(Value::as_bool).unwrap_or(true);
    let args = json!({"max_seconds": a.get("max_seconds").and_then(Value::as_f64).unwrap_or(2.0)});
    conform_to(s, bi, settle.then_some(args), "Conform Drape")
}

pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "drape.bake",
            mcp: "drape_bake",
            group: Group::Sim,
            label: "Bake Drape",
            description: "Store the draped garment relative to the body's skin: every cloth vertex keeps its nearest skin triangle, its place on it and its offset in that triangle's frame, so the drape can be rebuilt on the same body after its shape changes. The pattern, pins and placement are untouched. One undo step.",
            keys: &[],
            hints: WRITE,
            schema: || json!({"type": "object", "properties": {"body": {"type": "integer", "minimum": 1, "description": "Body the garment is draped on. Defaults to the first visible body."}, "panels": {"type": "array", "items": {"type": "integer"}, "description": "Panels to bake; default every enabled panel."}}, "required": [], "additionalProperties": false}),
            run: bake,
        },
        Command {
            id: "drape.bake_clear",
            mcp: "drape_bake_clear",
            group: Group::Sim,
            label: "Clear Drape Bakes",
            description: "Remove the drape bakes of the given panels, or all of them. One undo step.",
            keys: &[],
            hints: WRITE,
            schema: || json!({"type": "object", "properties": {"panels": {"type": "array", "items": {"type": "integer"}}}, "required": [], "additionalProperties": false}),
            run: bake_clear,
        },
        Command {
            id: "drape.conform",
            mcp: "drape_conform",
            group: Group::Sim,
            label: "Conform Drape",
            description: "Rebuild the baked drape on the body as it is now (after a slider, a pinned tape or a resize): each cloth vertex goes back to its place on its skin triangle, the cloth is pushed out of the body and, with settle (default true), settled with sim.settle's quiet-motion rule. Results are kept for the session by the exact input, so going back to an earlier shape is instant. Works across bodies of the same mesh; bakes from a body with another mesh are skipped and listed. One undo step.",
            keys: &[],
            hints: WRITE,
            schema: || json!({"type": "object", "properties": {"body": {"type": "integer", "minimum": 1}, "settle": {"type": "boolean", "default": true}, "max_seconds": {"type": "number", "minimum": 0.1, "maximum": 30.0, "default": 2.0, "unit": "s"}}, "required": [], "additionalProperties": false}),
            run: conform,
        },
    ]
}
