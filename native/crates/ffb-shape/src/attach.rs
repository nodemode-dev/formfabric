//! Accessories through form3d's frg-attach: formfabric's own procedural shapes (bracelet, necklace, belt, hat,
//! glasses), fitted to the body where they are put on, bound to a joint or a surface point, and placed again on
//! every pose and shape. Millimetres throughout, in the body's world.

use std::f32::consts::TAU;

use ffb_body::{skin, Accessory, Body};
use frg_attach::{Attachment, Context};
use glam::{Mat3, Mat4, Quat, Vec3};

pub const KINDS: [&str; 5] = ["bracelet", "necklace", "belt", "hat", "glasses"];

pub type Mesh = (Vec<[f32; 3]>, Vec<[u32; 3]>);

/// The posed body as frg-attach reads it: joint names and world matrices, the surface (with its soft tissue)
/// and its normals.
pub struct Posed {
    pub names: Vec<String>,
    pub joints: Vec<Mat4>,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl Posed {
    pub fn of(body: &Body) -> Posed {
        let frames = skin::frames(&body.joints, Some(&body.pose));
        let off = Vec3::from(body.pose_offset);
        let joints = frames.pos.iter().zip(&frames.rot).map(|(p, r)| Mat4::from_rotation_translation(Quat::from_array(*r).normalize(), Vec3::from(*p) + off)).collect();
        let positions = skin::posed_positions(body);
        let normals = skin::posed_normals(body, &positions);
        Posed { names: body.joints.iter().map(|j| j.name.clone()).collect(), joints, positions, normals, indices: body.triangles.iter().flatten().copied().collect() }
    }

    pub fn ctx(&self) -> Context<'_> {
        Context { joint_names: &self.names, joints: &self.joints, positions: &self.positions, normals: Some(&self.normals), indices: &self.indices }
    }

    fn joint(&self, name: &str) -> Result<Vec3, String> {
        let j = self.names.iter().position(|n| n == name).ok_or_else(|| format!("the body has no joint {name}"))?;
        Ok(self.joints[j].w_axis.truncate())
    }
}

/// The body's joint for a frg-body role (hand_l, lowerarm_l, neck, head, pelvis, spine), from the pack model the
/// body was made from.
pub fn role_joint(body: &Body, role: &str, last: bool) -> Result<String, String> {
    let shape = body.shape.as_ref().ok_or_else(|| format!("{} is not made from the body pack", body.name))?;
    if crate::blender::is(&shape.model) {
        let based = crate::blender::based(&shape.model)?;
        let ids = based.skeleton.role_all(role);
        let j = if last { ids.last() } else { ids.first() }.ok_or_else(|| format!("the {} model has no {role} joint", shape.model))?;
        return Ok(based.skeleton.names[*j].clone());
    }
    let model = crate::pack::model(&shape.model)?;
    let ids = model.role(role).ok_or_else(|| format!("the {} model has no {role} joint", shape.model))?;
    let j = if last { ids.last() } else { ids.first() }.copied().ok_or_else(|| format!("the {} model has no {role} joint", shape.model))?;
    Ok(model.joints[j].clone())
}

fn frame(up: Vec3, forward: Vec3) -> Quat {
    let y = up.normalize_or(Vec3::Y);
    let z = (forward - y * y.dot(forward)).normalize_or(if y.z.abs() < 0.9 { Vec3::Z } else { Vec3::X });
    let x = y.cross(z);
    Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize()
}

/// The radius of the body around `axis` through `centre`, within `slab` mm along it and `reach` mm from it.
fn girth(p: &Posed, centre: Vec3, axis: Vec3, slab: f32, reach: f32) -> Option<f32> {
    let mut r: Vec<f32> = p
        .positions
        .iter()
        .filter_map(|q| {
            let d = Vec3::from(*q) - centre;
            let along = d.dot(axis);
            let radial = (d - axis * along).length();
            (along.abs() <= slab && radial <= reach).then_some(radial)
        })
        .collect();
    if r.len() < 6 {
        return None;
    }
    r.sort_by(|a, b| a.total_cmp(b));
    Some(r[(r.len() * 19) / 20])
}

pub const SEGMENTS: usize = 48;

/// The outline of the part a ring goes round, in the ring's own frame: for each of its segments (angle round the
/// frame's y from x towards z) the distance from the axis to the nearest surface within `slab` mm along it, so
/// arms and hands further out in the same direction are not counted.
fn outline(p: &Posed, centre: Vec3, rot: Quat, slab: f32, reach: f32) -> Option<Vec<f32>> {
    let (x, axis, z) = (rot * Vec3::X, rot * Vec3::Y, rot * Vec3::Z);
    let mut near: Vec<Vec<f32>> = vec![Vec::new(); SEGMENTS];
    for q in &p.positions {
        let d = Vec3::from(*q) - centre;
        if d.dot(axis).abs() > slab {
            continue;
        }
        let (u, w) = (d.dot(x), d.dot(z));
        let r = u.hypot(w);
        if r > reach || r < 1.0 {
            continue;
        }
        let k = ((w.atan2(u).rem_euclid(TAU) / TAU * SEGMENTS as f32).round() as usize) % SEGMENTS;
        near[k].push(r);
    }
    let raw: Vec<Option<f32>> = near
        .into_iter()
        .map(|mut v| {
            v.sort_by(|a, b| a.total_cmp(b));
            let first = *v.first()?;
            v.into_iter().take_while(|r| *r <= first + 12.0).last()
        })
        .collect();
    if raw.iter().filter(|r| r.is_some()).count() < SEGMENTS / 6 {
        return None;
    }
    let filled: Vec<f32> = (0..SEGMENTS)
        .map(|i| {
            raw[i].unwrap_or_else(|| {
                let step = |dir: isize| (1..SEGMENTS as isize).find_map(|k| raw[(i as isize + dir * k).rem_euclid(SEGMENTS as isize) as usize].map(|r| (k as f32, r)));
                match (step(1), step(-1)) {
                    (Some((a, ra)), Some((b, rb))) => (ra * b + rb * a) / (a + b),
                    _ => 0.0,
                }
            })
        })
        .collect();
    Some((0..SEGMENTS).map(|i| (filled[(i + SEGMENTS - 1) % SEGMENTS] + 2.0 * filled[i] + filled[(i + 1) % SEGMENTS]) / 4.0).collect())
}

/// A ring's fit: its outline plus clearance, and its mean radius.
fn ring(p: &Posed, centre: Vec3, rot: Quat, slab: f32, reach: f32, clearance: f32) -> Option<(Vec<f32>, f32)> {
    let o: Vec<f32> = outline(p, centre, rot, slab, reach)?.into_iter().map(|r| r + clearance).collect();
    let mean = o.iter().sum::<f32>() / o.len() as f32;
    Some((o, mean))
}

/// How far a joint is turned from its bind in the body's pose (world rotation).
fn turned(body: &Body, joint: &str) -> Quat {
    let Some(j) = body.joints.iter().position(|x| x.name == joint) else { return Quat::IDENTITY };
    let bind = skin::frames(&body.joints, None);
    let posed = skin::frames(&body.joints, Some(&body.pose));
    (Quat::from_array(posed.rot[j]).normalize() * Quat::from_array(bind.rot[j]).normalize().inverse()).normalize()
}

fn side_role(role: &str, side: &str) -> String {
    format!("{role}_{}", if side == "right" { "r" } else { "l" })
}

/// Where an accessory of `kind` goes on the body now: its binding, its size (mm) and, for the rings, the outline
/// it follows (one radius per segment, mm, clearance included; empty for the others).
pub fn fit(body: &Body, kind: &str, side: &str, clearance: f32) -> Result<(Attachment, [f32; 3], Vec<f32>), String> {
    let p = Posed::of(body);
    let ctx = p.ctx();
    let forward = Vec3::Z;
    match kind {
        "bracelet" => {
            let (hand, fore) = (role_joint(body, &side_role("hand", side), false)?, role_joint(body, &side_role("lowerarm", side), false)?);
            let (h, l) = (p.joint(&hand)?, p.joint(&fore)?);
            let axis = (h - l).normalize_or(Vec3::NEG_Y);
            let centre = h - axis * 25.0;
            let rot = frame(axis, forward);
            let (profile, r) = ring(&p, centre, rot, 14.0, 60.0, clearance).ok_or("the wrist could not be measured")?;
            let object = Mat4::from_rotation_translation(rot, centre);
            Ok((Attachment::to_joint(&ctx, kind, &fore, object, true)?, [r, 4.0, 0.0], profile))
        }
        "necklace" => {
            let (neck, head) = (role_joint(body, "neck", false)?, role_joint(body, "head", false)?);
            let (n, h) = (p.joint(&neck)?, p.joint(&head)?);
            let up = turned(body, &neck) * Vec3::Y;
            let axis = ((h - n).normalize_or(Vec3::Y) + up).normalize_or(Vec3::Y);
            let centre = n - axis * 10.0;
            let rot = frame(axis, forward);
            let (profile, r) = ring(&p, centre, rot, 8.0, 110.0, clearance).ok_or("the neck could not be measured")?;
            let object = Mat4::from_rotation_translation(rot, centre);
            Ok((Attachment::to_joint(&ctx, kind, &neck, object, true)?, [r, 3.0, 0.0], profile))
        }
        "belt" => {
            let (pelvis, spine) = (role_joint(body, "pelvis", false)?, role_joint(body, "spine", false)?);
            let (a, b) = (p.joint(&pelvis)?, p.joint(&spine)?);
            let axis = turned(body, &pelvis) * Vec3::Y;
            let centre = a + (b - a) * 0.9;
            let rot = frame(axis, forward);
            let (profile, r) = ring(&p, centre, rot, 15.0, 300.0, clearance).ok_or("the waist could not be measured")?;
            let object = Mat4::from_rotation_translation(rot, centre);
            Ok((Attachment::to_joint(&ctx, kind, &pelvis, object, true)?, [r, 4.0, 38.0], profile))
        }
        "hat" => {
            let head = role_joint(body, "head", false)?;
            let h = p.joint(&head)?;
            let axis = turned(body, &head) * Vec3::Y;
            let top = p.positions.iter().map(|q| Vec3::from(*q) - h).filter(|d| (*d - axis * d.dot(axis)).length() < 150.0).map(|d| d.dot(axis)).fold(0.0f32, f32::max);
            if top <= 0.0 {
                return Err("the head could not be measured".into());
            }
            let centre = h + axis * (0.55 * top);
            let r = girth(&p, centre, axis, 10.0, 150.0).ok_or("the head could not be measured")? + clearance;
            let object = Mat4::from_rotation_translation(frame(axis, forward), centre);
            Ok((Attachment::to_joint(&ctx, kind, &head, object, true)?, [r, 0.45 * top + 30.0, 55.0], Vec::new()))
        }
        "glasses" => {
            let head = role_joint(body, "head", false)?;
            let h = p.joint(&head)?;
            let forward = turned(body, &head) * Vec3::Z;
            let axis = turned(body, &head) * Vec3::Y;
            let tip = p
                .positions
                .iter()
                .map(|q| Vec3::from(*q))
                .filter(|q| {
                    let d = *q - h;
                    let along = d.dot(axis);
                    (-20.0..120.0).contains(&along) && (d - axis * along).length() < 130.0
                })
                .max_by(|a, b| a.dot(forward).total_cmp(&b.dot(forward)))
                .ok_or("the face could not be found")?;
            let bridge = tip + axis * 28.0 - forward * 8.0;
            let centre = bridge + forward * (12.0 + clearance);
            let object = Mat4::from_rotation_translation(frame(axis, forward), centre);
            Ok((Attachment::to_surface(&ctx, kind, bridge, object, false)?, [22.0, 2.0, 66.0], Vec::new()))
        }
        _ => Err(format!("there is no accessory kind {kind}; the kinds are {}", KINDS.join(", "))),
    }
}

/// The radius of segment `i` of a ring: its outline where it has one, else `r`.
fn at(profile: &[f32], r: f32, i: u32) -> f32 {
    if profile.len() == SEGMENTS {
        profile[i as usize]
    } else {
        r
    }
}

/// A tube round a ring whose centre line lies `small` outside `profile` (or at radius `big`); triangles face out.
fn torus(big: f32, small: f32, profile: &[f32], centre: Vec3, out: &mut Mesh) {
    let (seg, ring) = (SEGMENTS as u32, 8u32);
    let base = out.0.len() as u32;
    for i in 0..seg {
        let u = TAU * i as f32 / seg as f32;
        let mid = if profile.len() == SEGMENTS { profile[i as usize] + small } else { big };
        for k in 0..ring {
            let v = TAU * k as f32 / ring as f32;
            let r = mid + small * v.cos();
            out.0.push((centre + Vec3::new(r * u.cos(), small * v.sin(), r * u.sin())).to_array());
        }
    }
    for i in 0..seg {
        for k in 0..ring {
            let a = base + i * ring + k;
            let b = base + ((i + 1) % seg) * ring + k;
            let c = base + ((i + 1) % seg) * ring + (k + 1) % ring;
            let d = base + i * ring + (k + 1) % ring;
            out.1.push([a, c, b]);
            out.1.push([a, d, c]);
        }
    }
}

/// A closed ring band: inner radius `r` (or `profile` per segment), thickness `t`, from height `y0` to `y1`.
fn band(r: f32, profile: &[f32], t: f32, y0: f32, y1: f32, out: &mut Mesh) {
    let seg = SEGMENTS as u32;
    let base = out.0.len() as u32;
    for i in 0..seg {
        let u = TAU * i as f32 / seg as f32;
        let (c, s) = (u.cos(), u.sin());
        let r = at(profile, r, i);
        for (rad, y) in [(r + t, y0), (r + t, y1), (r, y1), (r, y0)] {
            out.0.push([rad * c, y, rad * s]);
        }
    }
    for i in 0..seg {
        let n = (i + 1) % seg;
        for k in 0..4u32 {
            let (a, b) = (base + i * 4 + k, base + i * 4 + (k + 1) % 4);
            let (c, d) = (base + n * 4 + (k + 1) % 4, base + n * 4 + k);
            out.1.push([a, b, c]);
            out.1.push([a, c, d]);
        }
    }
}

fn disc(r: f32, y: f32, out: &mut Mesh) {
    let seg = 48u32;
    let base = out.0.len() as u32;
    out.0.push([0.0, y, 0.0]);
    for i in 0..seg {
        let u = TAU * i as f32 / seg as f32;
        out.0.push([r * u.cos(), y, r * u.sin()]);
    }
    for i in 0..seg {
        out.1.push([base, base + 1 + (i + 1) % seg, base + 1 + i]);
    }
}

fn bar(a: Vec3, b: Vec3, w: f32, out: &mut Mesh) {
    let d = (b - a).normalize_or(Vec3::Z);
    let x = d.any_orthonormal_vector() * w;
    let y = d.cross(x).normalize_or(Vec3::Y) * w;
    let base = out.0.len() as u32;
    for end in [a, b] {
        for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            out.0.push((end + x * sx + y * sy).to_array());
        }
    }
    let quads = [[0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7], [3, 2, 1, 0], [4, 5, 6, 7]];
    for q in quads {
        out.1.push([base + q[0], base + q[1], base + q[2]]);
        out.1.push([base + q[0], base + q[2], base + q[3]]);
    }
}

/// The accessory's shape in its own frame (y along the bound axis, z forward), millimetres.
pub fn shape(kind: &str, size: [f32; 3], profile: &[f32]) -> Mesh {
    let mut m: Mesh = (Vec::new(), Vec::new());
    match kind {
        "bracelet" | "necklace" => torus(size[0] + size[1], size[1], profile, Vec3::ZERO, &mut m),
        "belt" => band(size[0], profile, size[1], -size[2] / 2.0, size[2] / 2.0, &mut m),
        "hat" => {
            band(size[0], &[], 3.0, 0.0, size[1], &mut m);
            disc(size[0] + 3.0, size[1], &mut m);
            band(size[0], &[], size[2], 0.0, 3.0, &mut m);
        }
        "glasses" => {
            let (r, w, half) = (size[0], size[1], size[2] / 2.0);
            torus(r, w, &[], Vec3::new(-half + r, 0.0, 0.0), &mut m);
            torus(r, w, &[], Vec3::new(half - r, 0.0, 0.0), &mut m);
            m.0.iter_mut().for_each(|p| *p = [p[0], p[2], p[1]]);
            m.1.iter_mut().for_each(|t| t.swap(1, 2));
            bar(Vec3::new(-half + 2.0 * r - 2.0, 4.0, 0.0), Vec3::new(half - 2.0 * r + 2.0, 4.0, 0.0), w, &mut m);
            for sx in [-1.0f32, 1.0] {
                bar(Vec3::new(sx * half, 6.0, 0.0), Vec3::new(sx * (half + 6.0), 10.0, -105.0), w, &mut m);
            }
        }
        _ => {}
    }
    m
}

/// The accessory's world mesh on the body as posed now (millimetres).
pub fn place(p: &Posed, a: &Accessory) -> Result<Mesh, String> {
    let att: Attachment = serde_json::from_value(a.attachment.clone()).map_err(|e| format!("{}'s binding does not read: {e}", a.name))?;
    let m = att.place(&p.ctx())?;
    let (pos, tri) = shape(&a.kind, a.size, &a.profile);
    Ok((pos.into_iter().map(|q| m.transform_point3(Vec3::from(q)).to_array()).collect(), tri))
}
