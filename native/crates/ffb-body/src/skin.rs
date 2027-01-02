use std::collections::BTreeMap;

use crate::math::*;
use crate::roll::Rolls;
use crate::{Body, Joint};

#[derive(Debug, Clone, Default)]
pub struct Frames {
    pub pos: Vec<V3>,
    pub rot: Vec<Q>,
}

pub fn order(joints: &[Joint]) -> Vec<usize> {
    let n = joints.len();
    let mut done = vec![false; n];
    let mut out = Vec::with_capacity(n);
    for _ in 0..=n {
        if out.len() == n {
            break;
        }
        for i in 0..n {
            if done[i] {
                continue;
            }
            let ready = match joints[i].parent {
                None => true,
                Some(p) => (p as usize) >= n || (p as usize) == i || done[p as usize],
            };
            if ready {
                done[i] = true;
                out.push(i);
            }
        }
    }
    for (i, d) in done.iter().enumerate() {
        if !d {
            out.push(i);
        }
    }
    out
}

fn parent_of(joints: &[Joint], i: usize) -> Option<usize> {
    joints[i].parent.map(|p| p as usize).filter(|p| *p < joints.len() && *p != i)
}

pub fn frames(joints: &[Joint], pose: Option<&BTreeMap<String, Q>>) -> Frames {
    let n = joints.len();
    let mut f = Frames { pos: vec![[0.0; 3]; n], rot: vec![IDENTITY; n] };
    for i in order(joints) {
        let j = &joints[i];
        let local = qnorm(j.rest_rotation);
        let delta = pose.and_then(|p| p.get(&j.name)).map(|q| qnorm(*q)).unwrap_or(IDENTITY);
        match parent_of(joints, i) {
            Some(p) => {
                f.pos[i] = add(f.pos[p], qrot(f.rot[p], j.rest));
                f.rot[i] = qmul(f.rot[p], qmul(local, delta));
            }
            None => {
                f.pos[i] = j.rest;
                f.rot[i] = qmul(local, delta);
            }
        }
    }
    f
}

pub fn set_from_world(joints: &mut [Joint], pos: &[V3], rot: &[Q]) {
    for i in 0..joints.len() {
        match parent_of(joints, i) {
            Some(p) => {
                let inv = qconj(qnorm(rot[p]));
                joints[i].rest = qrot(inv, sub(pos[i], pos[p]));
                joints[i].rest_rotation = qnorm(qmul(inv, rot[i]));
            }
            None => {
                joints[i].rest = pos[i];
                joints[i].rest_rotation = qnorm(rot[i]);
            }
        }
    }
}

pub fn bind_frames(body: &Body) -> Frames {
    frames(&body.joints, None)
}

pub fn pose_is_rest(body: &Body) -> bool {
    body.pose_offset == [0.0; 3]
        && body.pose.values().all(|q| {
        let q = qnorm(*q);
        (q[3].abs() - 1.0).abs() < 1e-6
    })
}

/// The skinned surface in the body's pose, with its soft tissue where the tissue was computed for this pose
/// and shape.
pub fn posed_positions(body: &Body) -> Vec<V3> {
    let mut out = posed_bare(body);
    if let Some(t) = body.tissue.as_ref().filter(|t| t.key == tissue_key(body)) {
        for (v, d) in t.vertices.iter().zip(&t.offsets) {
            if let Some(p) = out.get_mut(*v as usize) {
                *p = add(*p, *d);
            }
        }
    }
    out
}

/// The skinned surface in the body's pose, without soft tissue; with the base's own pose correctives where a
/// person turned them on and they were computed for this pose.
pub fn posed_bare(body: &Body) -> Vec<V3> {
    if pose_is_rest(body) {
        return body.positions.clone();
    }
    let mut out = posed_with(body, &body.pose);
    if let Some(c) = body.corrected.as_ref().filter(|c| c.offsets.len() == out.len() && c.key == pose_key(body)) {
        out.iter_mut().zip(&c.offsets).for_each(|(p, d)| *p = add(*p, *d));
    }
    out
}

/// What a body's posed skin depends on: the pose, the whole-body offset, the shape record and the mesh.
pub fn pose_key(body: &Body) -> u64 {
    use std::hash::Hasher;
    pose_hash(body).finish()
}

/// What soft-tissue offsets depend on: the pose, the whole-body offset, the shape record, the mesh and the
/// tissue's own settings.
pub fn tissue_key(body: &Body) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = pose_hash(body);
    if let Some(t) = &body.tissue {
        t.regions.hash(&mut h);
        t.gravity.to_bits().hash(&mut h);
        t.settle.to_bits().hash(&mut h);
    }
    h.finish()
}

fn pose_hash(body: &Body) -> std::collections::hash_map::DefaultHasher {
    use std::hash::Hash;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for (name, q) in &body.pose {
        name.hash(&mut h);
        q.iter().for_each(|x| x.to_bits().hash(&mut h));
    }
    body.pose_offset.iter().for_each(|x| x.to_bits().hash(&mut h));
    serde_json::to_string(&body.shape).unwrap_or_default().hash(&mut h);
    body.positions.len().hash(&mut h);
    for i in [0, body.positions.len() / 2, body.positions.len().saturating_sub(1)] {
        if let Some(p) = body.positions.get(i) {
            p.iter().for_each(|x| x.to_bits().hash(&mut h));
        }
    }
    h
}

/// The whole skin in a pose, as `flesh` leaves it: in its own form and with no part inside another.
pub fn posed_with(body: &Body, pose: &BTreeMap<String, Q>) -> Vec<V3> {
    fleshed(body, pose, true)
}

/// The same without the last step, for finding a pose: parts may still lie inside each other.
pub fn posed_loose(body: &Body, pose: &BTreeMap<String, Q>) -> Vec<V3> {
    fleshed(body, pose, false)
}

fn fleshed(body: &Body, pose: &BTreeMap<String, Q>, part: bool) -> Vec<V3> {
    if body.joints.is_empty() || body.weights.len() != body.positions.len() {
        return body.positions.clone();
    }
    let all: Vec<u32> = (0..body.positions.len() as u32).collect();
    let skin = crate::flesh::posed(body, pose, part, || carried(&body.joints, pose, [0.0; 3], &body.positions, &body.weights, &all));
    skin.iter().map(|p| add(*p, body.pose_offset)).collect()
}

/// Some points of the skin where the joints alone carry them: quick, for trying poses out.
pub fn posed_subset(body: &Body, pose: &BTreeMap<String, Q>, only: &[u32]) -> Vec<V3> {
    if body.joints.is_empty() || body.weights.len() != body.positions.len() {
        return only.iter().map(|i| body.positions[*i as usize]).collect();
    }
    carried(&body.joints, pose, body.pose_offset, &body.positions, &body.weights, only)
}

/// Points skinned to a body's joints (`weights` one row per point), at `indices`, where the pose carries them.
pub fn carried(joints: &[Joint], pose: &BTreeMap<String, Q>, offset: V3, positions: &[V3], weights: &[[(u16, f32); 4]], indices: &[u32]) -> Vec<V3> {
    let bind = frames(joints, None);
    let mut posed = frames(joints, Some(pose));
    for p in posed.pos.iter_mut() {
        *p = add(*p, offset);
    }
    let dual: Vec<(Q, Q)> = (0..joints.len())
        .map(|i| {
            let r = qnorm(qmul(posed.rot[i], qconj(qnorm(bind.rot[i]))));
            let t = sub(posed.pos[i], qrot(r, bind.pos[i]));
            let d = qmul([t[0], t[1], t[2], 0.0], r);
            (r, [d[0] * 0.5, d[1] * 0.5, d[2] * 0.5, d[3] * 0.5])
        })
        .collect();
    let rolls = Rolls::new(joints, &bind, &dual.iter().map(|d| d.0).collect::<Vec<Q>>());
    let mut out = Vec::with_capacity(indices.len());
    for &i in indices {
        let (p, w) = (&positions[i as usize], &weights[i as usize]);
        let mut real = [0.0f32; 4];
        let mut du = [0.0f32; 4];
        let mut pivot: Option<Q> = None;
        for (j, weight) in w {
            let j = *j as usize;
            if *weight <= 0.0 || j >= dual.len() {
                continue;
            }
            let (r, d) = match rolls.of(j, *p) {
                Some((bone, q, e)) => {
                    let (r, d) = dual[bone];
                    let (x, y) = (qmul(r, e), qmul(d, q));
                    (qmul(r, q), std::array::from_fn(|c| x[c] + y[c]))
                }
                None => dual[j],
            };
            let first = *pivot.get_or_insert(r);
            let k = if r[0] * first[0] + r[1] * first[1] + r[2] * first[2] + r[3] * first[3] < 0.0 { -weight } else { *weight };
            for c in 0..4 {
                real[c] += r[c] * k;
                du[c] += d[c] * k;
            }
        }
        let len = (real[0] * real[0] + real[1] * real[1] + real[2] * real[2] + real[3] * real[3]).sqrt();
        if len < 1e-6 {
            out.push(*p);
            continue;
        }
        let r = [real[0] / len, real[1] / len, real[2] / len, real[3] / len];
        let d = [du[0] / len, du[1] / len, du[2] / len, du[3] / len];
        let t = qmul(d, qconj(r));
        out.push(add(qrot(r, *p), [2.0 * t[0], 2.0 * t[1], 2.0 * t[2]]));
    }
    out
}

pub fn compute_normals(positions: &[V3], triangles: &[[u32; 3]]) -> Vec<V3> {
    let mut n = vec![[0.0f32; 3]; positions.len()];
    for t in triangles {
        let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
        if a >= positions.len() || b >= positions.len() || c >= positions.len() {
            continue;
        }
        let f = cross(sub(positions[b], positions[a]), sub(positions[c], positions[a]));
        for i in [a, b, c] {
            n[i] = add(n[i], f);
        }
    }
    for v in n.iter_mut() {
        *v = normalize(*v);
    }
    n
}

pub fn posed_normals(body: &Body, posed: &[V3]) -> Vec<V3> {
    compute_normals(posed, &body.triangles)
}

pub struct Bone {
    pub joint: usize,
    pub a: V3,
    pub b: V3,
}

pub fn hierarchy_bones(joints: &[Joint], pos: &[V3]) -> Vec<Bone> {
    let mut bones = Vec::new();
    for i in 0..joints.len() {
        let mut has_child = false;
        for j in 0..joints.len() {
            if parent_of(joints, j) == Some(i) {
                has_child = true;
                bones.push(Bone { joint: i, a: pos[i], b: pos[j] });
            }
        }
        if !has_child {
            bones.push(Bone { joint: i, a: pos[i], b: pos[i] });
        }
    }
    bones
}

fn segment_distance(p: V3, a: V3, b: V3) -> f32 {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    let t = if l2 > 1e-9 { (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
    length(sub(p, add(a, scale(ab, t))))
}

pub fn compute_weights(positions: &[V3], joint_count: usize, bones: &[Bone], sigma: f32) -> Vec<[(u16, f32); 4]> {
    let mut out = Vec::with_capacity(positions.len());
    let mut best = vec![f32::MAX; joint_count];
    for p in positions {
        best.iter_mut().for_each(|d| *d = f32::MAX);
        for b in bones {
            let d = segment_distance(*p, b.a, b.b);
            if d < best[b.joint] {
                best[b.joint] = d;
            }
        }
        let dmin = best.iter().copied().fold(f32::MAX, f32::min);
        let mut cand: Vec<(u16, f32)> = Vec::new();
        for (j, d) in best.iter().enumerate() {
            if *d == f32::MAX {
                continue;
            }
            let x = (*d - dmin) / sigma;
            let w = (-x * x).exp();
            if w > 1e-3 {
                cand.push((j as u16, w));
            }
        }
        cand.sort_by(|a, b| b.1.total_cmp(&a.1));
        cand.truncate(4);
        let total: f32 = cand.iter().map(|c| c.1).sum();
        let mut slot = [(0u16, 0.0f32); 4];
        if total > 0.0 {
            for (k, c) in cand.iter().enumerate() {
                slot[k] = (c.0, c.1 / total);
            }
        }
        out.push(slot);
    }
    out
}

pub fn normalize_weights(weights: &mut [[(u16, f32); 4]], joint_count: usize) {
    for w in weights.iter_mut() {
        for s in w.iter_mut() {
            if (s.0 as usize) >= joint_count || !s.1.is_finite() || s.1 < 0.0 {
                s.1 = 0.0;
            }
        }
        w.sort_by(|a, b| b.1.total_cmp(&a.1));
        let total: f32 = w.iter().map(|s| s.1).sum();
        if total > 0.0 {
            for s in w.iter_mut() {
                s.1 /= total;
            }
        }
    }
}
