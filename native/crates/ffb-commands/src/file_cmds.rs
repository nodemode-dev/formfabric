use serde_json::{json, Value};

use crate::{args, no_args, Command, CommandError, Group, Session, DESTROY, FILE_OUT};

pub fn save_data(session: &Session) -> Result<Vec<u8>, CommandError> {
    ffb_io::save_with_bodies(&session.garment, &session.bodies, &session.unknown, ffb_core::ENGINE_VERSION).map_err(|e| CommandError::new("save_failed", e))
}

pub fn open_data(session: &mut Session, bytes: Vec<u8>) -> Result<Value, CommandError> {
    let mut project = ffb_io::open(bytes).map_err(|e| CommandError::new("open_failed", e))?;
    ffb_pattern::sew::prune(&mut project.garment);
    ffb_pattern::trim::prune(&mut project.garment);
    ffb_pattern::grade::adopt(&mut project.garment);
    crate::sim_cmds::keep_saved_folds(&mut project.garment, &project.app_version);
    let earlier_folds = crate::sim_cmds::earlier_folds(&project.garment);
    let panels = project.garment.panels.len();
    session.reset(project.garment);
    session.unknown = project.unknown;
    let bodies = project.bodies.len();
    session.bodies = project.bodies;
    let from_pack = crate::body_cmds::from_pack(session);
    Ok(json!({"panels": panels, "bodies": bodies, "bodies_from_pack": from_pack, "units": session.garment.units.name(), "earlier_folds": earlier_folds}))
}

fn path_schema() -> Value {
    json!({
        "type": "object",
        "properties": {"path": {"type": "string", "x-ffb-path": "file", "description": "File path of the .ffbrc project."}},
        "required": ["path"],
        "additionalProperties": false
    })
}

fn new(s: &mut Session, _: &Value) -> Result<Value, CommandError> {
    s.reset(crate::fabric_cmds::new_garment());
    s.bodies.clear();
    Ok(json!({"panels": 0, "units": s.garment.units.name()}))
}

fn save(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let path = args::file_path(a, "path", Some(ffb_io::EXTENSION))?;
    let bytes = save_data(s)?;
    args::write_atomic(&path, &bytes)?;
    s.path = Some(path.clone());
    Ok(json!({"path": path, "bytes": bytes.len()}))
}

fn open(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let path = args::file_path(a, "path", None)?;
    let bytes = std::fs::read(&path).map_err(|e| CommandError::new(if e.kind() == std::io::ErrorKind::NotFound { "not_found" } else { "io" }, format!("could not read {path}: {e}")))?;
    let mut out = open_data(s, bytes)?;
    s.path = Some(path.clone());
    out["path"] = json!(path);
    Ok(out)
}

pub(crate) fn commands() -> Vec<Command> {
    vec![
        Command {
            id: "file.new",
            mcp: "file_new",
            group: Group::File,
            label: "New Project",
            description: "Discard the current garment and history and start an empty project in millimetres. Unsaved work is lost.",
            keys: &["Mod+N"],
            hints: DESTROY,
            schema: no_args,
            run: new,
        },
        Command {
            id: "file.save",
            mcp: "file_save",
            group: Group::File,
            label: "Save Project",
            description: "Write the garment to a .ffbrc project file (a zip with manifest.json and garment.json). Entries of an opened project this engine does not know are kept.",
            keys: &["Mod+S"],
            hints: FILE_OUT,
            schema: path_schema,
            run: save,
        },
        Command {
            id: "file.open",
            mcp: "file_open",
            group: Group::File,
            label: "Open Project",
            description: "Replace the current garment with the one in a .ffbrc project file and clear the history. Unsaved work is lost. With the form3d body pack installed, a library body the project carries as its bundled file (MPFB2 Female or Male, not made from the pack) is replaced by the pack's body of the same name, so the shape, stance, tissue and accessory commands work on it; bodies_from_pack lists their ids. Folds of a project saved before 0.68.0 keep bending as they did then; earlier_folds counts them and fold_as_drawn turns them over to their angles.",
            keys: &["Mod+O"],
            hints: DESTROY,
            schema: path_schema,
            run: open,
        },
    ]
}
