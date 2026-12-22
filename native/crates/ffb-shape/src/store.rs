//! The other form3d data packs a body can use: Blender Studio's base meshes, Ellie, the hair styles, the pose
//! library and Google's GNM head. Each is a pinned record in `native/`, unpacked by the service into the same
//! folder as the body pack when the person asks for it, and read only while its stamp matches the record.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use serde_json::{json, Value};

use crate::pack::{packs_dir, Record, STAMP};

pub const NAMES: [&str; 5] = ["basemeshes", "ellie", "groom", "poses", "gnm"];

pub fn record(name: &str) -> Option<&'static Record> {
    static R: OnceLock<Vec<Record>> = OnceLock::new();
    let all = R.get_or_init(|| {
        [
            include_str!("../../../form3d-basemeshes.json"),
            include_str!("../../../form3d-ellie.json"),
            include_str!("../../../form3d-groom.json"),
            include_str!("../../../form3d-poses.json"),
            include_str!("../../../form3d-gnm.json"),
        ]
        .into_iter()
        .map(|text| serde_json::from_str(text).expect("native/form3d-<pack>.json is a pack record"))
        .collect()
    });
    NAMES.iter().position(|n| *n == name).map(|i| &all[i])
}

pub fn title(name: &str) -> &'static str {
    match name {
        "basemeshes" => "Blender base meshes",
        "ellie" => "Ellie",
        "groom" => "hair styles",
        "poses" => "pose library",
        "gnm" => "GNM head",
        _ => "pack",
    }
}

pub fn top(name: &str) -> String {
    format!("form3d-{name}-{}", record(name).map_or("", |r| &r.version))
}

pub fn folder(name: &str) -> Option<PathBuf> {
    let dir = packs_dir()?.join(top(name));
    let stamp = std::fs::read_to_string(dir.join(STAMP)).ok()?;
    (stamp.trim() == record(name)?.sha256).then_some(dir)
}

pub fn installed(name: &str) -> bool {
    folder(name).is_some()
}

fn missing(name: &str) -> String {
    let mb = record(name).map_or(0, |r| r.bytes >> 20).max(1);
    format!("the {} pack ({}) is not installed; download it in the Body drawer (about {mb} MB) or with ./formfabric packs {name}", title(name), top(name))
}

pub fn read(name: &str, file: &str) -> Result<Vec<u8>, String> {
    let path = folder(name).ok_or_else(|| missing(name))?.join(file);
    std::fs::read(&path).map_err(|e| format!("could not read {}: {e}", path.display()))
}

pub type Slot<T> = OnceLock<Mutex<Vec<(PathBuf, Arc<T>)>>>;

/// A file of a pack read and parsed once per session, for as long as the pack stays installed.
pub fn cached<T>(slot: &'static Slot<T>, name: &str, file: &str, parse: impl FnOnce(&[u8]) -> Result<T, String>) -> Result<Arc<T>, String> {
    let path = folder(name).ok_or_else(|| missing(name))?.join(file);
    let cache = slot.get_or_init(|| Mutex::new(Vec::new()));
    let locked = || cache.lock().map_err(|_| "a pack cache is poisoned".to_string());
    if let Some(hit) = locked()?.iter().find(|(p, _)| *p == path) {
        return Ok(hit.1.clone());
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let value = Arc::new(parse(&bytes)?);
    locked()?.push((path, value.clone()));
    Ok(value)
}

pub fn state(name: &str) -> Option<Value> {
    let r = record(name)?;
    let folder = folder(name);
    Some(json!({
        "pack": name,
        "title": title(name),
        "installed": folder.is_some(),
        "folder": folder.as_ref().map(|f| f.display().to_string()),
        "packs_dir": packs_dir().map(|f| f.display().to_string()),
        "version": r.version,
        "tag": r.tag,
        "asset": r.asset,
        "url": r.url,
        "sha256": r.sha256,
        "bytes": r.bytes,
        "notice": folder.map(|f| f.join("NOTICE.md").display().to_string()),
    }))
}
