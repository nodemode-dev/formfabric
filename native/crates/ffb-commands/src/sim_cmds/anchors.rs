use ffb_body::section_place::{bind, resolve, topology_hash};
use ffb_body::skin;
use ffb_mesh::PanelMesh;
use ffb_pattern::{Garment, SkinAnchor};
use ffb_sim::{Cloth, Collider, PinPoint};
use serde_json::{json, Value};

use super::assemble::nearest_vertex;
use crate::{Command, CommandError, Edit, Group, Session, WRITE};

const MIN_OFFSET: f32 = 1.0;
const MAX_OFFSET: f32 = 100.0;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Skinned {
    pub vertex: u32,
    pub slot: usize,
    pub count: usize,
    pub triangle: u32,
    pub bary: [f32; 3],
    pub offset: f32,
}

pub(crate) fn follow(skin: &[Skinned], colliders: &[Collider], targets: &mut Vec<(u32, [f32; 3])>) {
    for a in skin {
        if let Some(Collider::Mesh { positions, triangles }) = colliders.get(a.slot) {
            if positions.len() == a.count {
                if let Some(t) = resolve(positions, triangles, a.triangle, a.bary, a.offset) {
                    targets.retain(|(v, _)| *v != a.vertex);
                    targets.push((a.vertex, t));
                }
            }
        }
    }
}

struct Posed {
    id: u32,
    slot: usize,
    positions: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
    topology: u64,
}

fn posed(bodies: &[ffb_body::Body]) -> Vec<Posed> {
    bodies
        .iter()
        .filter(|b| b.visible && !b.triangles.is_empty())
        .enumerate()
        .map(|(slot, b)| Posed { id: b.id, slot, positions: skin::posed_positions(b), triangles: b.triangles.clone(), topology: topology_hash(&b.triangles) })
        .collect()
}

pub(crate) struct Bound {
    pub skin: Vec<Skinned>,
    pub reanchored: usize,
}

fn boundary_vertices(panel: &ffb_pattern::Panel, mesh: &PanelMesh, end: &ffb_pattern::SeamEnd) -> Vec<usize> {
    let (lo, hi) = if end.t0 <= end.t1 { (end.t0, end.t1) } else { (end.t1, end.t0) };
    let n = ffb_pattern::path::seg_count(panel.outline.len(), true);
    mesh.boundary
        .iter()
        .zip(&mesh.boundary_param)
        .filter(|(_, (seg, t))| (*seg == end.segment && *t >= lo - 1e-9 && *t <= hi + 1e-9) || (hi > 1.0 - 1e-9 && n > 0 && *seg == (end.segment + 1) % n && *t < 1e-9))
        .map(|(v, _)| *v as usize)
        .collect()
}

pub(crate) fn bind_all(garment: &Garment, bodies: &[ffb_body::Body], meshes: &std::collections::BTreeMap<u32, PanelMesh>, start_of: &dyn Fn(u32) -> Option<usize>, cloth: &mut Cloth) -> Bound {
    let mut out = Bound { skin: Vec::new(), reanchored: 0 };
    if garment.edge_attach.is_empty() && !garment.pins.iter().any(|p| p.anchor.is_some()) {
        return out;
    }
    let bodies = posed(bodies);
    let pin = |vertex: usize, body: &Posed, triangle: u32, bary: [f32; 3], offset: f32, out: &mut Bound, cloth: &mut Cloth| {
        let Some(target) = resolve(&body.positions, &body.triangles, triangle, bary, offset) else { return };
        cloth.pins.retain(|p| p.vertex as usize != vertex);
        cloth.pins.push(PinPoint { vertex: vertex as u32, target });
        out.skin.push(Skinned { vertex: vertex as u32, slot: body.slot, count: body.positions.len(), triangle, bary, offset });
    };
    for p in &garment.pins {
        let Some(a) = p.anchor.as_ref() else { continue };
        let (Some(m), Some(start), Some(body)) = (meshes.get(&p.panel), start_of(p.panel), bodies.iter().find(|b| b.id == a.body)) else { continue };
        let Some(local) = nearest_vertex(m, p.point) else { continue };
        if a.topology == body.topology && (a.triangle as usize) < body.triangles.len() {
            pin(start + local, body, a.triangle, a.bary, a.normal_offset, &mut out, cloth);
        } else if let Some((t, bary, _)) = bind(&body.positions, &body.triangles, a.point) {
            out.reanchored += 1;
            pin(start + local, body, t, bary, a.normal_offset, &mut out, cloth);
        }
    }
    for attach in &garment.edge_attach {
        let Some(body) = bodies.iter().find(|b| b.id == attach.body) else { continue };
        for end in &attach.spans {
            let (Some(panel), Some(m), Some(start)) = (garment.panels.iter().find(|q| q.id == end.panel), meshes.get(&end.panel), start_of(end.panel)) else { continue };
            for v in boundary_vertices(panel, m, end) {
                let Some(at) = cloth.positions.get(start + v).copied() else { continue };
                if let Some((t, bary, _)) = bind(&body.positions, &body.triangles, at) {
                    pin(start + v, body, t, bary, attach.offset as f32, &mut out, cloth);
                }
            }
        }
    }
    out
}

fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "pins": {"type": "array", "minItems": 1, "items": {"type": "integer", "minimum": 1}, "description": "Pin ids to bind. Leave out for every pin."},
            "body": {"type": "integer", "minimum": 1, "description": "Body to bind to. Default the first body."},
            "offset": {"type": "number", "minimum": 0, "maximum": MAX_OFFSET, "unit": "mm", "description": "Distance off the skin along its normal. Default: the pin's present distance, at least 1 mm."},
            "clear": {"type": "boolean", "default": false, "description": "Remove the skin binding instead, so the pins hold their world target again."}
        },
        "required": [],
        "additionalProperties": false
    })
}

fn anchor(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let wanted: Option<Vec<u32>> = a.get("pins").and_then(Value::as_array).map(|l| l.iter().filter_map(Value::as_u64).map(|x| x as u32).collect());
    let ids: Vec<u32> = s.garment.pins.iter().map(|p| p.id).filter(|id| wanted.as_ref().is_none_or(|w| w.contains(id))).collect();
    if let Some(w) = &wanted {
        if let Some(gone) = w.iter().find(|id| !ids.contains(id)) {
            return Err(CommandError::new("not_found", format!("no pin with id {gone}")));
        }
    }
    if ids.is_empty() {
        return Err(CommandError::new("not_found", "there are no pins to bind; add them with pin.add"));
    }
    let before = s.garment.pins.clone();
    if a.get("clear").and_then(Value::as_bool).unwrap_or(false) {
        for p in s.garment.pins.iter_mut().filter(|p| ids.contains(&p.id)) {
            p.anchor = None;
        }
        let after = s.garment.pins.clone();
        s.record(Edit::Pins { label: "Unbind Pins".into(), before, after });
        return Ok(json!({"pins": ids, "anchored": 0}));
    }
    let body = match a.get("body").and_then(Value::as_u64) {
        Some(id) => s.bodies.iter().find(|b| u64::from(b.id) == id).ok_or_else(|| CommandError::new("not_found", format!("no body with id {id}")))?,
        None => s.bodies.first().ok_or_else(|| CommandError::new("not_found", "there are no bodies; use body.load_default or body.import"))?,
    }
    .clone();
    let positions = skin::posed_positions(&body);
    let topology = topology_hash(&body.triangles);
    let fixed = a.get("offset").and_then(Value::as_f64).map(|x| x as f32);
    let mut report = Vec::new();
    for id in &ids {
        let Some(pin) = s.garment.pins.iter().find(|p| p.id == *id).cloned() else { continue };
        let at = match pin.target {
            Some(t) => [t[0] as f32, t[1] as f32, t[2] as f32],
            None => {
                let index = s.garment.index_of(pin.panel).ok_or_else(|| CommandError::new("not_found", format!("pin {id} is on a missing panel")))?;
                let built = s.mesh.ensure(&s.garment.panels[index], false).built.map_err(|e| CommandError::new("invalid_geometry", e))?;
                let v = nearest_vertex(&built.mesh, pin.point).unwrap_or(0);
                super::current_positions(s, pin.panel)?.get(v).copied().unwrap_or([0.0; 3])
            }
        };
        let (triangle, bary, off) = bind(&positions, &body.triangles, at).ok_or_else(|| CommandError::new("invalid_geometry", "the body has no triangles to bind to"))?;
        let offset = fixed.unwrap_or(off).clamp(MIN_OFFSET, MAX_OFFSET);
        if let Some(p) = s.garment.pins.iter_mut().find(|p| p.id == *id) {
            p.anchor = Some(SkinAnchor { body: body.id, triangle, bary, normal_offset: offset, topology, point: at });
        }
        report.push(json!({"pin": id, "triangle": triangle, "offset": offset}));
    }
    let after = s.garment.pins.clone();
    s.record(Edit::Pins { label: "Bind Pins to Skin".into(), before, after });
    Ok(json!({"body": body.id, "anchored": report.len(), "pins": report}))
}

pub(crate) fn commands() -> Vec<Command> {
    vec![Command {
        id: "pin.anchor",
        mcp: "pin_anchor",
        group: Group::Sim,
        label: "Bind Pins to Skin",
        description: "Bind pins to the body's skin: each pin's present position is tied to the nearest skin triangle by barycentric weights and an offset along its normal, and the pin then follows that triangle as the body moves and is posed or animated (recordings move it every substep). The body's topology is stored with each binding; on a body with another mesh the pin binds again to the nearest triangle of its stored position and sim.state counts it as reanchored. clear removes the bindings.",
        keys: &[],
        hints: WRITE,
        schema,
        run: anchor,
    }]
}
