use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use frg_body::{BodyModel, SliderTable};
use serde::{Deserialize, Serialize};

const RECORD: &str = include_str!("../../../form3d-bodies.json");
pub const PACKS_ENV: &str = "FFB_PACKS_DIR";
pub const DATA_ENV: &str = "FORMFABRIC_DATA_DIR";
pub const STAMP: &str = ".form3d-sha256";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub version: String,
    pub tag: String,
    pub asset: String,
    pub url: String,
    pub sha256: String,
    pub bytes: u64,
}

pub fn record() -> &'static Record {
    static R: OnceLock<Record> = OnceLock::new();
    R.get_or_init(|| serde_json::from_str(RECORD).expect("native/form3d-bodies.json is the pack record"))
}

pub fn top() -> String {
    format!("form3d-bodies-{}", record().version)
}

pub fn packs_dir() -> Option<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(dir) = env(PACKS_ENV) {
        return Some(dir);
    }
    if let Some(dir) = env(DATA_ENV) {
        return Some(dir.join("packs"));
    }
    env("HOME").or_else(|| env("USERPROFILE")).map(|h| h.join("Formfabric").join("packs"))
}

pub fn folder() -> Option<PathBuf> {
    let dir = packs_dir()?.join(top());
    let stamp = std::fs::read_to_string(dir.join(STAMP)).ok()?;
    (stamp.trim() == record().sha256).then_some(dir)
}

pub fn installed() -> bool {
    folder().is_some()
}

fn missing() -> String {
    format!("the body pack {} is not installed; download it in the Body drawer's Library (about {} MB) and try again", top(), record().bytes >> 20)
}

type Cache<T> = Mutex<Vec<(PathBuf, Arc<T>)>>;

fn cached<T>(cache: &'static OnceLock<Cache<T>>, file: &str, read: impl FnOnce(&[u8]) -> Result<T, String>) -> Result<Arc<T>, String> {
    let path = folder().ok_or_else(missing)?.join(file);
    let cache = cache.get_or_init(|| Mutex::new(Vec::new()));
    if let Some(hit) = cache.lock().map_err(|_| "the body pack cache is poisoned".to_string())?.iter().find(|(p, _)| *p == path) {
        return Ok(hit.1.clone());
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let value = Arc::new(read(&bytes)?);
    cache.lock().map_err(|_| "the body pack cache is poisoned".to_string())?.push((path, value.clone()));
    Ok(value)
}

pub fn model(name: &str) -> Result<Arc<BodyModel>, String> {
    static MODELS: OnceLock<Cache<BodyModel>> = OnceLock::new();
    if !MODEL_NAMES.contains(&name) {
        return Err(format!("the body pack has no model {name}; it has {}", MODEL_NAMES.join(", ")));
    }
    cached(&MODELS, &format!("bodies/{name}.f3body"), BodyModel::from_bytes)
}

pub fn sliders() -> Result<Arc<SliderTable>, String> {
    static TABLE: OnceLock<Cache<SliderTable>> = OnceLock::new();
    cached(&TABLE, "sliders.json", SliderTable::from_bytes)
}

pub const MODEL_NAMES: [&str; 3] = ["mpfb2", "mhr-lod1", "mhr-lod0"];

pub fn state() -> serde_json::Value {
    let r = record();
    let folder = folder();
    serde_json::json!({
        "installed": folder.is_some(),
        "folder": folder.as_ref().map(|f| f.display().to_string()),
        "packs_dir": packs_dir().map(|f| f.display().to_string()),
        "version": r.version,
        "tag": r.tag,
        "asset": r.asset,
        "url": r.url,
        "sha256": r.sha256,
        "bytes": r.bytes,
        "models": MODEL_NAMES,
        "notice": folder.map(|f| f.join("NOTICE.md").display().to_string()),
    })
}
