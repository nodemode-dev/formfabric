//! What blending joint transforms leaves out of a skin. Dual quaternion blending swells the chest and creases the
//! shoulder, and nothing in it knows that two parts of a body cannot be in one place. Two steps mend that, on any
//! rig and with no shapes made by hand: the smooth form of the posed skin gets back the detail it has at rest
//! (Mancewicz, Derksen and Wilson, "Delta Mush: Smoothing Deformations While Preserving Detail", DigiPro 2014),
//! then skin that went through other skin is set back until the two touch (`apart`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

use crate::math::*;
use crate::{ik, measure, skin, Body};

const SMOOTH: usize = 25;
const SHARE: f32 = 0.5;
const SOFT_BORDER: usize = 10;
const KEPT: usize = 6;

/// A body's skin as one surface (points at one place are one node), with its form at rest.
pub struct Flesh {
    of: Vec<u32>,
    first: Vec<u32>,
    pub(crate) triangles: Vec<[u32; 3]>,
    start: Vec<u32>,
    next: Vec<u32>,
    pub(crate) rest: Vec<V3>,
    detail: Vec<V3>,
    share: Vec<f32>,
    ties: Ties,
    pub(crate) crossed_at_rest: HashSet<(u32, u32, u32)>,
}

/// What the joints say of each point of a skin: how much of the corrected form it takes (0 leaves it as the joints
/// carry it), the joint that carries most of it, and whether it is on the head. `parent` is the joints' tree.
#[derive(Debug, Clone, Default)]
pub struct Ties {
    pub share: Vec<f32>,
    pub joint: Vec<u16>,
    pub head: Vec<bool>,
    pub parent: Vec<u16>,
}

fn place(p: V3) -> [i32; 3] {
    p.map(|x| (x * 100.0).round() as i32)
}

pub(crate) fn normals(x: &[V3], triangles: &[[u32; 3]]) -> Vec<V3> {
    let mut out = vec![[0.0f32; 3]; x.len()];
    for t in triangles {
        let [a, b, c] = t.map(|i| x[i as usize]);
        let n = cross(sub(b, a), sub(c, a));
        for i in t {
            out[*i as usize] = add(out[*i as usize], n);
        }
    }
    out.iter().map(|n| normalize(*n)).collect()
}

fn frame(n: V3, edge: V3) -> [V3; 3] {
    let t = normalize(sub(edge, scale(n, dot(edge, n))));
    [t, cross(n, t), n]
}

impl Flesh {
    /// Whether two points are carried by joints that are neither one nor next to each other.
    pub(crate) fn strangers(&self, a: u32, b: u32) -> bool {
        let of = |v: u32| self.ties.joint.get(self.first[v as usize] as usize).copied().unwrap_or(0);
        let up = |j: u16| self.ties.parent.get(j as usize).copied().unwrap_or(j);
        let (a, b) = (of(a), of(b));
        a != b && up(a) != b && up(b) != a
    }

    pub(crate) fn on_head(&self, v: u32) -> bool {
        self.ties.head.get(self.first[v as usize] as usize).copied().unwrap_or(false)
    }

    /// Whether a point is on a hand or a foot, whose parts are small and close together.
    pub(crate) fn fine(&self, v: u32) -> bool {
        self.share[v as usize] < 0.5
    }

    pub fn new(positions: &[V3], triangles: &[[u32; 3]], ties: Ties) -> Flesh {
        let mut at: HashMap<[i32; 3], u32> = HashMap::new();
        let (mut of, mut first) = (Vec::with_capacity(positions.len()), Vec::new());
        for (i, p) in positions.iter().enumerate() {
            let n = *at.entry(place(*p)).or_insert_with(|| {
                first.push(i as u32);
                first.len() as u32 - 1
            });
            of.push(n);
        }
        let count = first.len();
        let triangles: Vec<[u32; 3]> = triangles
            .iter()
            .filter(|t| t.iter().all(|i| (*i as usize) < of.len()))
            .map(|t| t.map(|i| of[i as usize]))
            .filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0])
            .collect();
        let mut pairs: Vec<(u32, u32)> = triangles.iter().flat_map(|t| (0..3).flat_map(move |k| [(t[k], t[(k + 1) % 3]), (t[(k + 1) % 3], t[k])])).collect();
        pairs.sort_unstable();
        pairs.dedup();
        let mut start = vec![0u32; count + 1];
        for (a, _) in &pairs {
            start[*a as usize + 1] += 1;
        }
        for i in 0..count {
            start[i + 1] += start[i];
        }
        let next: Vec<u32> = pairs.iter().map(|p| p.1).collect();
        let rest: Vec<V3> = first.iter().map(|i| positions[*i as usize]).collect();
        let mut out = Flesh { of, triangles, start, next, rest, detail: Vec::new(), share: Vec::new(), ties, crossed_at_rest: HashSet::new(), first };
        let mut soft: Vec<V3> = out.first.iter().map(|i| [out.ties.share.get(*i as usize).copied().unwrap_or(1.0), 0.0, 0.0]).collect();
        out.smooth(&mut soft, SOFT_BORDER);
        out.share = soft.iter().map(|s| s[0].clamp(0.0, 1.0)).collect();
        let mut form = out.rest.clone();
        out.smooth(&mut form, SMOOTH);
        let n = normals(&form, &out.triangles);
        let mut detail = Vec::with_capacity(out.next.len());
        for i in 0..count {
            let d = sub(out.rest[i], form[i]);
            for j in out.around(i) {
                let f = frame(n[i], sub(form[*j as usize], form[i]));
                detail.push([dot(f[0], d), dot(f[1], d), dot(f[2], d)]);
            }
        }
        out.detail = detail;
        out.crossed_at_rest = out.crossings(&out.rest).into_iter().map(|c| (c.edge.0, c.edge.1, c.triangle)).collect();
        out
    }

    pub(crate) fn around(&self, i: usize) -> std::slice::Iter<'_, u32> {
        self.next[self.start[i] as usize..self.start[i + 1] as usize].iter()
    }

    pub(crate) fn smooth(&self, x: &mut Vec<V3>, rounds: usize) {
        let mut out = x.clone();
        for _ in 0..rounds {
            for (i, o) in out.iter_mut().enumerate() {
                let n = self.around(i).len();
                if n > 0 {
                    let sum = self.around(i).fold([0.0; 3], |s, j| add(s, x[*j as usize]));
                    *o = lerp(x[i], scale(sum, 1.0 / n as f32), SHARE);
                }
            }
            std::mem::swap(x, &mut out);
        }
    }

    fn form(&self, x: &mut [V3]) {
        let mut m = x.to_vec();
        self.smooth(&mut m, SMOOTH);
        let n = normals(&m, &self.triangles);
        let mut k = 0;
        for i in 0..x.len() {
            let mut sum = [0.0f32; 3];
            let around = self.around(i);
            let count = around.len();
            for j in around {
                let (f, d) = (frame(n[i], sub(m[*j as usize], m[i])), self.detail[k]);
                sum = add(sum, add(add(scale(f[0], d[0]), scale(f[1], d[1])), scale(f[2], d[2])));
                k += 1;
            }
            if count > 0 && self.share[i] > 0.0 {
                x[i] = lerp(x[i], add(m[i], scale(sum, 1.0 / count as f32)), self.share[i]);
            }
        }
    }

    /// The posed points with their form kept and, with `part`, no part inside another. Returns how many places are
    /// still crossed: 0 but for poses that put one part deep inside another.
    pub fn settle(&self, posed: &mut [V3], part: bool) -> usize {
        if posed.len() != self.of.len() {
            return 0;
        }
        let mut x: Vec<V3> = self.first.iter().map(|i| posed[*i as usize]).collect();
        self.form(&mut x);
        let left = if part { self.part(&mut x) } else { 0 };
        for (p, n) in posed.iter_mut().zip(&self.of) {
            *p = x[*n as usize];
        }
        left
    }
}

/// A body's ties. Every point takes the corrected form but those of the hands, the feet and the head, whose small
/// shapes smoothing would lose.
fn ties(body: &Body) -> Ties {
    let bind = skin::bind_frames(body);
    let head = ik::head_joint(&body.joints);
    let mut ends: Vec<usize> = measure::arm_chains(&body.joints, &bind.pos).iter().map(|a| a.wrist).collect();
    ends.extend(ik::leg_chains(&body.joints, &bind.pos).iter().map(|l| l.c));
    ends.extend(head);
    let under = |j: usize, e: usize| crate::contact::under(&body.joints, j, e);
    let stiff: Vec<bool> = (0..body.joints.len()).map(|j| ends.iter().any(|e| under(j, *e))).collect();
    let on_head: Vec<bool> = (0..body.joints.len()).map(|j| head.is_some_and(|e| under(j, e))).collect();
    let part = |w: &[(u16, f32); 4], of: &[bool]| w.iter().filter(|(j, _)| of.get(*j as usize).copied().unwrap_or(false)).map(|(_, k)| *k).sum::<f32>();
    Ties {
        share: body.weights.iter().map(|w| 1.0 - part(w, &stiff)).collect(),
        joint: body.weights.iter().map(|w| w.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |w| w.0)).collect(),
        head: body.weights.iter().map(|w| part(w, &on_head) > 0.5).collect(),
        parent: body.joints.iter().enumerate().map(|(i, j)| j.parent.unwrap_or(i as u16)).collect(),
    }
}

type Kept<T> = OnceLock<Mutex<VecDeque<(u64, Arc<T>)>>>;

fn kept<T>(slot: &'static Kept<T>, key: u64, make: impl FnOnce() -> T) -> Arc<T> {
    let all = slot.get_or_init(Default::default);
    let find = |q: &VecDeque<(u64, Arc<T>)>| q.iter().find(|(k, _)| *k == key).map(|(_, v)| v.clone());
    if let Some(hit) = find(&all.lock().unwrap_or_else(|e| e.into_inner())) {
        return hit;
    }
    let made = Arc::new(make());
    let mut q = all.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() >= KEPT {
        q.pop_front();
    }
    q.push_back((key, made.clone()));
    made
}

fn mesh_key(body: &Body) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    body.positions.iter().flatten().for_each(|x| x.to_bits().hash(&mut h));
    body.triangles.hash(&mut h);
    for w in &body.weights {
        w.iter().for_each(|(j, k)| (j, k.to_bits()).hash(&mut h));
    }
    body.joints.iter().for_each(|j| (&j.name, j.parent, j.rest.map(f32::to_bits), j.rest_rotation.map(f32::to_bits)).hash(&mut h));
    h.finish()
}

/// The skin of `body` in `pose`, without the whole-body offset. Without `part` its form is kept but parts may still
/// lie inside each other: quicker, for trying poses out.
pub fn posed(body: &Body, pose: &std::collections::BTreeMap<String, Q>, part: bool, carry: impl FnOnce() -> Vec<V3>) -> Arc<Vec<V3>> {
    static FLESH: Kept<Flesh> = OnceLock::new();
    static POSED: Kept<Vec<V3>> = OnceLock::new();
    let mesh = mesh_key(body);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (mesh, part).hash(&mut h);
    pose.iter().for_each(|(n, q)| (n, q.map(f32::to_bits)).hash(&mut h));
    kept(&POSED, h.finish(), || {
        let flesh = kept(&FLESH, mesh, || Flesh::new(&body.positions, &body.triangles, ties(body)));
        let mut x = carry();
        flesh.settle(&mut x, part);
        x
    })
}
