//! The form3d motion pack (the Microsoft Rocketbox clips, MIT, converted by formai-binaries) and form3d's
//! frg-motion: the clip index, a clip retargeted onto a body made from the body pack, and its poses in time as
//! formfabric body poses.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use ffb_body::BodyShape;
use frg_motion::{Clip, Entry, Index, NameMap, Options, Playback, Retargeted};
use frg_pose::Skeleton;
use serde::Deserialize;

use crate::pack::{packs_dir, STAMP};

const RECORD: &str = include_str!("../../../form3d-motion.json");

#[derive(Debug, Clone, Deserialize)]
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
    R.get_or_init(|| serde_json::from_str(RECORD).expect("native/form3d-motion.json is the pack record"))
}

pub fn top() -> String {
    format!("form3d-motion-{}", record().version)
}

pub fn folder() -> Option<PathBuf> {
    let dir = packs_dir()?.join(top());
    let stamp = std::fs::read_to_string(dir.join(STAMP)).ok()?;
    (stamp.trim() == record().sha256).then_some(dir)
}

fn missing() -> String {
    format!("the motion pack {} is not installed; download it in the Body drawer's Motion check (about {} MB) or with ./formfabric packs motion", top(), record().bytes >> 20)
}

fn read(file: &str) -> Result<Vec<u8>, String> {
    let path = folder().ok_or_else(missing)?.join(file);
    std::fs::read(&path).map_err(|e| format!("could not read {}: {e}", path.display()))
}

/// The pack's clip index, read once per session.
pub fn index() -> Result<Arc<Index>, String> {
    type Slot = Option<(PathBuf, Arc<Index>)>;
    static CACHE: OnceLock<Mutex<Slot>> = OnceLock::new();
    let dir = folder().ok_or_else(missing)?;
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    let mut slot = cache.lock().map_err(|_| "the motion index cache is poisoned".to_string())?;
    if let Some((_, i)) = slot.as_ref().filter(|(p, _)| *p == dir) {
        return Ok(i.clone());
    }
    let idx = Arc::new(Index::from_bytes(&read("index.f3midx")?)?);
    *slot = Some((dir, idx.clone()));
    Ok(idx)
}

pub fn entry(name: &str) -> Result<Entry, String> {
    let idx = index()?;
    let key = name.trim().replace('_', " ").to_lowercase();
    idx.entries
        .iter()
        .find(|e| e.name.to_lowercase() == key || e.name.replace(' ', "_").to_lowercase() == name.trim().to_lowercase())
        .cloned()
        .ok_or_else(|| format!("the motion pack has no clip {name}; motion.list shows them"))
}

fn map_file(map: &str) -> String {
    if map.ends_with(".f3map") {
        map.to_string()
    } else {
        format!("maps/{map}.f3map")
    }
}

/// A clip retargeted onto the body of `shape` by frg-motion (names through the clip's map and the base's built-in
/// map, root travel scaled by pelvis height, full-body IK and the stance pass on).
pub fn retargeted(shape: &BodyShape, e: &Entry) -> Result<(Skeleton, Retargeted), String> {
    let clip = Clip::from_bytes(&read(&e.path)?)?;
    let source = NameMap::from_bytes(&read(&map_file(&e.map))?)?;
    let skel = crate::posing::skeleton(shape)?;
    let target = NameMap::builtin(&skel.base).ok_or_else(|| format!("frg-motion has no name map for the {} base", skel.base))?;
    let r = frg_motion::retarget(&clip, &source, &skel, &target, &Options::default())?;
    Ok((skel, r))
}

/// The body pose (joint rotations relative to rest, as `Body.pose` holds them) and whole-body offset in
/// millimetres at `time` seconds into a retargeted clip.
pub fn pose_at(skel: &Skeleton, clip: &Clip, time: f32, in_place: bool) -> (BTreeMap<String, [f32; 4]>, [f32; 3]) {
    let p = clip.sample(time, Playback { wrap: false, in_place });
    let solved = frg_motion::solved(skel, &p);
    let pose = solved.body_pose(skel).rotations;
    let t = (solved.root + solved.placement) * 1000.0;
    (pose, t.to_array())
}

pub fn state() -> serde_json::Value {
    let r = record();
    let folder = folder();
    let clips = folder.as_ref().and_then(|_| index().ok()).map(|i| i.entries.len());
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
        "clips": clips,
        "notice": folder.map(|f| f.join("NOTICE.md").display().to_string()),
    })
}
