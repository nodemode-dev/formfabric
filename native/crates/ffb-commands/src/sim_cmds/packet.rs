use ffb_fabric::Physical;
use ffb_sim::Collider;
use serde_json::{json, Value};

use super::build::ensure;
use super::ops::state_json;
use super::runtime::{lock, publish};
use crate::{args, b64, Command, CommandError, Group, Session, FILE_OUT, WRITE};

const FORMAT: &str = "formfabric-cloth-packet";
const VERSION: u64 = 1;
const EXTENSION: &str = "json";
const MAX_BYTES: u64 = 512 * 1024 * 1024;

fn bad(message: impl Into<String>) -> CommandError {
    CommandError::new("bad_args", message)
}

fn export_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": {"type": "string", "x-ffb-path": "file", "description": "Absolute path of the .json packet to write."},
            "encoding": {"type": "string", "enum": ["json", "base64"], "default": "json", "description": "json writes positions as [x, y, z] lists; base64 writes them as little-endian float32, x y z per vertex, base64 encoded."}
        },
        "required": ["path"],
        "additionalProperties": false
    })
}

fn import_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": {"type": "string", "x-ffb-path": "file", "description": "Absolute path of a .json packet or result to read. Its positions (lists, a flat list, or base64 float32) must have one entry per cloth vertex of the current simulation."}
        },
        "required": ["path"],
        "additionalProperties": false
    })
}

fn physical_of(s: &Session, fabric: Option<u32>) -> Physical {
    let g = &s.garment;
    let wanted = fabric.or(g.default_fabric);
    wanted.and_then(|id| g.fabrics.iter().find(|f| f.id == id)).or_else(|| g.fabrics.first()).map_or_else(Physical::default, |f| f.physical.clone())
}

fn points(list: &[[f32; 3]], encoding: &str) -> Value {
    if encoding == "base64" {
        let bytes: Vec<u8> = list.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        json!(b64::encode(&bytes))
    } else {
        json!(list)
    }
}

fn export(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let path = args::file_path(a, "path", Some(EXTENSION))?;
    let encoding = a.get("encoding").and_then(Value::as_str).unwrap_or("json");
    ensure(s)?;
    let c = lock(&s.sim.core);
    let solid = c.solid.min(c.base.positions.len());
    let positions: Vec<[f32; 3]> = match c.stepper.as_ref() {
        Some(st) => st.positions()[..solid.min(st.positions().len())].to_vec(),
        None => c.base.positions[..solid].to_vec(),
    };
    let inside = |v: u32| (v as usize) < solid;
    let mut rows: Vec<[f32; 4]> = vec![ffb_fabric::units::to_row(&Physical::default()); solid];
    let mut panels = Vec::new();
    for sl in &c.slices {
        let panel = s.garment.panels.iter().find(|p| p.id == sl.id);
        let row = ffb_fabric::units::to_row(&physical_of(s, panel.and_then(|p| p.fabric)));
        for r in rows.iter_mut().skip(sl.start).take(sl.count) {
            *r = row;
        }
        panels.push(json!({"id": sl.id, "start": sl.start, "count": sl.count}));
    }
    let pins: Vec<Value> = c.pins.iter().filter(|p| inside(p.vertex)).map(|p| json!({"vertex": p.vertex, "target": p.target})).collect();
    let folds: Vec<Value> = c.base.folds.iter().filter(|f| f.edge.iter().chain(&f.opposite).all(|v| inside(*v))).map(|f| json!([f.edge[0], f.edge[1], f.opposite[0], f.opposite[1], super::seams::document_angle(f.angle), f.strength])).collect();
    let links: Vec<Value> = c.base.seams.iter().filter(|l| inside(l.a) && inside(l.b)).map(|l| json!([l.a, l.b, l.rest_length, l.stiffness])).collect();
    let bodies: Vec<Value> = c
        .colliders
        .iter()
        .filter_map(|col| match col {
            Collider::Mesh { positions, triangles } => Some(json!({"positions": points(positions, encoding), "triangles": triangles})),
            _ => None,
        })
        .collect();
    let packet = json!({
        "format": FORMAT,
        "version": VERSION,
        "engine": ffb_core::ENGINE_VERSION,
        "units": "mm",
        "encoding": encoding,
        "frame": c.frame,
        "time_step": c.params.time_step,
        "vertices": solid,
        "positions": points(&positions, encoding),
        "triangles": c.base.triangles.iter().filter(|t| t.iter().all(|v| inside(*v))).collect::<Vec<_>>(),
        "panels": panels,
        "pins": pins,
        "bodies": bodies,
        "fabric_fields": ffb_fabric::units::ROW_FIELDS,
        "fabric_rows": rows,
        "folds": folds,
        "links": links,
        "welds": c.welds,
    });
    drop(c);
    let text = serde_json::to_vec(&packet).map_err(|e| CommandError::new("save_failed", e.to_string()))?;
    args::write_atomic(&path, &text)?;
    Ok(json!({"path": path, "bytes": text.len(), "vertices": solid, "encoding": encoding}))
}

fn read_points(v: &Value) -> Result<Vec<[f32; 3]>, CommandError> {
    let fail = || bad("positions must be [x, y, z] lists, a flat list of numbers, or base64 float32");
    match v {
        Value::String(text) => {
            let bytes = b64::decode(text).map_err(|_| fail())?;
            if !bytes.len().is_multiple_of(12) {
                return Err(fail());
            }
            Ok(bytes.as_chunks::<12>().0.iter().map(|c| [0, 4, 8].map(|o| f32::from_le_bytes([c[o], c[o + 1], c[o + 2], c[o + 3]]))).collect())
        }
        Value::Array(items) if items.first().is_some_and(Value::is_array) => items
            .iter()
            .map(|p| {
                let l = p.as_array().filter(|l| l.len() == 3).ok_or_else(fail)?;
                let n: Vec<f32> = l.iter().filter_map(Value::as_f64).map(|x| x as f32).collect();
                if n.len() == 3 {
                    Ok([n[0], n[1], n[2]])
                } else {
                    Err(fail())
                }
            })
            .collect(),
        Value::Array(items) => {
            let n: Vec<f32> = items.iter().filter_map(Value::as_f64).map(|x| x as f32).collect();
            if n.len() != items.len() || !n.len().is_multiple_of(3) {
                return Err(fail());
            }
            Ok(n.as_chunks::<3>().0.to_vec())
        }
        _ => Err(fail()),
    }
}

fn import(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let path = args::file_path(a, "path", Some(EXTENSION))?;
    let size = std::fs::metadata(&path).map_err(|e| CommandError::new("not_found", format!("could not read {path}: {e}")))?.len();
    if size > MAX_BYTES {
        return Err(bad(format!("{path} is larger than {} MiB", MAX_BYTES / 1024 / 1024)));
    }
    let text = std::fs::read(&path).map_err(|e| CommandError::new("io", format!("could not read {path}: {e}")))?;
    let packet: Value = serde_json::from_slice(&text).map_err(|e| bad(format!("{path} is not JSON: {e}")))?;
    let list = read_points(packet.get("positions").ok_or_else(|| bad("the packet has no positions"))?)?;
    if list.iter().flatten().any(|v| !v.is_finite()) {
        return Err(bad("the packet holds positions that are not finite"));
    }
    ensure(s)?;
    let (snapshot, sink) = {
        let mut c = lock(&s.sim.core);
        let solid = c.solid;
        if list.len() != solid {
            return Err(CommandError::new("invalid_geometry", format!("the packet has {} positions and the simulation has {solid} cloth vertices; reset the same garment and export a packet to see its order", list.len())));
        }
        let Some(st) = c.stepper.as_mut() else { return Err(CommandError::new("invalid_geometry", "the simulation is not built")) };
        let mut full = st.positions().to_vec();
        full[..solid].copy_from_slice(&list);
        st.set_positions(&full);
        (c.snapshot(), c.sink.clone())
    };
    publish(&sink, &snapshot);
    let mut out = state_json(s);
    if let Some(map) = out.as_object_mut() {
        map.insert("imported".into(), json!({"path": path, "vertices": list.len()}));
    }
    Ok(out)
}

pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "sim.export_packet",
            mcp: "sim_export_packet",
            group: Group::Export,
            label: "Export Cloth Packet",
            description: "Write the simulation's cloth as a JSON packet for other solvers and for recordings: current positions (or the placed state before a step), triangles, the panel ranges, pins with targets, the body meshes, one fabric row per vertex (areal mass in g/m2, then bending, stretch as multiples of the default fabric, and damping 0 to 1), folds as [a, b, left, right, angle in degrees, strength], links as [a, b, rest length, stiffness] and the weld pairs. Millimetres, vertex order as sim.positions per panel.",
            keys: &[],
            hints: FILE_OUT,
            schema: export_schema,
            run: export,
        },
        Command {
            id: "sim.import_packet",
            mcp: "sim_import_packet",
            group: Group::Export,
            label: "Import Cloth Packet",
            description: "Read the positions of a cloth packet or solver result and set them as the simulation's current state, velocities zero, so a drape solved elsewhere can be inspected, settled further or applied with sim.apply. The count must match the current simulation's cloth vertices in sim.export_packet order.",
            keys: &[],
            hints: WRITE,
            schema: import_schema,
            run: import,
        },
    ]
}
