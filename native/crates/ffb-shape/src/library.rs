//! The pose library (form3d-poses, adapted from Blender Studio's Ellie Pose Library, CC-BY): full-body and hand
//! poses by amount and mirrored, on top of whatever the body stood in before them, so an amount can be set again.

use std::sync::{Arc, OnceLock};

use ffb_body::{BodyShape, LibraryPose, LibraryPoses};
use frg_pose::{Category, Hands, Limits, PoseLibrary, PoseState, Skeleton};
use serde_json::{json, Value};

use crate::store::{self, Slot};

pub fn held() -> Result<Arc<PoseLibrary>, String> {
    static FILE: Slot<PoseLibrary> = OnceLock::new();
    store::cached(&FILE, "poses", "poses.json", PoseLibrary::from_bytes)
}

/// The library's poses with their category, and for a body whether it can take each.
pub fn list(skel: Option<&Skeleton>) -> Result<Value, String> {
    let lib = held()?;
    let rows: Vec<Value> = lib
        .poses
        .iter()
        .map(|p| {
            let body = matches!(p.category, Category::Full | Category::Hands);
            json!({"id": p.id, "name": p.name, "category": p.category.as_str(), "tags": p.tags, "available": skel.map(|s| body && lib.supports(s, &p.id))})
        })
        .collect();
    Ok(json!({"poses": rows, "credit": lib.credit.line, "licence_url": lib.credit.licence_url}))
}

fn hands(side: &str) -> Hands {
    match side {
        "left" => Hands::Left,
        "right" => Hands::Right,
        _ => Hands::Both,
    }
}

/// The state the recorded poses give, from the state before them.
pub fn state(skel: &Skeleton, limits: &Limits, layers: &LibraryPoses) -> Result<PoseState, String> {
    let lib = held()?;
    let stances = crate::posing::library_for(skel);
    let mut state = match &layers.before {
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| format!("the stance before the pose does not read: {e}"))?,
        None => PoseState::default(),
    };
    if let Some(p) = &layers.full {
        state = lib.full(skel, &stances, limits, &state, &p.id, p.amount, p.mirrored)?;
    }
    if let Some(p) = &layers.hands {
        state = lib.hand(skel, &stances, limits, &state, &p.id, hands(&p.side), p.amount)?;
    }
    Ok(state)
}

/// The shape record with a library pose set (an amount of 0 takes it off), and the pose it solves to.
pub fn set(shape: &BodyShape, pose: LibraryPose) -> Result<(BodyShape, crate::posing::Stanced), String> {
    let lib = held()?;
    let row = lib.get(&pose.id).ok_or_else(|| format!("the pose library has no pose {}; body.library_poses lists them", pose.id))?;
    let skel = crate::posing::skeleton(shape)?;
    if !matches!(row.category, Category::Full | Category::Hands) {
        return Err(format!("{} is a face pose; bodies here have no expressions, so only full and hand poses apply", row.name));
    }
    if !lib.supports(&skel, &pose.id) {
        return Err(format!("{} has no rotations for this body", row.name));
    }
    let mut layers = shape.library.clone().unwrap_or_else(|| LibraryPoses { before: shape.stance.clone(), ..LibraryPoses::default() });
    let slot = if row.category == Category::Full { &mut layers.full } else { &mut layers.hands };
    *slot = (pose.amount > 0.0).then_some(pose);
    let state = state(&skel, &Limits::builtin(&skel), &layers)?;
    let gone = layers.full.is_none() && layers.hands.is_none();
    let mut next = BodyShape { library: (!gone).then_some(layers.clone()), ..shape.clone() };
    next.stance = if gone { layers.before } else { Some(json!(state)) };
    let st = crate::posing::solve(&next, state)?;
    Ok((next, st))
}
