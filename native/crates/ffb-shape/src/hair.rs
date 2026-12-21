//! The hair check: a plain test groom of even length grown by form3d's frg-groom on the head of a body made from
//! the pack, moved by form3d's frg-hairsim into the body's pose (and an optional head shake) against the head and
//! one signed distance field made from the posed body, the garment and the colliding accessories. One way: the
//! hair collides with the garment, the garment does not feel the hair.

use ffb_body::{skin, Body};
use frg_body::Pose;
use frg_groom::{Field, Head, Recipe};
use frg_hairsim::{Colliders, HeadPose, Params, Shake, Sim, DT};
use glam::{Quat, Vec3};
use serde_json::json;

use crate::attach::Mesh;

const CELL: f32 = 0.008;
const RAMP_S: f32 = 0.3;
const INSIDE: f32 = -0.001;

pub struct Check {
    pub strands: Vec<Vec<[f32; 3]>>,
    pub guides: usize,
    pub stations: usize,
    pub inside: usize,
    pub steps: usize,
    pub worst_penetration_mm: f32,
    pub stretch: f32,
    pub tip_offset_mm: f32,
}

/// Grows the test groom (`length_mm` everywhere, `guides` guides), puts the head where the body's pose has it,
/// and runs the hair for `seconds` against `garment` and `extra` (millimetres, the body's world).
pub fn check(body: &Body, garment: Option<&Mesh>, extra: &[Mesh], length_mm: f32, guides: u32, seconds: f32, shake: bool) -> Result<Check, String> {
    let shape = body.shape.as_ref().ok_or_else(|| format!("{} is not made from the body pack", body.name))?;
    let s = crate::make::shaped(shape)?;
    let rest = crate::make::evaluate(&s, &Pose::default())?;
    let head = Head::from_body(&s.model, &rest)?;
    let low = rest.positions.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
    let o = head.origin - Vec3::new(0.0, low, 0.0);
    let l = length_mm / 1000.0;
    let recipe: Recipe = serde_json::from_value(json!({
        "name": "formfabric hair check", "guides": guides,
        "lengths": {"front": l, "top": l, "crown": l, "side": l, "back": l, "nape": l}, "seed": 7
    }))
    .map_err(|e| format!("the test groom does not read: {e}"))?;
    let groom = recipe.grow(&head)?;

    let hname = crate::attach::role_joint(body, "head", false)?;
    let h = body.joints.iter().position(|j| j.name == hname).ok_or_else(|| format!("the body has no joint {hname}"))?;
    let bind = skin::frames(&body.joints, None);
    let posed = skin::frames(&body.joints, Some(&body.pose));
    let r = (Quat::from_array(posed.rot[h]).normalize() * Quat::from_array(bind.rot[h]).normalize().inverse()).normalize();
    let t = (Vec3::from(posed.pos[h]) + Vec3::from(body.pose_offset)) / 1000.0 - o;
    let target = HeadPose::new(r, t);

    let to_sim = |p: &[f32; 3]| Vec3::from(*p) / 1000.0 - o;
    let mut positions: Vec<Vec3> = skin::posed_positions(body).iter().map(to_sim).collect();
    let mut triangles: Vec<[u32; 3]> = body.triangles.clone();
    for (pos, tri) in garment.into_iter().chain(extra.iter()) {
        let base = positions.len() as u32;
        positions.extend(pos.iter().map(to_sim));
        triangles.extend(tri.iter().map(|q| [q[0] + base, q[1] + base, q[2] + base]));
    }
    let lo = t - Vec3::new(0.35, l + 0.3, 0.35);
    let hi = t + Vec3::new(0.35, 0.2, 0.35);
    let reach = Vec3::splat(0.05);
    let near: Vec<[u32; 3]> = triangles.iter().filter(|q| q.iter().any(|v| positions[*v as usize].cmpge(lo - reach).all() && positions[*v as usize].cmple(hi + reach).all())).copied().collect();
    let field = Field::in_box(&positions, &near, CELL, lo, hi)?;
    let colliders = Colliders { head: Some(&head.field), body: Some(&field), capsules: &[] };

    let mut sim = Sim::new(&groom, Params::default());
    let steps = ((seconds / DT).round() as usize).max(1);
    let wobble = Shake::default();
    let (mut worst, mut stretch, mut tip) = (0.0f32, 0.0f32, 0.0f32);
    let mut pose = HeadPose::default();
    for k in 0..steps {
        let time = k as f32 * DT;
        let u = (time / RAMP_S).min(1.0);
        let ramped = HeadPose::new(Quat::IDENTITY.slerp(r, u), t * u);
        pose = if shake && time > RAMP_S { wobble.pose_at(&target, time - RAMP_S) } else { ramped };
        let rep = sim.step(pose, &colliders, Vec3::ZERO);
        worst = worst.max(rep.penetration);
        stretch = stretch.max(rep.stretch);
        tip = rep.tip_offset;
    }
    let world = sim.world(&pose);
    let mut inside = 0;
    let mut stations = 0;
    for strand in &world {
        for p in strand {
            let w = Vec3::from(*p);
            stations += 1;
            let in_body = field.contains(w) && field.distance(w) < INSIDE;
            let hp = pose.to_head(w);
            let in_head = head.field.contains(hp) && head.field.distance(hp) < INSIDE;
            if in_body || in_head {
                inside += 1;
            }
        }
    }
    let strands = world.into_iter().map(|s| s.into_iter().map(|p| ((Vec3::from(p) + o) * 1000.0).to_array()).collect()).collect();
    Ok(Check { strands, guides: groom.guides.len(), stations, inside, steps, worst_penetration_mm: worst * 1000.0, stretch, tip_offset_mm: tip * 1000.0 })
}
