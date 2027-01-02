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
    /// The skeleton the pose was solved on and how far its joints turn.
    pub joints: Option<(Skeleton, Limits)>,
}

/// Stances of our own, each in place of form3d's of the same name: on our bodies its hands on hips meet behind the
/// back and its crossed arms lie inside the chest.
const OWN: &str = include_str!("stances.json");

pub fn library() -> Library {
    let mut all = Library::builtin();
    for stance in Library::from_json(OWN).unwrap_or_default().stances {
        all.add(stance);
    }
    all
}

/// A stance from this amount up has its hands laid on what they touch.
const WHOLE: f32 = 0.99;

/// The shoulder girdle takes part in every raise of the arm: past the first 30 degrees it turns one degree for
/// every two of the arm in its socket (Inman, Saunders and Abbott 1944). These rigs carry clavicle and shoulder
/// blade in one joint at the breastbone. All of it there would shrug the neck with the arm level, so the joint takes
/// half up to that height, where the blade does most by turning in place, and all of it above.
const SETTING_DEGREES: f32 = 30.0;
const LEVEL_DEGREES: f32 = 90.0;
const GIRDLE_SHARE: f32 = 1.0 / 3.0;

fn girdle(raised: f32) -> f32 {
    let low = raised.min(LEVEL_DEGREES) - SETTING_DEGREES;
    (0.5 * low.max(0.0) + (raised - LEVEL_DEGREES).max(0.0)) * GIRDLE_SHARE
}

/// The stances with each shoulder raised or lowered as its arm asks for, from how high the arm hangs at rest.
pub fn library_for(skel: &Skeleton) -> Library {
    let mut all = library();
    let rest = skel.world(&skel.rest_rotations(), Vec3::ZERO);
    for (left, tag) in [(true, "l"), (false, "r")] {
        let joint = |n: &str| skel.role(&format!("{n}_{tag}"));
        let (Some(upper), Some(lower)) = (joint("upperarm"), joint("lowerarm")) else { continue };
        let Some(hangs) = (rest[lower].p - rest[upper].p).try_normalize() else { continue };
        let at_rest = hangs.dot(Vec3::NEG_Y).clamp(-1.0, 1.0).acos().to_degrees();
        for s in &mut all.stances {
            let arm = s.values.side(left).arm;
            let wider = if s.widen { skel.abduction.arms } else { 0.0 };
            let raised = (arm.flex.to_radians().cos() * (arm.abduct + wider).to_radians().cos()).clamp(-1.0, 1.0).acos().to_degrees();
            let own = if left { &mut s.values.left } else { &mut s.values.right };
            own.clavicle[0] += girdle(raised) - girdle(at_rest);
        }
    }
    all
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
    let lib = library_for(&skel);
    let limits = Limits::builtin(&skel);
    let solved = state.solve(&skel, &lib, &limits)?;
    let pose = solved.body_pose(&skel).rotations;
    let t = (solved.root + solved.placement) * 1000.0;
    Ok(Stanced { pose, offset: t.to_array(), lowest: solved.ground == Ground::Lowest, state, joints: Some((skel, limits)) })
}

pub fn stance(name: &str, amount: f32, mirrored: bool) -> Result<StanceRef, String> {
    if library().get(name).is_none() {
        return Err(format!("no stance named {name}; the stances are {}", names().join(", ")));
    }
    Ok(StanceRef { name: name.to_string(), amount, offset: Default::default(), mirrored })
}

pub fn hip_drag(shape: &BodyShape, mut state: PoseState, by_mm: [f32; 3]) -> Result<Stanced, String> {
    let skel = skeleton(shape)?;
    let lib = library_for(&skel);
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

/// Lays the hands of a stance on what they touch, then turns the arms just enough that a garment fits between them
/// and the body, and no joint past its range.
fn place_arms(body: &mut ffb_body::Body, st: &Stanced) {
    let mut pose = std::mem::take(&mut body.pose);
    let offset = std::mem::take(&mut body.pose_offset);
    let hold = |name: &str, q: [f32; 4]| {
        let Some((skel, limits)) = &st.joints else { return q };
        let Some(j) = skel.joint(name) else { return q };
        let stood = st.pose.get(name).map_or(glam::Quat::IDENTITY, |q| glam::Quat::from_array(*q));
        limits.clamp(j, glam::Quat::from_array(q).normalize(), stood.normalize()).to_array()
    };
    let mut placed = Vec::new();
    if let Some(s) = st.state.stance.as_ref().filter(|s| s.amount >= WHOLE) {
        let arms: Vec<_> = ffb_body::ik::limbs(body).into_iter().filter(|l| !l.leg).collect();
        let moved = |j: usize| st.state.deltas.contains_key(&body.joints[j].name);
        let only = |side| arms.iter().any(|l| l.side == side && ![l.a, l.b, l.c].into_iter().any(moved));
        placed = crate::hands::finish(body, &mut pose, &s.name, s.mirrored, &only, &hold);
    }
    ffb_body::room::make(body, &mut pose, ffb_body::room::ROOM_MM, &hold, &placed);
    crate::hands::keep_wrists(body, &mut pose, &hold);
    body.pose = pose;
    body.pose_offset = offset;
}

pub fn apply(body: &mut ffb_body::Body, st: &Stanced) {
    body.pose = st.pose.clone();
    body.pose_offset = st.offset;
    place_arms(body, st);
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
