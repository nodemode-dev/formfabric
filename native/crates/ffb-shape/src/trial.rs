//! The poses a garment has to hold in before it is offered: the library's five full poses at half and full amount,
//! each also mirrored, form3d's range-of-motion clip and a walk, every fourth frame.

use ffb_body::{Body, LibraryPose};
use frg_pose::Category;
use glam::{Mat4, Vec3};

use crate::garment::{self, Found, Garment, Posed, Wearer};

const EVERY: f32 = 4.0 / 30.0;
/// How far apart two sides of a sewn seam may still hang (mm), how often the cloth is pressed, the shortest edge kept
/// (mm), and the largest clearance the fit may give a point (mm).
const SEAM: f32 = 15.0;
const PRESS: usize = 20;
const NEEDLE: f32 = 3.5;
const MOST: f32 = 16.0;
pub const WALKS: [&str; 2] = ["f_walk_neutral", "m_walk_neutral"];

pub fn full_poses(w: &Wearer, body: &Body) -> Result<Vec<Posed>, String> {
    let shape = body.shape.as_ref().ok_or("this body is not made from a pack")?;
    let lib = crate::library::held()?;
    let mut out = Vec::new();
    for p in lib.list(Some(Category::Full)) {
        for amount in [0.5, 1.0] {
            for mirrored in [false, true] {
                let (_, st) = crate::library::set(shape, LibraryPose { id: p.id.clone(), amount, mirrored, side: "both".into() })?;
                out.push(w.pose(body, &format!("{} {:.0}%{}", p.name, amount * 100.0, if mirrored { " mirrored" } else { "" }), &st.pose, st.offset));
            }
        }
    }
    Ok(out)
}

pub fn walk(w: &Wearer, body: &Body, clip: &str) -> Result<Vec<Posed>, String> {
    let shape = body.shape.as_ref().ok_or("this body is not made from a pack")?;
    let (skel, r) = crate::motion::retargeted(shape, &crate::motion::entry(clip)?)?;
    let count = (r.clip.duration() / EVERY).ceil() as usize;
    Ok((0..=count)
        .map(|k| {
            let t = (k as f32 * EVERY).min(r.clip.duration());
            let (pose, offset) = crate::motion::pose_at(&skel, &r.clip, t, true);
            w.pose(body, &format!("{clip} {t:.2}s"), &pose, offset)
        })
        .collect())
}

/// Every pose a garment has to hold in on this body.
pub fn all(w: &Wearer, body: &Body) -> Result<Vec<Posed>, String> {
    let mut poses = full_poses(w, body)?;
    poses.extend(range_of_motion(w, body)?);
    poses.extend(walk(w, body, WALKS[usize::from(!body.name.to_lowercase().contains("female"))])?);
    Ok(poses)
}

/// Draped cloth (panels as the simulation holds them, mm, on the standing body) made into a garment that holds: its
/// seams closed, refined once, pressed, thickened, weighted, and fitted through every pose.
pub fn hold(body: &Body, cloth: &crate::attach::Mesh, thickness_mm: f32, clearance_mm: f32, rounds: usize) -> Result<(Garment, Found), String> {
    let w = Wearer::new(body);
    let (p, t) = garment::zip(&cloth.0, &cloth.1, SEAM);
    let (mut p, mut t) = garment::refine(&p, &t);
    garment::iron(&mut p, &t, PRESS);
    garment::tidy(&mut p, &mut t, NEEDLE);
    let mut g = garment::from_cloth(&w, &p, &t, thickness_mm, clearance_mm, garment::SMOOTH)?;
    let poses = all(&w, body)?;
    let mut last = Found::default();
    let done = g.fit(&w, &poses, rounds, MOST, |_, f, _| last = f.clone());
    if !done {
        last = g.check(&w, &poses);
    }
    Ok((g, last))
}

/// The rigged document a base's own skeleton comes from, and how far this app's body stands above it (metres).
fn document(body: &Body) -> Result<(frg_core::Document, f32), String> {
    let shape = body.shape.as_ref().ok_or("this body is not made from a pack")?;
    if crate::blender::is(&shape.model) {
        let b = crate::blender::based(&shape.model)?;
        return Ok((b.document.clone(), b.raised));
    }
    let s = crate::shaped(shape)?;
    Ok((s.model.rigged(&s.body.shape, &s.body.options())?, 0.0))
}

pub fn raised(body: &Body) -> f32 {
    document(body).map_or(0.0, |d| d.1)
}

pub fn range_of_motion(w: &Wearer, body: &Body) -> Result<Vec<Posed>, String> {
    let (doc, up) = document(body)?;
    let clip = frg_anim::range_of_motion(&doc)?;
    let joints = &doc.skeleton.as_ref().ok_or("the body has no skeleton")?.joints;
    let node: Vec<usize> = body.joints.iter().map(|j| joints.iter().find(|x| x.name == j.name).map(|x| x.node).ok_or_else(|| format!("no joint {} in the rig", j.name))).collect::<Result<_, _>>()?;
    let rest = frg_anim::world_at(&doc, None, 0.0)?;
    let (lift, drop) = (Mat4::from_translation(Vec3::Y * up), Mat4::from_translation(Vec3::NEG_Y * up));
    let mut times: Vec<f32> = (0..=(clip.duration / EVERY) as usize).map(|k| k as f32 * EVERY).collect();
    times.extend((0..).map(|k| 0.75 * k as f32).take_while(|t| *t <= clip.duration));
    times.sort_by(f32::total_cmp);
    times.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    let _ = w;
    times
        .into_iter()
        .map(|t| {
            let at = frg_anim::world_at(&doc, Some(&clip), t)?;
            Ok(Posed { name: format!("range of motion {t:.2}s"), skin: node.iter().map(|n| lift * at[*n] * rest[*n].inverse() * drop).collect() })
        })
        .collect()
}
