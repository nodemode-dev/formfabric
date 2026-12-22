use ffb_body::{math, measure, skin};
use serde_json::{json, Value};

use super::ops::{id_schema, pick, summary};
use crate::{Command, CommandError, Group, Session, READ};

fn list(s: &mut Session, _: &Value) -> Result<Value, CommandError> {
    let bodies: Vec<Value> = s.bodies.iter().map(summary).collect();
    let files = super::library::entries();
    let mut library: Vec<Value> = Vec::new();
    for p in &ffb_shape::LIBRARY {
        let file = files.iter().find(|e| e.name == p.name);
        let packed = ffb_shape::available(p.model);
        if packed || file.is_some() {
            library.push(json!({
                "name": p.name, "license": file.map_or_else(|| Some(ffb_shape::make::licence(p.model).to_string()), |e| e.license.clone()), "path": file.map(|e| e.path.to_string_lossy()),
                "built_in": false, "source": if packed { "pack" } else { "file" }, "model": p.model, "sliders": ffb_shape::has_sliders(p.model),
            }));
        }
    }
    library.extend(files.iter().filter(|e| ffb_shape::preset(&e.name).is_none()).map(|e| json!({"name": e.name, "license": e.license, "path": e.path.to_string_lossy(), "built_in": false, "source": "file"})));
    Ok(json!({"bodies": bodies, "library": library, "poses": ffb_body::pose::NAMES, "pack": ffb_shape::pack::state()}))
}

fn pack(_: &mut Session, a: &Value) -> Result<Value, CommandError> {
    if let Some(name) = a.get("pack").and_then(Value::as_str).filter(|n| *n != "bodies") {
        return ffb_shape::store::state(name).ok_or_else(|| crate::CommandError::new("not_found", format!("there is no pack {name}; the packs are bodies, {}", ffb_shape::store::NAMES.join(", "))));
    }
    let mut out = ffb_shape::pack::state();
    out["library"] = json!(ffb_shape::LIBRARY.iter().map(|p| json!({"name": p.name, "model": p.model, "sliders": p.sliders.iter().map(|(k, v)| (k.to_string(), json!(v))).collect::<serde_json::Map<String, Value>>()})).collect::<Vec<Value>>());
    out["how"] = json!("The pack is downloaded only when the user asks, from the Body drawer's Library in the window or with ./formfabric packs bodies, and checked against the SHA-256 in the record; until then the library bodies load from their bundled files.");
    Ok(out)
}

fn measure_cmd(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let body = &mut s.bodies[i];
    body.measurements = measure::measure(body);
    Ok(json!({"id": body.id, "name": body.name, "unit": "mm", "measurements": body.measurements}))
}

fn joints(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let body = &s.bodies[i];
    let bind = skin::bind_frames(body);
    let posed = skin::frames(&body.joints, Some(&body.pose));
    let list: Vec<Value> = body
        .joints
        .iter()
        .enumerate()
        .map(|(k, j)| {
            let q = body.pose.get(&j.name).map(|q| math::qnorm(*q)).unwrap_or(math::IDENTITY);
            json!({"index": k, "name": j.name, "parent": j.parent, "rest": j.rest, "position": bind.pos[k], "posed_position": posed.pos[k], "pose": q})
        })
        .collect();
    let handles: Vec<Value> = ffb_body::ik::handles(body).into_iter().map(|(h, k)| json!({"handle": h, "joint": body.joints[k].name, "index": k, "posed_position": posed.pos[k]})).collect();
    Ok(json!({"id": body.id, "count": list.len(), "joints": list, "handles": handles}))
}

fn colors(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let i = pick(s, a)?;
    let body = &s.bodies[i];
    let n = body.positions.len();
    let own = body.colors.len() == n && n > 0;
    let extra = crate::attach_cmds::extra_colors(body);
    if extra.is_empty() {
        let rgb = own.then(|| crate::b64::encode(&body.colors.iter().flatten().copied().collect::<Vec<u8>>()));
        return Ok(json!({"id": body.id, "vertex_count": n, "colors": rgb}));
    }
    let mut skin: Vec<[u8; 3]> = if own { body.colors.clone() } else { vec![crate::attach_cmds::SKIN_RGB; n] };
    ffb_shape::look::shade(body, &mut skin);
    let all: Vec<u8> = skin.iter().chain(&extra).flatten().copied().collect();
    Ok(json!({"id": body.id, "vertex_count": n + extra.len(), "colors": crate::b64::encode(&all)}))
}

pub(super) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "body.colors",
            mcp: "body_colors",
            group: Group::Body,
            label: "Body Colours",
            description: "The body's own surface colour per vertex, as imported from its file's materials and base colour textures: base64 of 3 bytes (sRGB red, green, blue) per vertex in the stream's vertex order, or null when the file had none. When the body wears accessories or shows a hair check, the stream carries their vertices after the skin's, and the colours cover them too (each accessory and the hair in its own colour, the skin in its own or a plain skin colour), with vertex_count the whole stream's.",
            keys: &[],
            hints: READ,
            schema: id_schema,
            run: colors,
        },
        Command {
            id: "body.list",
            mcp: "body_list",
            group: Group::Body,
            label: "Bodies",
            description: "List the bodies in the project and the body library (the files under assets/bodies), and the named poses.",
            keys: &[],
            hints: READ,
            schema: crate::no_args,
            run: list,
        },
        Command {
            id: "body.pack",
            mcp: "body_pack",
            group: Group::Body,
            label: "Body Pack",
            description: "The form3d body pack: whether it is installed, where, its version, archive, address, size and SHA-256, and the library bodies it evaluates. When it is installed, MPFB2 Female and MPFB2 Male are evaluated from its MPFB2 base and shape values instead of the bundled files, and MHR Female and MHR Male join the library on its MHR base. With pack, the same for another data pack: basemeshes (Blender Studio's realistic and stylized bodies, CC0, at one size and without sliders), groom (hair, brows and lashes) or poses (the pose library). Packs are downloaded only when the user asks (the Body drawer's Library, or ./formfabric packs <name>).",
            keys: &[],
            hints: READ,
            schema: || json!({"type": "object", "properties": {"pack": {"type": "string", "enum": ["bodies", "basemeshes", "groom", "poses"], "default": "bodies"}}, "required": [], "additionalProperties": false}),
            run: pack,
        },
        Command {
            id: "body.measure",
            mcp: "body_measure",
            group: Group::Body,
            label: "Measure Body",
            description: "Standard measurements in millimetres computed from the posed mesh: height, chest (also bust), waist, hip (widest girth below the waist), inseam, shoulder width and arm length. Girths are convex hull perimeters of horizontal slices.",
            keys: &[],
            hints: READ,
            schema: id_schema,
            run: measure_cmd,
        },
        Command {
            id: "body.joints",
            mcp: "body_joints",
            group: Group::Body,
            label: "Skeleton",
            description: "The skeleton of a body: each joint with parent, local rest offset, rest and posed world positions and its pose rotation as a quaternion [x, y, z, w], plus the reach handles body.pose accepts (hands, feet and head) with their posed positions.",
            keys: &[],
            hints: READ,
            schema: id_schema,
            run: joints,
        },
    ]
}
