use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use ffb_body::math::V3;
use ffb_body::measure::{self, Side, Slicer};
use ffb_body::{skin, Body};
use ffb_sim::collide::Prepared;

use super::hang::loose;

pub type V = [f64; 3];

pub fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: V, k: f64) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: V) -> f64 {
    dot(a, a).sqrt()
}
pub fn unit(a: V) -> V {
    let l = len(a);
    if l < 1e-12 {
        [0.0, 1.0, 0.0]
    } else {
        mul(a, 1.0 / l)
    }
}
pub fn lerp(a: V, b: V, t: f64) -> V {
    add(mul(a, 1.0 - t), mul(b, t))
}
fn v64(a: V3) -> V {
    [f64::from(a[0]), f64::from(a[1]), f64::from(a[2])]
}

pub const RING_N: usize = 256;
/// The length of cloth in one step up the body, in millimetres.
pub const MARCH: f64 = 6.0;
const RING_STEP: f64 = 4.0;
const ARM_BAND: f64 = 12.0;
const ARM_GAP: f64 = 10.0;
const NECK_OVER_SHOULDER: f64 = 25.0;

#[derive(Clone)]
pub struct Ring {
    pub c: [f64; 2],
    pub r: Vec<f64>,
}

pub struct Arm {
    pub sign: f64,
    pub shoulder: V,
    pub axis: V,
    pub length: f64,
    pub profile: Vec<f64>,
    pub down: V,
    pub front: V,
    pub fore: V,
}

impl Arm {
    /// The middle of the arm at a length from the shoulder, round the elbow and along the forearm, with the
    /// directions down and to the front across it there.
    pub fn along(&self, t: f64) -> (V, V, V) {
        let past = (t - self.length).max(0.0);
        let c = add(add(self.shoulder, mul(self.axis, t - past)), mul(self.fore, past));
        if past <= 0.0 {
            return (c, self.down, self.front);
        }
        let across = |v: V, n: V| sub(v, mul(n, dot(v, n)));
        let down = unit(across(self.down, self.fore));
        (c, down, unit(across(across(self.front, self.fore), down)))
    }

    pub fn root_radius(&self) -> f64 {
        self.radius(6.0) + 14.0
    }

    pub fn circle(&self, g: f64, radius: f64, axial: f64) -> V {
        let th = std::f64::consts::TAU * g;
        add(add(self.shoulder, mul(self.axis, axial)), add(mul(self.down, radius * th.cos()), mul(self.front, radius * th.sin())))
    }

    pub fn radius(&self, t: f64) -> f64 {
        if self.profile.is_empty() {
            return 45.0;
        }
        let f = (t / 5.0).clamp(0.0, (self.profile.len() - 1) as f64);
        let i = f.floor() as usize;
        let j = (i + 1).min(self.profile.len() - 1);
        let w = f - i as f64;
        self.profile[i] * (1.0 - w) + self.profile[j] * w
    }
}

pub struct Info {
    pub name: String,
    pub m: BTreeMap<String, f64>,
    pub y_floor: f64,
    pub y_crotch: f64,
    pub y_waist: f64,
    pub y_hip: f64,
    pub y_chest: f64,
    pub y_armpit: f64,
    pub y_neck: f64,
    pub y_knee: f64,
    pub y_sp: f64,
    pub neck_r: f64,
    pub arms: Vec<Arm>,
    pub skin: f64,
    pub prep: Prepared,
    rings: Vec<Ring>,
    ring_y0: f64,
    legs: [Vec<Ring>; 2],
    leg_y0: f64,
    rooms: Vec<f64>,
    pub(super) points: Vec<V>,
    pub(super) triangles: Vec<[u32; 3]>,
    pub(super) arm_points: Vec<bool>,
    pub(super) y_cut: f64,
    pub(super) cuts: Mutex<Cuts>,
}

/// Slices of the skin that were asked for, by where they are and whether the arms are in them.
pub(super) type Cuts = HashMap<(u64, bool), Arc<Vec<[f64; 2]>>>;

pub fn hull(points: &mut Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    if points.len() < 3 {
        return points.clone();
    }
    let cr = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut h: Vec<[f64; 2]> = Vec::new();
    for pass in 0..2 {
        let start = h.len();
        let it: Vec<[f64; 2]> = if pass == 0 { points.clone() } else { points.iter().rev().copied().collect() };
        for q in it {
            while h.len() >= start + 2 && cr(h[h.len() - 2], h[h.len() - 1], q) <= 0.0 {
                h.pop();
            }
            h.push(q);
        }
        h.pop();
    }
    h
}

fn polar(poly: &[[f64; 2]]) -> Ring {
    let n = poly.len();
    let mut a = 0.0;
    let mut cx = 0.0;
    let mut cz = 0.0;
    for i in 0..n {
        let p = poly[i];
        let q = poly[(i + 1) % n];
        let w = p[0] * q[1] - q[0] * p[1];
        a += w;
        cx += (p[0] + q[0]) * w;
        cz += (p[1] + q[1]) * w;
    }
    let c = if a.abs() > 1e-6 { [cx / (3.0 * a), cz / (3.0 * a)] } else { poly[0] };
    Ring { c, r: radii_about(poly, c) }
}

/// How far an outline lies from `c` in each of the ring's directions, the first one to the front.
pub fn radii_about(poly: &[[f64; 2]], c: [f64; 2]) -> Vec<f64> {
    let n = poly.len();
    let mut r = Vec::with_capacity(RING_N);
    for k in 0..RING_N {
        let th = std::f64::consts::TAU * k as f64 / RING_N as f64;
        let d = [th.sin(), th.cos()];
        let mut best = 0.0f64;
        for i in 0..n {
            let p = [poly[i][0] - c[0], poly[i][1] - c[1]];
            let q = [poly[(i + 1) % n][0] - c[0], poly[(i + 1) % n][1] - c[1]];
            let e = [q[0] - p[0], q[1] - p[1]];
            let den = d[0] * e[1] - d[1] * e[0];
            if den.abs() < 1e-12 {
                continue;
            }
            let t = (p[0] * e[1] - p[1] * e[0]) / den;
            let u = (p[0] * d[1] - p[1] * d[0]) / den;
            if t > 0.0 && (-1e-9..=1.0 + 1e-9).contains(&u) {
                best = best.max(t);
            }
        }
        r.push(best);
    }
    r
}

fn is_arm(name: &str) -> bool {
    let n = name.to_lowercase();
    ["arm", "wrist", "hand", "finger", "metacarpal", "thumb"].iter().any(|k| n.contains(k))
}

/// The joints that carry an arm: everything that hangs from a shoulder joint, whatever its rig calls it (the
/// body pack's fingers are `index_01_l`, `ring_01_l`), and the twist joints beside it that are named for an arm.
fn arm_joints(body: &Body, chains: &[measure::ArmChain]) -> Vec<bool> {
    (0..body.joints.len())
        .map(|i| {
            let mut at = Some(i);
            for _ in 0..body.joints.len() {
                let Some(j) = at.filter(|j| *j < body.joints.len()) else { break };
                if chains.iter().any(|c| c.shoulder == j) {
                    return true;
                }
                at = body.joints[j].parent.map(usize::from);
            }
            is_arm(&body.joints[i].name)
        })
        .collect()
}

impl Info {
    pub fn new(body: &Body) -> Option<Info> {
        let pos = skin::posed_positions(body);
        let frames = skin::frames(&body.joints, Some(&body.pose));
        if pos.is_empty() || body.joints.is_empty() {
            return None;
        }
        let m = measure::measure(body);
        let full = Slicer::new(&pos, &body.triangles);
        let sh = measure::shoulder_height(&body.joints, &frames.pos);
        let lm = measure::landmarks(&full, sh, measure::hip_height(&body.joints, &frames.pos));
        let chains = measure::arm_chains(&body.joints, &frames.pos);
        if chains.len() < 2 {
            return None;
        }
        let bare = |n: &str| n.to_lowercase().rsplit(':').next().unwrap_or_default().to_string();
        let jp = |name: &str| body.joints.iter().position(|j| bare(&j.name).starts_with(name)).map(|i| v64(frames.pos[i]));
        let y_neck = jp("neck01").or_else(|| jp("neck")).or_else(|| jp("c_neck"))?[1];
        let knees: Vec<f64> = ffb_body::ik::leg_chains(&body.joints, &frames.pos).iter().map(|l| f64::from(frames.pos[l.b][1])).collect();
        let y_knee = jp("lowerleg01").map(|p| p[1]).or_else(|| (!knees.is_empty()).then(|| knees.iter().sum::<f64>() / knees.len() as f64)).unwrap_or(f64::from(lm.crotch) * 0.6);
        let shoulder_y = f64::from(sh.unwrap_or(lm.shoulder));
        let mut y_armpit = shoulder_y - 70.0;
        let mut y = shoulder_y - 10.0;
        while y > f64::from(lm.crotch) {
            let n = full.loops(y as f32).iter().filter(|l| l.area > 300.0).count();
            if n >= 3 {
                y_armpit = y;
                break;
            }
            y -= 3.0;
        }
        let swidth = m.get("shoulder_width").copied().unwrap_or(320.0);
        let mut y_sp = shoulder_y;
        for p in &pos {
            let (x, yy) = (f64::from(p[0]).abs(), f64::from(p[1]));
            if (x - swidth * 0.5).abs() < 10.0 && yy < y_neck + 40.0 && yy > y_sp {
                y_sp = yy;
            }
        }
        let y_neck = y_neck.max(y_sp + NECK_OVER_SHOULDER);
        let neck_girth = full.girth((y_neck + 25.0) as f32).map(f64::from).unwrap_or(330.0);
        let neck_r = neck_girth / std::f64::consts::TAU;
        let on_arm = arm_joints(body, &chains);
        let mask: Vec<bool> = (0..pos.len())
            .map(|i| {
                let w = &body.weights[i];
                let s: f32 = w.iter().filter(|(j, _)| on_arm.get(usize::from(*j)).copied().unwrap_or(false)).map(|(_, x)| *x).sum();
                s > 0.5
            })
            .collect();
        let mut arms = Vec::new();
        for c in &chains {
            let sign = if c.side == Side::Left { 1.0 } else { -1.0 };
            let shoulder = v64(frames.pos[c.shoulder]);
            let elbow = v64(frames.pos[c.elbow]);
            let axis = unit(sub(elbow, shoulder));
            let length = len(sub(elbow, shoulder));
            let down = unit(sub([0.0, -1.0, 0.0], mul(axis, dot([0.0, -1.0, 0.0], axis))));
            let front = unit(cross(axis, down));
            let bins = (length / 5.0) as usize + 2;
            let mut rmax = vec![[0.0f64; 12]; bins];
            for (i, p) in pos.iter().enumerate() {
                if !mask[i] {
                    continue;
                }
                let v = sub(v64(*p), shoulder);
                if v[0] * sign < -20.0 {
                    continue;
                }
                let a = dot(v, axis);
                if a < 0.0 || a >= length {
                    continue;
                }
                let perp = sub(v, mul(axis, a));
                let r = len(perp);
                if r > 140.0 {
                    continue;
                }
                let ang = dot(perp, front).atan2(dot(perp, down));
                let k = (((ang + std::f64::consts::PI) / std::f64::consts::TAU * 12.0) as usize).min(11);
                let b = (a / 5.0) as usize;
                if r > rmax[b][k] {
                    rmax[b][k] = r;
                }
            }
            let mut profile: Vec<f64> = rmax
                .iter()
                .map(|row| {
                    let used: Vec<f64> = row.iter().copied().filter(|r| *r > 0.0).collect();
                    if used.is_empty() {
                        0.0
                    } else {
                        used.iter().sum::<f64>() / used.len() as f64
                    }
                })
                .collect();
            let fill = profile.iter().copied().filter(|r| *r > 0.0).fold(0.0, f64::max).max(40.0);
            for p in profile.iter_mut() {
                if *p <= 0.0 {
                    *p = fill * 0.8;
                }
            }
            let smooth: Vec<f64> = (0..profile.len())
                .map(|i| {
                    let lo = i.saturating_sub(3);
                    let hi = (i + 3).min(profile.len() - 1);
                    profile[lo..=hi].iter().sum::<f64>() / (hi - lo + 1) as f64
                })
                .collect();
            let fz = unit(sub([0.0, 0.0, 1.0], mul(axis, axis[2])));
            let fz = unit(sub(fz, mul(down, dot(fz, down))));
            arms.push(Arm { sign, shoulder, axis, length, profile: smooth, down, front: fz, fore: unit(sub(v64(frames.pos[c.wrist]), elbow)) });
        }
        let y_cut = y_neck + 20.0;
        let y_lo = f64::from(lm.crotch) - 40.0;
        let build = |excl_below: f64| -> Vec<Ring> {
        let tris: Vec<[u32; 3]> = body
            .triangles
            .iter()
            .copied()
            .filter(|t| {
                t.iter().all(|&v| {
                    let yy = f64::from(pos[v as usize][1]);
                    yy <= y_cut && !(mask[v as usize] && yy < excl_below)
                })
            })
            .collect();
        let slicer = Slicer::new(&pos, &tris);
        let count = ((y_cut - y_lo) / RING_STEP) as usize + 1;
        let mut rings: Vec<Ring> = Vec::with_capacity(count);
        for k in 0..count {
            let yy = y_lo + k as f64 * RING_STEP;
            let mut pts: Vec<[f64; 2]> = Vec::new();
            for l in slicer.loops(yy as f32) {
                if l.pts.len() >= 4 {
                    pts.extend(l.pts.iter().map(|p| [f64::from(p[0]), f64::from(p[1])]));
                }
            }
            if pts.len() < 3 {
                if let Some(prev) = rings.last() {
                    let c = prev.clone();
                    rings.push(c);
                    continue;
                }
                pts = vec![[-50.0, -50.0], [50.0, -50.0], [50.0, 50.0], [-50.0, 50.0]];
            }
            let h = hull(&mut pts);
            rings.push(polar(&h));
        }
        let src = rings.clone();
        let last = src.len() - 1;
        #[allow(clippy::needless_range_loop)]
        for k in 0..src.len() {
            let (lo, hi) = (k.saturating_sub(2), (k + 2).min(last));
            let med = |mut v: Vec<f64>| {
                v.sort_by(f64::total_cmp);
                v[v.len() / 2]
            };
            rings[k].c = [med((lo..=hi).map(|j| src[j].c[0]).collect()), med((lo..=hi).map(|j| src[j].c[1]).collect())];
            for a in 0..RING_N {
                rings[k].r[a] = med((lo..=hi).map(|j| src[j].r[a]).collect());
            }
        }
        rings
        };
        let rt = build(y_cut + 1.0);
        let rf = build(y_armpit - 30.0);
        let rings: Vec<Ring> = rt
            .iter()
            .zip(&rf)
            .enumerate()
            .map(|(k, (a, b))| {
                let yy = y_lo + k as f64 * RING_STEP;
                let x = ((yy - (y_armpit - 5.0)) / 70.0).clamp(0.0, 1.0);
                let w = x * x * (3.0 - 2.0 * x);
                Ring { c: [a.c[0] * (1.0 - w) + b.c[0] * w, a.c[1] * (1.0 - w) + b.c[1] * w], r: a.r.iter().zip(&b.r).map(|(p, q)| p * (1.0 - w) + q * w).collect() }
            })
            .collect();
        let bare_legs: Vec<[u32; 3]> = body.triangles.iter().copied().filter(|t| t.iter().all(|&v| !mask[v as usize])).collect();
        let below = Slicer::new(&pos, &bare_legs);
        let leg_y0 = f64::from(lm.floor) + 40.0;
        let legs = [1.0, -1.0].map(|sign: f64| {
            let count = ((f64::from(lm.crotch) + 70.0 - leg_y0) / RING_STEP) as usize + 1;
            let mut out: Vec<Ring> = Vec::with_capacity(count);
            for k in 0..count {
                let mut pts: Vec<[f64; 2]> = below
                    .loops((leg_y0 + k as f64 * RING_STEP) as f32)
                    .iter()
                    .filter(|l| l.area > 400.0)
                    .flat_map(|l| l.pts.iter().map(|p| [f64::from(p[0]), f64::from(p[1])]))
                    .filter(|p| p[0] * sign > 0.0)
                    .collect();
                if pts.len() < 6 {
                    if let Some(prev) = out.last().cloned() {
                        out.push(prev);
                        continue;
                    }
                    pts = vec![[sign * 60.0, -40.0], [sign * 140.0, -40.0], [sign * 140.0, 40.0], [sign * 60.0, 40.0]];
                }
                let h = hull(&mut pts);
                out.push(polar(&h));
            }
            out
        });
        let rooms: Vec<f64> = (0..rings.len())
            .map(|k| {
                let y = y_lo + k as f64 * RING_STEP;
                let near = pos.iter().zip(&mask).filter(|(p, arm)| **arm && (f64::from(p[1]) - y).abs() < ARM_BAND).map(|(p, _)| f64::from(p[0]).abs()).fold(f64::MAX, f64::min);
                if near < f64::MAX { near - ARM_GAP } else { near }
            })
            .collect();
        let skin_offset = if body.skin_offset > 0.0 { body.skin_offset } else { 3.0 };
        Some(Info {
            name: body.name.clone(),
            m,
            y_floor: f64::from(lm.floor),
            y_crotch: f64::from(lm.crotch),
            y_waist: f64::from(lm.waist),
            y_hip: f64::from(lm.hip),
            y_chest: f64::from(lm.chest),
            y_armpit,
            y_neck,
            y_knee,
            y_sp,
            neck_r,
            arms,
            skin: skin_offset,
            prep: Prepared::from_collider(&ffb_body::collider(body)),
            rings,
            ring_y0: y_lo,
            legs,
            leg_y0,
            rooms,
            points: pos.iter().map(|p| v64(*p)).collect(),
            triangles: body.triangles.clone(),
            arm_points: mask,
            y_cut,
            cuts: Mutex::default(),
        })
    }

    /// The outline of one leg at a height (`sign` +1 the wearer's left), from the front round to the left.
    pub fn leg_ring(&self, sign: f64, y: f64) -> Vec<[f64; 2]> {
        let rings = &self.legs[usize::from(sign < 0.0)];
        let f = ((y - self.leg_y0) / RING_STEP).clamp(0.0, (rings.len() - 1) as f64);
        let i = f.floor() as usize;
        let (a, b, w) = (&rings[i], &rings[(i + 1).min(rings.len() - 1)], f.fract());
        (0..RING_N)
            .map(|k| {
                let th = std::f64::consts::TAU * k as f64 / RING_N as f64;
                let r = a.r[k] * (1.0 - w) + b.r[k] * w;
                [a.c[0] * (1.0 - w) + b.c[0] * w + r * th.sin(), a.c[1] * (1.0 - w) + b.c[1] * w + r * th.cos()]
            })
            .collect()
    }

    pub fn leg_ring_pts(&self, sign: f64, y: f64, d: f64) -> Vec<[f64; 2]> {
        let ring = self.leg_ring(sign, y);
        let c = ring.iter().fold([0.0; 2], |c, p| [c[0] + p[0] / RING_N as f64, c[1] + p[1] / RING_N as f64]);
        ring.iter()
            .map(|p| {
                let v = [p[0] - c[0], p[1] - c[1]];
                let l = (v[0] * v[0] + v[1] * v[1]).sqrt().max(1e-9);
                [p[0] + v[0] / l * d, p[1] + v[1] / l * d]
            })
            .collect()
    }

    pub fn measure(&self, key: &str) -> f64 {
        self.m.get(key).copied().unwrap_or(0.0)
    }

    pub fn y_range(&self) -> (f64, f64) {
        (self.ring_y0, self.ring_y0 + (self.rings.len() - 1) as f64 * RING_STEP)
    }

    pub fn ring(&self, y: f64) -> Ring {
        let (lo, hi) = self.y_range();
        let f = (y.clamp(lo, hi) - self.ring_y0) / RING_STEP;
        let i = (f.floor() as usize).min(self.rings.len() - 1);
        let j = (i + 1).min(self.rings.len() - 1);
        let w = f - i as f64;
        let (a, b) = (&self.rings[i], &self.rings[j]);
        Ring { c: [a.c[0] * (1.0 - w) + b.c[0] * w, a.c[1] * (1.0 - w) + b.c[1] * w], r: a.r.iter().zip(&b.r).map(|(p, q)| p * (1.0 - w) + q * w).collect() }
    }

    fn column_point(&self, y: f64, d: f64, arc: f64, back: bool) -> V {
        let pts = loose(&self.ring_pts(y, 0.0), self.ring(y).c, d, self.room(y));
        let a = at_arc(&pts, if back { RING_N / 2 } else { 0 }, arc);
        [a[0], y, a[1]]
    }

    pub fn march_up(&self, y0: f64, v_target: f64, arc: f64, back: bool, d_at: &dyn Fn(f64) -> f64) -> f64 {
        self.march(y0, v_target, arc, back, d_at).last().copied().unwrap_or(y0)
    }

    /// How high cloth reaches that goes up the body from `y0`: the height after every `MARCH` of its length, and at
    /// its end.
    pub fn march(&self, y0: f64, v_target: f64, arc: f64, back: bool, d_at: &dyn Fn(f64) -> f64) -> Vec<f64> {
        let mut out = vec![y0];
        let mut yw = y0;
        let mut v = 0.0;
        let mut prev = self.column_point(yw, d_at(0.0), arc, back);
        while v < v_target - 1e-9 {
            let step = (v_target - v).min(MARCH);
            let mut dy = step;
            for _ in 0..4 {
                let p = self.column_point(yw + dy, d_at(v + step), arc, back);
                let l = len(sub(p, prev)).max(1e-6);
                dy = (dy * step / l).clamp(0.01 * step, step);
            }
            prev = self.column_point(yw + dy, d_at(v + step), arc, back);
            yw += dy;
            v += step;
            out.push(yw);
        }
        out
    }

    /// How far from the body's middle a garment can stand out at a height before it meets a hanging arm or hand.
    pub fn room(&self, y: f64) -> f64 {
        let k = (((y.min(self.y_armpit - ARM_BAND) - self.ring_y0) / RING_STEP).round().max(0.0) as usize).min(self.rooms.len() - 1);
        self.rooms[k]
    }

    pub fn half_width(&self, y: f64) -> f64 {
        self.ring_pts(y, 0.0).iter().map(|p| p[0].abs()).fold(0.0, f64::max)
    }

    pub fn ring_perimeter(&self, y: f64) -> f64 {
        let pts = self.ring_pts(y, 0.0);
        arc_total(&pts)
    }

    pub fn ring_pts(&self, y: f64, d: f64) -> Vec<[f64; 2]> {
        let ring = self.ring(y);
        let n = RING_N;
        let base: Vec<[f64; 2]> = (0..n)
            .map(|k| {
                let th = std::f64::consts::TAU * k as f64 / n as f64;
                [ring.c[0] + ring.r[k] * th.sin(), ring.c[1] + ring.r[k] * th.cos()]
            })
            .collect();
        outset(&base, ring.c, d)
    }
}

/// An outline moved `d` outwards, away from `c`.
pub fn outset(base: &[[f64; 2]], c: [f64; 2], d: f64) -> Vec<[f64; 2]> {
    if d.abs() < 1e-9 {
        return base.to_vec();
    }
    let n = base.len();
    (0..n)
        .map(|k| {
            let a = base[(k + n - 2) % n];
            let b = base[(k + 2) % n];
            let t = [b[0] - a[0], b[1] - a[1]];
            let l = (t[0] * t[0] + t[1] * t[1]).sqrt().max(1e-9);
            let mut nrm = [t[1] / l, -t[0] / l];
            let out = [base[k][0] - c[0], base[k][1] - c[1]];
            if nrm[0] * out[0] + nrm[1] * out[1] < 0.0 {
                nrm = [-nrm[0], -nrm[1]];
            }
            [base[k][0] + nrm[0] * d, base[k][1] + nrm[1] * d]
        })
        .collect()
}

pub fn arc_total(pts: &[[f64; 2]]) -> f64 {
    let n = pts.len();
    (0..n).map(|i| dist2(pts[i], pts[(i + 1) % n])).sum()
}

pub fn dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

pub fn at_arc(pts: &[[f64; 2]], start: usize, s: f64) -> [f64; 2] {
    let n = pts.len();
    let dir: isize = if s >= 0.0 { 1 } else { -1 };
    let mut left = s.abs();
    let mut i = start as isize;
    let total = arc_total(pts);
    if total > 0.0 && left > total {
        left %= total;
    }
    loop {
        let j = (i + dir).rem_euclid(n as isize) as usize;
        let a = pts[i.rem_euclid(n as isize) as usize];
        let b = pts[j];
        let l = dist2(a, b);
        if left <= l || l < 1e-12 {
            let t = if l < 1e-12 { 0.0 } else { left / l };
            return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        }
        left -= l;
        i += dir;
    }
}
