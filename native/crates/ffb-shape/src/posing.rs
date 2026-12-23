use std::collections::BTreeMap;

use ffb_body::BodyShape;
pub use frg_pose::PoseState;
use frg_pose::{Abduction, Ground, Library, Limits, Skeleton, StanceRef};
use glam::Vec3;

use crate::make::shaped;

pub struct Stanced {
    pub pose: BTreeMap<String, [f32; 4]>,
    pub offset: [f32; 3],
    pub lowest: bool,
    pub state: PoseState,
}

pub fn library() -> Library {
    Library::builtin()
}

pub fn names() -> Vec<String> {
    library().names().into_iter().map(str::to_string).collect()
}

pub fn state_of(shape: &BodyShape) -> Result<PoseState, String> {
    match &shape.stance {
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| format!("the stored stance does not read: {e}")),
        None => Ok(PoseState::default()),
    }
}

pub fn skeleton(shape: &BodyShape) -> Result<Skeleton, String> {
    if crate::blender::is(&shape.model) {
        return Ok(crate::blender::based(&shape.model)?.skeleton.clone());
    }
    let s = shaped(shape)?;
    let mut skel = Skeleton::from_body(&s.model, &s.body.shape, &s.body.options())?;
    skel.abduction = Abduction::from(s.body.abduction);
    Ok(skel)
}

pub fn solve(shape: &BodyShape, state: PoseState) -> Result<Stanced, String> {
    let skel = skeleton(shape)?;
    let lib = library();
    let limits = Limits::builtin(&skel);
    let solved = state.solve(&skel, &lib, &limits)?;
    let pose = solved.body_pose(&skel).rotations;
    let t = (solved.root + solved.placement) * 1000.0;
    Ok(Stanced { pose, offset: t.to_array(), lowest: solved.ground == Ground::Lowest, state })
}

pub fn stance(name: &str, amount: f32, mirrored: bool) -> Result<StanceRef, String> {
    if library().get(name).is_none() {
        return Err(format!("no stance named {name}; the stances are {}", names().join(", ")));
    }
    Ok(StanceRef { name: name.to_string(), amount, offset: Default::default(), mirrored })
}

pub fn hip_drag(shape: &BodyShape, mut state: PoseState, by_mm: [f32; 3]) -> Result<Stanced, String> {
    let skel = skeleton(shape)?;
    let lib = library();
    let limits = Limits::builtin(&skel);
    state.drag_hips(&skel, &lib, &limits, Vec3::from(by_mm) / 1000.0)?;
    solve(shape, state)
}

pub fn ground(body: &mut ffb_body::Body) {
    let low = ffb_body::skin::posed_positions(body).iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
    if low.is_finite() {
        body.pose_offset[1] -= low;
    }
}

pub fn apply(body: &mut ffb_body::Body, st: &Stanced) {
    body.pose = st.pose.clone();
    body.pose_offset = st.offset;
    if st.lowest {
        ground(body);
    }
}

pub fn deltas_from(pose: &BTreeMap<String, [f32; 4]>) -> BTreeMap<String, [f32; 3]> {
    pose.iter()
        .filter_map(|(k, q)| {
            let q = glam::Quat::from_array(*q).normalize();
            (q.w.abs() < 1.0 - 1e-8).then(|| (k.clone(), frg_pose::to_degrees(q)))
        })
        .collect()
}
