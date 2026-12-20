use ffb_pattern::EdgeAttach;
use serde_json::{json, Value};

use super::common::*;
use crate::{Command, CommandError, Group, Session, DESTROY, WRITE};

const MAX_OFFSET: f64 = 100.0;

fn add_schema() -> Value {
    obj(
        json!({
            "spans": spans("Outline spans whose mesh vertices hold to the body."),
            "body": panel_id("Body id as listed by body.list. Default the first body."),
            "offset": num("Distance kept off the skin along the skin's normal. Default 3.", 0.0, MAX_OFFSET, Some("mm"))
        }),
        &["spans"],
    )
}

fn add(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let spans = span_list(&s.garment, a, "spans")?;
    if spans.iter().any(|e| e.inner.is_some()) {
        return Err(bad("an edge attach follows outline spans only"));
    }
    let body = match id(a, "body") {
        Some(b) if s.bodies.iter().any(|x| x.id == b) => b,
        Some(b) => return Err(missing(format!("no body with id {b}"))),
        None => s.bodies.first().map(|b| b.id).ok_or_else(|| missing("there are no bodies; use body.load_default or body.import"))?,
    };
    let offset = number_or(a, "offset", 3.0);
    let before = s.garment.clone();
    let id = s.garment.edge_attach.iter().map(|x| x.id).max().unwrap_or(0) + 1;
    let attach = EdgeAttach { id, spans, body, offset };
    let out = serde_json::to_value(&attach).unwrap_or(Value::Null);
    s.garment.edge_attach.push(attach);
    record(s, "Attach Edge", before);
    Ok(out)
}

fn remove_schema() -> Value {
    obj(json!({"id": panel_id("Edge attach id."), "all": {"type": "boolean", "default": false, "description": "Remove every edge attach."}}), &[])
}

fn remove(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let all = flag(a, "all").unwrap_or(false);
    let target = id(a, "id");
    if !all && target.is_none() {
        return Err(bad("give id or all"));
    }
    if let Some(t) = target.filter(|t| !s.garment.edge_attach.iter().any(|x| x.id == *t)) {
        return Err(missing(format!("no edge attach with id {t}")));
    }
    let before = s.garment.clone();
    let count = s.garment.edge_attach.len();
    s.garment.edge_attach.retain(|x| !all && Some(x.id) != target);
    let removed = count - s.garment.edge_attach.len();
    if removed == 0 {
        return Ok(json!({"changed": false, "removed": 0}));
    }
    record(s, "Remove Edge Attach", before);
    Ok(json!({"changed": true, "removed": removed, "remaining": s.garment.edge_attach.len()}))
}

pub(super) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "sew.edge_attach_add",
            mcp: "sew_edge_attach_add",
            group: Group::Sew,
            label: "Attach Edge to Body",
            description: "Hold an edge to the body: every mesh vertex of the spans is pinned to the nearest point of the body's skin, bound to that skin triangle with an offset along its normal, so it follows the body as it moves and the joints turn (a strapless top's neckline, a waistband). The binding is made from where the cloth is when the simulation is built. Lists with sew.list.",
            keys: &[],
            hints: WRITE,
            schema: add_schema,
            run: add,
        },
        Command {
            id: "sew.edge_attach_remove",
            mcp: "sew_edge_attach_remove",
            group: Group::Sew,
            label: "Remove Edge Attach",
            description: "Remove one edge attach by id, or all of them.",
            keys: &[],
            hints: DESTROY,
            schema: remove_schema,
            run: remove,
        },
    ]
}
