//! A draped garment made into one a character can wear in any app: two layers with a thickness between them, skin
//! weights read from the nearest body surface and smoothed over the cloth, and a clearance per point. `check` runs
//! it through poses with `settle` and counts where the body shows through; `fit` raises the clearances until it
//! does not, or says that it cannot.

use std::collections::HashMap;

use ffb_body::{ik, measure, skin, Body};
use glam::{Mat4, Quat, Vec3, Vec4};

use crate::settle::{across, answers, Shell, Surface, Under, ARM, FORE, LEG, SHIN, TRUNK};

/// Rounds of weight smoothing over the whole garment that suit most cuts.
pub const SMOOTH: usize = 14;
const LOOSE: usize = 90;
/// How far off cloth may hang and still count as covering the skin, and how near an opening skin may show (metres).
const FOLD: f32 = 0.12;
const EDGE: f32 = 0.03;
/// How far undrawn skin may stand outside the cloth before the garment's shape is wrong (metres).
pub const PROUD: f32 = 0.005;
const WORKERS: usize = 4;
/// How deep the facing along the openings is (metres).
const DEEP: f32 = 0.04;
const STEP_UP: f32 = 0.0010;
const SLOPE: f32 = 0.00035;

/// A garment at the body's rest pose, metres. The first half of the points is the layer next to the skin, the
/// second half the outer one, in the same order.
#[derive(Debug, Clone, Default)]
pub struct Garment {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    pub weights: Vec<[(u16, f32); 4]>,
    pub clearance: Vec<f32>,
    pub parts: Vec<u16>,
    /// The single layer: its triangles over the first half of the points.
    pub layer: Vec<[u32; 3]>,
    /// Which triangles of `layer` the inner layer has: a facing along the openings, where one can look in. They come
    /// first in `triangles`, then the whole outer layer, then the rim.
    pub facing: Vec<u32>,
    /// The body triangles not drawn while the garment is worn: well inside its openings and covered in every
    /// pose tried.
    pub hide: Vec<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct Found {
    pub frames: usize,
    pub crossings: usize,
    pub worst: usize,
    pub worst_frame: String,
    pub frames_crossed: usize,
    /// Crossings by skin that is not drawn (`Garment::hide`).
    pub hidden: usize,
    /// Body points covered at rest, away from the openings, that can be seen with no cloth over them.
    pub showing: usize,
    /// The furthest any undrawn skin stands outside the cloth, millimetres.
    pub proud: f32,
    /// How many of `crossings` an outside line of sight reaches; the rest are shut in where the body presses into
    /// itself.
    pub seen: usize,
    /// Triangles of the garment in sight that show inside out: its inner layer through the outer one, or outer cloth
    /// facing the wrong way.
    pub torn: usize,
    /// Where on the garment at rest (mm) the worst frame's crossings are, a few of them.
    pub spots: Vec<[f32; 3]>,
    pub failed: Vec<String>,
}

/// Closes the seams of draped cloth whose two sides do not share their points: border points within `reach` of
/// another stretch of border become one point with the nearest point there.
pub fn zip(points: &[[f32; 3]], triangles: &[[u32; 3]], reach: f32) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let mut at: Vec<Vec3> = points.iter().map(|p| Vec3::from(*p)).collect();
    let mut tris = triangles.to_vec();
    for _ in 0..3 {
        let mut sides: HashMap<(u32, u32), u32> = HashMap::new();
        for t in &tris {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                *sides.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
        for ((a, b), _) in sides.iter().filter(|e| *e.1 == 1) {
            next.entry(*a).or_default().push(*b);
            next.entry(*b).or_default().push(*a);
        }
        let mut border: Vec<u32> = next.keys().copied().collect();
        border.sort_unstable();
        let mut to: Vec<u32> = (0..at.len() as u32).collect();
        let mut any = false;
        for v in &border {
            let mut near = vec![*v];
            let mut from = 0;
            for _ in 0..4 {
                let end = near.len();
                for i in from..end {
                    for u in &next[&near[i]] {
                        if !near.contains(u) {
                            near.push(*u);
                        }
                    }
                }
                from = end;
            }
            let other = border.iter().filter(|u| !near.contains(u)).map(|u| (*u, at[*u as usize].distance(at[*v as usize]))).min_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((u, _)) = other.filter(|o| o.1 < reach) {
                let root = |to: &[u32], mut x: u32| { while to[x as usize] != x { x = to[x as usize]; } x };
                let (a, b) = (root(&to, *v), root(&to, u));
                if a != b {
                    to[a.max(b) as usize] = a.min(b);
                    any = true;
                }
            }
        }
        if !any {
            break;
        }
        let root: Vec<u32> = (0..to.len()).map(|v| { let mut x = v as u32; while to[x as usize] != x { x = to[x as usize]; } x }).collect();
        let mut sum = vec![(Vec3::ZERO, 0.0f32); at.len()];
        for (v, r) in root.iter().enumerate() {
            sum[*r as usize].0 += at[v];
            sum[*r as usize].1 += 1.0;
        }
        for (p, (s, n)) in at.iter_mut().zip(&sum) {
            if *n > 0.0 {
                *p = *s / *n;
            }
        }
        tris = tris.iter().map(|t| t.map(|v| root[v as usize])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]).collect();
    }
    let key = |t: &[u32; 3]| { let mut k = *t; k.sort_unstable(); k };
    let mut twice: HashMap<[u32; 3], u32> = HashMap::new();
    tris.iter().for_each(|t| *twice.entry(key(t)).or_default() += 1);
    tris.retain(|t| twice[&key(t)] == 1);
    darn(&mut at, &mut tris);
    let mut index: HashMap<u32, u32> = HashMap::new();
    let mut out = Vec::new();
    let tris = tris
        .iter()
        .map(|t| {
            t.map(|v| {
                *index.entry(v).or_insert_with(|| {
                    out.push(at[v as usize].to_array());
                    out.len() as u32 - 1
                })
            })
        })
        .collect();
    (out, tris)
}

/// The longest way round a hole that is a seam corner left open, not a neck, a cuff or a hem (mm).
const HOLE: f32 = 260.0;

/// Fills the small holes where seams meet with triangles round their middle.
fn darn(at: &mut Vec<Vec3>, tris: &mut Vec<[u32; 3]>) {
    let mut sides: HashMap<(u32, u32), i32> = HashMap::new();
    for t in tris.iter() {
        for k in 0..3 {
            *sides.entry((t[k], t[(k + 1) % 3])).or_default() += 1;
        }
    }
    let mut after: HashMap<u32, Vec<u32>> = HashMap::new();
    for (a, b) in sides.keys().filter(|(a, b)| !sides.contains_key(&(*b, *a))) {
        after.entry(*b).or_default().push(*a);
    }
    let mut starts: Vec<u32> = after.keys().copied().collect();
    starts.sort_unstable();
    for s in starts {
        let mut ring = vec![s];
        while let Some(n) = after.get_mut(ring.last().unwrap_or(&s)).and_then(Vec::pop) {
            if n == s || ring.len() > 400 {
                break;
            }
            ring.push(n);
        }
        let way: f32 = (0..ring.len()).map(|k| at[ring[k] as usize].distance(at[ring[(k + 1) % ring.len()] as usize])).sum();
        if ring.len() < 3 || way > HOLE {
            continue;
        }
        let mid = ring.iter().map(|v| at[*v as usize]).sum::<Vec3>() / ring.len() as f32;
        at.push(mid);
        let c = at.len() as u32 - 1;
        tris.extend((0..ring.len()).map(|k| [ring[k], ring[(k + 1) % ring.len()], c]));
    }
}

/// A point this near a cut (mm) becomes part of its edge, so no slivers are left along it.
const SNAP: f32 = 4.0;

/// Cuts away the piece of cloth nearest `from` where `past` is above zero (mm), with a clean edge along its zero
/// line: a leg above the knee, a sleeve above the elbow, a dress at the hip, a wider armhole.
pub fn crop(points: &mut Vec<[f32; 3]>, triangles: &mut Vec<[u32; 3]>, from: Vec3, past: impl Fn(Vec3) -> f32) {
    let over: Vec<f32> = points.iter().map(|p| past(Vec3::from(*p))).collect();
    let mut root: Vec<u32> = (0..points.len() as u32).collect();
    fn top(root: &mut [u32], mut v: u32) -> u32 {
        while root[v as usize] != v {
            root[v as usize] = root[root[v as usize] as usize];
            v = root[v as usize];
        }
        v
    }
    for t in triangles.iter() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if over[a as usize] > 0.0 && over[b as usize] > 0.0 {
                let (a, b) = (top(&mut root, a), top(&mut root, b));
                root[a.max(b) as usize] = a.min(b);
            }
        }
    }
    let mut far = vec![(0.0f32, 0u32); points.len()];
    for v in (0..points.len()).filter(|v| over[*v] > 0.0) {
        let r = top(&mut root, v as u32) as usize;
        far[r].0 += Vec3::from(points[v]).distance(from);
        far[r].1 += 1;
    }
    let piece = (0..points.len()).filter(|r| far[*r].1 >= 3).min_by(|a, b| (far[*a].0 / far[*a].1 as f32).total_cmp(&(far[*b].0 / far[*b].1 as f32)));
    let Some(piece) = piece else { return };
    let cut: Vec<bool> = (0..points.len()).map(|v| over[v] > 0.0 && top(&mut root, v as u32) as usize == piece).collect();
    let mut made: HashMap<(u32, u32), u32> = HashMap::new();
    let mut out = Vec::with_capacity(triangles.len());
    for t in triangles.iter() {
        let mut ring: Vec<u32> = Vec::with_capacity(4);
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if !cut[a as usize] {
                ring.push(a);
            }
            let stays = if cut[a as usize] { b } else { a };
            if cut[a as usize] != cut[b as usize] && over[stays as usize].abs() > SNAP {
                ring.push(*made.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    let (x, y) = (over[a as usize], over[b as usize]);
                    points.push(Vec3::from(points[a as usize]).lerp(Vec3::from(points[b as usize]), x / (x - y)).to_array());
                    points.len() as u32 - 1
                }));
            }
        }
        out.extend((2..ring.len()).map(|k| [ring[0], ring[k - 1], ring[k]]));
    }
    let mut index = vec![u32::MAX; points.len()];
    let mut kept = Vec::new();
    for v in out.iter_mut().flatten() {
        if index[*v as usize] == u32::MAX {
            index[*v as usize] = kept.len() as u32;
            kept.push(points[*v as usize]);
        }
        *v = index[*v as usize];
    }
    (*points, *triangles) = (kept, out);
}

/// Makes the two ends of every edge shorter than `least` (mm) one point, so no needles are left where cloth was cut
/// or sewn: a needle turns over in a crease as nothing else does. Flat scraps that hang on a hem by one edge go too.
pub fn tidy(points: &mut Vec<[f32; 3]>, triangles: &mut Vec<[u32; 3]>, least: f32) {
    for _ in 0..3 {
        let mut to: Vec<u32> = (0..points.len() as u32).collect();
        let mut taken = vec![false; points.len()];
        let mut short: Vec<(f32, u32, u32)> = triangles
            .iter()
            .flat_map(|t| (0..3).map(move |k| (t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3]))))
            .map(|(a, b)| (Vec3::from(points[a as usize]).distance(Vec3::from(points[b as usize])), a, b))
            .filter(|e| e.0 < least)
            .collect();
        short.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        for (_, a, b) in short {
            if !taken[a as usize] && !taken[b as usize] {
                (taken[a as usize], taken[b as usize]) = (true, true);
                to[b as usize] = a;
                points[a as usize] = ((Vec3::from(points[a as usize]) + Vec3::from(points[b as usize])) * 0.5).to_array();
            }
        }
        if !taken.contains(&true) {
            break;
        }
        for t in triangles.iter_mut() {
            *t = t.map(|v| to[v as usize]);
        }
        triangles.retain(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]);
    }
    for _ in 0..8 {
        let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
        let side = |t: &[u32; 3], k: usize| (t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3]));
        triangles.iter().for_each(|t| (0..3).for_each(|k| *edges.entry(side(t, k)).or_default() += 1));
        let before = triangles.len();
        triangles.retain(|t| {
            let [a, b, c] = t.map(|v| Vec3::from(points[v as usize]));
            let long = a.distance(b).max(b.distance(c)).max(c.distance(a)).max(1e-6);
            (0..3).filter(|k| edges[&side(t, *k)] == 1).count() < 2 || (b - a).cross(c - a).length() / long > least
        });
        if triangles.len() == before {
            break;
        }
    }
    let mut index = vec![u32::MAX; points.len()];
    let mut kept = Vec::new();
    for v in triangles.iter_mut().flatten() {
        if index[*v as usize] == u32::MAX {
            index[*v as usize] = kept.len() as u32;
            kept.push(points[*v as usize]);
        }
        *v = index[*v as usize];
    }
    *points = kept;
}

/// Presses small creases out of draped cloth: each point moves toward the middle of its neighbours, hem points
/// along the hem only.
pub fn iron(points: &mut [[f32; 3]], triangles: &[[u32; 3]], rounds: usize) {
    let mut edges: HashMap<(u32, u32), u32> = HashMap::new();
    for t in triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let mut hem = vec![false; points.len()];
    let mut order: Vec<((u32, u32), bool)> = edges.into_iter().map(|(e, n)| (e, n == 1)).collect();
    order.sort_unstable();
    order.iter().filter(|e| e.1).for_each(|((a, b), _)| (hem[*a as usize], hem[*b as usize]) = (true, true));
    for _ in 0..rounds {
        let mut sum = vec![(Vec3::ZERO, 0.0f32); points.len()];
        for ((a, b), open) in &order {
            for (v, u) in [(*a, *b), (*b, *a)] {
                if *open || !hem[v as usize] {
                    sum[v as usize].0 += Vec3::from(points[u as usize]);
                    sum[v as usize].1 += 1.0;
                }
            }
        }
        for (p, (s, n)) in points.iter_mut().zip(sum) {
            if n > 0.0 {
                *p = Vec3::from(*p).lerp(s / n, 0.5).to_array();
            }
        }
    }
}

/// One pose of a body: a name and each joint's skin matrix (metres).
pub struct Posed {
    pub name: String,
    pub skin: Vec<Mat4>,
}

pub struct Wearer {
    pub points: Vec<Vec3>,
    pub triangles: Vec<[u32; 3]>,
    pub weights: Vec<[(u16, f32); 4]>,
    pub zones: Vec<u16>,
    pub across: Vec<[u32; 3]>,
    pub rest: Vec<Mat4>,
    pub joint_zone: Vec<u16>,
    /// Each upper arm at rest: its side, shoulder and elbow.
    arms: Vec<(usize, Vec3, Vec3)>,
}

fn metres(p: &[f32; 3]) -> Vec3 {
    Vec3::from(*p) / 1000.0
}

fn frames_of(body: &Body, pose: Option<&std::collections::BTreeMap<String, [f32; 4]>>, offset: [f32; 3]) -> Vec<Mat4> {
    let f = skin::frames(&body.joints, pose);
    f.pos.iter().zip(&f.rot).map(|(p, r)| Mat4::from_rotation_translation(Quat::from_array(*r).normalize(), metres(p) + Vec3::from(offset) / 1000.0)).collect()
}

/// Linear blend skinning, as every app and viewer that takes the garment does it.
pub fn skinned(points: &[Vec3], weights: &[[(u16, f32); 4]], m: &[Mat4]) -> Vec<Vec3> {
    points
        .iter()
        .zip(weights)
        .map(|(p, w)| {
            let q = p.extend(1.0);
            w.iter().filter(|x| x.1 > 0.0).map(|(j, x)| m[*j as usize] * q * *x).sum::<Vec4>().truncate()
        })
        .collect()
}

impl Wearer {
    pub fn new(body: &Body) -> Wearer {
        let bind = skin::bind_frames(body);
        let under = |j: usize, top: usize| {
            let mut at = Some(j);
            let mut steps = 0;
            while let Some(k) = at {
                if k == top {
                    return true;
                }
                steps += 1;
                at = body.joints[k].parent.map(usize::from).filter(|p| *p != k && steps <= body.joints.len());
            }
            false
        };
        let mut joint_zone = vec![TRUNK; body.joints.len()];
        let side = |s: measure::Side| usize::from(s == measure::Side::Right);
        for c in measure::arm_chains(&body.joints, &bind.pos) {
            for (j, z) in joint_zone.iter_mut().enumerate() {
                if under(j, c.elbow) {
                    *z = FORE[side(c.side)];
                } else if under(j, c.shoulder) {
                    *z = ARM[side(c.side)];
                }
            }
        }
        for c in ik::leg_chains(&body.joints, &bind.pos) {
            for (j, z) in joint_zone.iter_mut().enumerate() {
                if under(j, c.b) {
                    *z = SHIN[side(c.side)];
                } else if under(j, c.a) {
                    *z = LEG[side(c.side)];
                }
            }
        }
        let arms = measure::arm_chains(&body.joints, &bind.pos).iter().map(|c| (side(c.side), metres(&bind.pos[c.shoulder]), metres(&bind.pos[c.elbow]))).collect();
        let zones = body.weights.iter().map(|w| w.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map_or(TRUNK, |x| joint_zone[x.0 as usize])).collect();
        Wearer { points: body.positions.iter().map(metres).collect(), triangles: body.triangles.clone(), weights: body.weights.clone(), zones, across: across(&body.triangles), rest: frames_of(body, None, [0.0; 3]), joint_zone, arms }
    }

    /// Skin matrices of a body pose (rotations relative to rest and a whole-body offset in millimetres).
    pub fn pose(&self, body: &Body, name: &str, pose: &std::collections::BTreeMap<String, [f32; 4]>, offset: [f32; 3]) -> Posed {
        Posed { name: name.into(), skin: frames_of(body, Some(pose), offset).iter().zip(&self.rest).map(|(m, r)| *m * r.inverse()).collect() }
    }

    /// The arm parts a garment has no sleeve for: no cloth on the outer side of that upper arm.
    fn bare_arms(&self, points: &[Vec3]) -> u16 {
        let sleeve = |a: Vec3, b: Vec3| {
            let way = (b - a).normalize_or_zero();
            points.iter().any(|p| {
                let along = (*p - a).dot(way) / a.distance(b);
                let off = *p - a - way * (*p - a).dot(way);
                (0.25..0.9).contains(&along) && off.length() < 0.12 && off.x * a.x.signum() > 0.02
            })
        };
        self.arms.iter().filter(|(_, a, b)| !sleeve(*a, *b)).fold(0, |m, (s, _, _)| m | ARM[*s] | FORE[*s])
    }

    fn share(&self, w: &[(u16, f32); 4], part: u16) -> f32 {
        w.iter().filter(|x| self.joint_zone[x.0 as usize] == part).map(|x| x.1).sum()
    }
}

fn normals(points: &[Vec3], triangles: &[[u32; 3]]) -> Vec<Vec3> {
    let mut n = vec![Vec3::ZERO; points.len()];
    for t in triangles {
        let p = t.map(|v| points[v as usize]);
        let f = (p[1] - p[0]).cross(p[2] - p[0]);
        t.iter().for_each(|v| n[*v as usize] += f);
    }
    n.iter().map(|v| v.normalize_or(Vec3::Y)).collect()
}

fn bary(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> [f32; 3] {
    let (u, v, w) = (b - a, c - a, p - a);
    let (uu, uv, vv, wu, wv) = (u.dot(u), u.dot(v), v.dot(v), w.dot(u), w.dot(v));
    let d = (uu * vv - uv * uv).max(1e-14);
    let (s, t) = (((vv * wu - uv * wv) / d).clamp(0.0, 1.0), ((uu * wv - uv * wu) / d).clamp(0.0, 1.0));
    let k = (s + t).max(1.0);
    [1.0 - (s + t) / k, s / k, t / k]
}

/// Weights for cloth points from the body: each takes the skin of the nearest body triangle that faces its way, then
/// they are smoothed over the cloth, more where it hangs away from the body.
fn dress(w: &Wearer, points: &[Vec3], out: &[Vec3], shell: &Shell, smooth: usize, but: u16) -> Vec<[(u16, f32); 4]> {
    let mid: Vec<(Vec3, Vec3)> = w.triangles.iter().map(|t| { let p = t.map(|v| w.points[v as usize]); ((p[0] + p[1] + p[2]) / 3.0, (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero()) }).collect();
    let joints = w.rest.len();
    let mut table = vec![0.0f32; points.len() * joints];
    let mut away = vec![0.0f32; points.len()];
    for (v, (p, n)) in points.iter().zip(out).enumerate() {
        let near = mid.iter().enumerate().filter(|(f, _)| w.triangles[*f].iter().all(|v| w.zones[*v as usize] & but == 0)).map(|(f, (m, k))| (f, m.distance(*p) + 0.06 * (1.0 - n.dot(*k)))).min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |x| x.0);
        let t = w.triangles[near];
        let c = t.map(|v| w.points[v as usize]);
        let b = bary(*p, c[0], c[1], c[2]);
        away[v] = p.distance(c[0] * b[0] + c[1] * b[1] + c[2] * b[2]);
        for k in 0..3 {
            for (j, x) in w.weights[t[k] as usize] {
                table[v * joints + j as usize] += b[k] * x;
            }
        }
    }
    let used: Vec<usize> = (0..joints).filter(|j| (0..points.len()).any(|v| table[v * joints + j] > 1e-4)).collect();
    let mut rows: Vec<f32> = (0..points.len()).flat_map(|v| used.iter().map(move |j| (v, *j))).map(|(v, j)| table[v * joints + j]).collect();
    let n = used.len();
    for round in 0..smooth + LOOSE {
        let mut next = rows.clone();
        for v in 0..points.len() {
            let k = if round < smooth { 0.5 } else { 0.6 * ((away[v] - 0.012) / 0.05).clamp(0.0, 1.0) };
            let near = shell.beside(v);
            if k == 0.0 || near.is_empty() {
                continue;
            }
            for j in 0..n {
                let mean = near.iter().map(|u| rows[*u as usize * n + j]).sum::<f32>() / near.len() as f32;
                next[v * n + j] += (mean - rows[v * n + j]) * k;
            }
        }
        rows = next;
    }
    (0..points.len())
        .map(|v| {
            let mut r: Vec<(u16, f32)> = used.iter().enumerate().map(|(k, j)| (*j as u16, rows[v * n + k])).collect();
            r.sort_by(|a, b| b.1.total_cmp(&a.1));
            r.resize(4, (0, 0.0));
            let sum: f32 = r.iter().map(|x| x.1).sum();
            std::array::from_fn(|k| (if r[k].1 > 0.0 { r[k].0 } else { 0 }, r[k].1 / sum.max(1e-9)))
        })
        .collect()
}

/// One pose's findings: each cut by its body and garment triangle, the skin points in sight with nothing over them,
/// and those that stand outside the cloth, how far (metres) and the garment point nearest.
#[derive(Default)]
struct Frame {
    cuts: Vec<(u32, u32)>,
    seen: usize,
    torn: usize,
    bare: Vec<u32>,
    proud: Vec<(u32, f32, u32)>,
}

/// Whether a point stands behind the cloth nearest to it, not beyond its edge: skin seen from there is seen in
/// through an opening, not through the cloth.
fn inside(cloth: &Surface, p: Vec3) -> bool {
    cloth.nearest(p, u16::MAX).is_some_and(|(d, q, n)| d < 0.0 && (p - q).dot(n) < 0.35 * d)
}

/// Whether every one of 48 lines of sight from a skin point ends on the body or the garment.
fn hidden(p: Vec3, n: Vec3, body: &Surface, cloth: &Surface) -> bool {
    let u = n.any_orthonormal_vector();
    let v = n.cross(u);
    (0..48).all(|k| {
        let up = 1.0 - (k as f32 + 0.5) / 48.0 * 0.95;
        let (s, c) = (k as f32 * 2.399_963).sin_cos();
        let way = n * up + (u * c + v * s) * (1.0 - up * up).sqrt();
        cloth.stops(p, way) || body.stops(p, way)
    })
}

/// One step of Loop subdivision: four triangles for each, smooth inside and along the hems.
pub fn refine(points: &[[f32; 3]], triangles: &[[u32; 3]]) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let old: Vec<Vec3> = points.iter().map(|p| Vec3::from(*p)).collect();
    let mut edges: HashMap<(u32, u32), (u32, Vec<u32>)> = HashMap::new();
    let mut order = Vec::new();
    for t in triangles {
        for k in 0..3 {
            let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            let e = edges.entry((a.min(b), a.max(b))).or_insert_with(|| {
                order.push((a.min(b), a.max(b)));
                ((old.len() + order.len() - 1) as u32, Vec::new())
            });
            e.1.push(c);
        }
    }
    let mut ring = vec![(Vec3::ZERO, 0u32); old.len()];
    let mut hem = vec![(Vec3::ZERO, 0u32); old.len()];
    for (a, b) in &order {
        let open = edges[&(*a, *b)].1.len() != 2;
        for (v, u) in [(*a, *b), (*b, *a)] {
            let slot = if open { &mut hem[v as usize] } else { &mut ring[v as usize] };
            slot.0 += old[u as usize];
            slot.1 += 1;
        }
    }
    let mut out: Vec<Vec3> = old
        .iter()
        .enumerate()
        .map(|(v, p)| match (hem[v], ring[v]) {
            ((h, 2), _) => *p * 0.75 + h * 0.125,
            ((_, 0), (r, n)) if n > 2 => {
                let k = if n == 3 { 3.0 / 16.0 } else { 3.0 / (8.0 * n as f32) };
                *p * (1.0 - k * n as f32) + r * k
            }
            _ => *p,
        })
        .collect();
    out.extend(order.iter().map(|(a, b)| {
        let (p, q) = (old[*a as usize], old[*b as usize]);
        match edges[&(*a, *b)].1.as_slice() {
            [c, d] => (p + q) * 0.375 + (old[*c as usize] + old[*d as usize]) * 0.125,
            _ => (p + q) * 0.5,
        }
    }));
    let mid = |a: u32, b: u32| edges[&(a.min(b), a.max(b))].0;
    let fine = triangles.iter().flat_map(|t| {
        let (x, y, z) = (mid(t[0], t[1]), mid(t[1], t[2]), mid(t[2], t[0]));
        [[t[0], x, z], [x, t[1], y], [z, y, t[2]], [x, y, z]]
    });
    (out.iter().map(|p| p.to_array()).collect(), fine.collect())
}

/// A garment from draped cloth (one welded layer, millimetres at the body's rest pose).
pub fn from_cloth(w: &Wearer, cloth: &[[f32; 3]], triangles: &[[u32; 3]], thickness_mm: f32, clearance_mm: f32, smooth: usize) -> Result<Garment, String> {
    let mut points: Vec<Vec3> = cloth.iter().map(metres).collect();
    let mut layer = triangles.to_vec();
    if points.is_empty() || layer.is_empty() {
        return Err("there is no draped garment to keep".into());
    }
    let body = Surface::new(&w.points, &w.triangles, &w.across, &w.zones);
    let n = normals(&points, &layer);
    let facing: f32 = points.iter().zip(&n).filter_map(|(p, n)| body.nearest(*p, u16::MAX).map(|(_, _, o)| o.dot(*n))).sum();
    if facing < 0.0 {
        layer.iter_mut().for_each(|t| t.swap(1, 2));
    }
    let count = points.len();
    let bare = Shell::new(&layer, vec![clearance_mm / 1000.0; count], vec![u16::MAX; count]);
    bare.settle(&body, &mut points);
    let out = normals(&points, &layer);
    let arms = w.bare_arms(&points);
    let weights = dress(w, &points, &out, &bare, smooth, arms);
    let parts: Vec<u16> = weights.iter().map(|r| answers(|part| w.share(r, part)) & !arms).map(|m| if m == 0 { TRUNK } else { m }).collect();
    let t = thickness_mm / 1000.0;
    let mut g = Garment { clearance: vec![clearance_mm / 1000.0; count], ..Garment::default() };
    g.clearance.extend(vec![clearance_mm / 1000.0 + t; count]);
    g.points = points.iter().copied().chain(points.iter().zip(&out).map(|(p, n)| *p + *n * t)).collect();
    g.weights = weights.iter().chain(&weights).copied().collect();
    g.parts = parts.iter().chain(&parts).copied().collect();
    let c = count as u32;
    let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
    for t in &layer {
        for k in 0..3 {
            *edges.entry((t[k], t[(k + 1) % 3])).or_default() += 1;
        }
    }
    let mut rim: Vec<(u32, u32)> = edges.keys().filter(|(a, b)| !edges.contains_key(&(*b, *a))).copied().collect();
    rim.sort_unstable();
    g.facing = (0..layer.len() as u32).filter(|i| layer[*i as usize].iter().any(|v| rim.iter().any(|r| points[r.0 as usize].distance_squared(points[*v as usize]) < DEEP * DEEP))).collect();
    g.triangles = g.facing.iter().map(|i| layer[*i as usize]).map(|t| [t[0], t[2], t[1]]).chain(layer.iter().map(|t| t.map(|v| v + c))).collect();
    g.triangles.extend(rim.iter().flat_map(|(a, b)| [[*a, *b, b + c], [*a, b + c, a + c]]));
    g.layer = layer;
    Ok(g)
}

impl Garment {
    /// The settle data of both layers.
    pub fn shell_of(&self) -> Shell {
        Shell::two(&self.triangles, self.clearance.clone(), self.parts.clone())
    }

    /// The garment on a posed body: skinned, then every step of `Shell::wear`. `gone` holds the body triangles not
    /// drawn.
    pub fn worn(&self, shell: &Shell, body: &Surface, m: &[Mat4], gone: &[bool]) -> Vec<Vec3> {
        let mut x = skinned(&self.points, &self.weights, m);
        shell.wear(&self.triangles, body, |t| !gone[t as usize], &mut x);
        x
    }

    /// The body points under the garment at rest, away from its openings: the skin that must never show.
    pub fn covers(&self, w: &Wearer) -> Vec<u32> {
        let half = self.points.len() / 2;
        let cloth = Surface::new(&self.points[..half], &self.layer, &across(&self.layer), &self.parts[..half]);
        let body = Surface::new(&w.points, &w.triangles, &w.across, &w.zones);
        let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
        self.layer.iter().for_each(|t| (0..3).for_each(|k| *edges.entry((t[k], t[(k + 1) % 3])).or_default() += 1));
        let hem: Vec<Vec3> = edges.keys().filter(|(a, b)| !edges.contains_key(&(*b, *a))).map(|e| self.points[e.0 as usize]).collect();
        let arms = w.bare_arms(&self.points[..half]);
        let clear = |v: usize| w.zones[v] & arms == 0 && hem.iter().all(|h| h.distance_squared(w.points[v]) > EDGE * EDGE);
        let mut under: Vec<bool> = (0..w.points.len())
            .map(|v| {
                let (p, n) = (w.points[v], body.normal(v as u32));
                clear(v) && cloth.ahead(p, n, 0.0, FOLD, 1.0, w.zones[v]).is_some_and(|d| d < EDGE || (inside(&cloth, p) && body.gap(p, n, d, u16::MAX).is_none()))
            })
            .collect();
        let next = Shell::new(&w.triangles, vec![0.0; w.points.len()], Vec::new());
        let beside = |v: usize| cloth.nearest(w.points[v], u16::MAX).is_some_and(|c| c.0.abs() < 1.5 * EDGE);
        let crease = |v: usize| body.gap(w.points[v], body.normal(v as u32), EDGE, u16::MAX).is_some();
        for _ in 0..8 {
            let gaps: Vec<usize> = (0..under.len())
                .filter(|v| {
                    let (near, all) = (next.beside(*v).iter().filter(|u| under[**u as usize]).count(), next.beside(*v).len());
                    !under[*v] && (near * 2 > all || (near * 3 >= all && near > 0 && crease(*v))) && clear(*v) && beside(*v)
                })
                .collect();
            gaps.iter().for_each(|v| under[*v] = true);
        }
        (0..w.points.len() as u32).filter(|v| under[*v as usize]).collect()
    }

    /// `covers` without the points in sight at rest, and `hide` set to the triangles they leave.
    fn start(&mut self, w: &Wearer) -> Vec<u32> {
        let mut covered = self.covers(w);
        let rest = Posed { name: String::new(), skin: vec![Mat4::IDENTITY; w.rest.len()] };
        let bare = self.frame(w, &rest, &self.shell_of(), &across(&self.triangles), &covered).bare;
        covered.retain(|v| !bare.contains(v));
        self.hide = Self::sealed(w, &covered);
        covered
    }

    /// The body triangles all of whose points are covered at rest, before any pose is tried.
    fn sealed(w: &Wearer, covered: &[u32]) -> Vec<u32> {
        let mut shut = vec![false; w.points.len()];
        covered.iter().for_each(|v| shut[*v as usize] = true);
        (0..w.triangles.len() as u32).filter(|t| w.triangles[*t as usize].iter().all(|v| shut[*v as usize])).collect()
    }

    /// Runs the poses. With `raise`, clearances grow where the body came through.
    fn run(&mut self, w: &Wearer, poses: &[Posed], covered: &[u32], raise: bool) -> Found {
        let mut found = Found { frames: poses.len(), ..Found::default() };
        let half = self.points.len() / 2;
        let (shell, beside) = (self.shell_of(), across(&self.triangles));
        let mut frames: Vec<Option<Frame>> = poses.iter().map(|_| None).collect();
        let each = poses.len().div_ceil(WORKERS).max(1);
        std::thread::scope(|s| {
            for (some, out) in poses.chunks(each).zip(frames.chunks_mut(each)) {
                let (me, beside, shell) = (&*self, &beside, &shell);
                s.spawn(move || some.iter().zip(out).for_each(|(p, f)| *f = Some(me.frame(w, p, shell, beside, covered))));
            }
        });
        let frames: Vec<Frame> = frames.into_iter().flatten().collect();
        let mut open = vec![false; w.points.len()];
        frames.iter().flat_map(|f| &f.bare).for_each(|v| open[*v as usize] = true);
        self.hide.retain(|t| w.triangles[*t as usize].iter().all(|v| !open[*v as usize]));
        let mut gone = vec![false; w.triangles.len()];
        let mut under = vec![false; w.points.len()];
        for t in &self.hide {
            gone[*t as usize] = true;
            w.triangles[*t as usize].iter().for_each(|v| under[*v as usize] = true);
        }
        let mut grow: Vec<u32> = Vec::new();
        for (pose, f) in poses.iter().zip(frames) {
            let cuts: Vec<u32> = f.cuts.iter().filter(|c| !gone[c.0 as usize]).map(|c| c.1).collect();
            let proud: Vec<(f32, u32)> = f.proud.iter().filter(|p| under[p.0 as usize]).map(|p| (p.1, p.2)).collect();
            let deep = proud.iter().filter(|p| p.0 > PROUD).count();
            found.proud = proud.iter().map(|p| p.0 * 1000.0).fold(found.proud, f32::max);
            found.hidden += f.cuts.len() - cuts.len();
            found.showing += f.bare.len();
            found.crossings += cuts.len();
            found.seen += f.seen;
            found.frames_crossed += usize::from(!cuts.is_empty());
            found.torn += f.torn;
            let bad = cuts.len() + f.bare.len() + deep + f.torn;
            let pushed: Vec<u32> = cuts.iter().flat_map(|t| self.triangles[*t as usize]).chain(proud.iter().filter(|p| p.0 > 0.8 * PROUD).map(|p| p.1)).collect();
            if bad > 0 {
                found.failed.push(pose.name.clone());
            }
            if bad > found.worst {
                found.worst = bad;
                found.worst_frame = pose.name.clone();
                let at = pushed.iter().map(|v| self.points[*v as usize]).chain(f.bare.iter().map(|v| w.points[*v as usize]));
                found.spots = at.step_by((pushed.len() / 6).max(1)).map(|p| (p * 1000.0).to_array()).collect();
            }
            if bad > 0 {
                grow.extend(pushed);
            }
        }
        if raise && !grow.is_empty() {
            grow.iter_mut().for_each(|v| *v %= half as u32);
            grow.sort_unstable();
            grow.dedup();
            for v in grow {
                self.clearance[v as usize] += STEP_UP;
                self.clearance[v as usize + half] += STEP_UP;
            }
            self.even(half);
        }
        found
    }

    fn frame(&self, w: &Wearer, pose: &Posed, shell: &Shell, beside: &[[u32; 3]], covered: &[u32]) -> Frame {
        let triangles = &self.triangles;
        let skin = skinned(&w.points, &w.weights, &pose.skin);
        let body = Surface::new(&skin, &w.triangles, &w.across, &w.zones);
        let mut gone = vec![false; w.triangles.len()];
        self.hide.iter().for_each(|t| gone[*t as usize] = true);
        let x = self.worn(shell, &body, &pose.skin, &gone);
        let cloth = Surface::new(&x, triangles, beside, &self.parts[..x.len()]);
        let (mut f, mut hits) = (Frame::default(), Vec::new());
        for (i, t) in triangles.iter().enumerate() {
            let mask = t.iter().fold(0, |m, v| m | self.parts[*v as usize]);
            let c = t.map(|v| x[v as usize]);
            body.crossing(c, mask, &mut hits);
            f.cuts.extend(hits.iter().map(|h| (h.0, i as u32)));
            for (g, at) in hits.iter().filter(|h| !gone[h.0 as usize]) {
                let own = w.triangles[*g as usize].map(|v| skin[v as usize]);
                let n = (own[1] - own[0]).cross(own[2] - own[0]).normalize_or_zero();
                let out = (c[1] - c[0]).cross(c[2] - c[0]).normalize_or_zero() * if i < self.facing.len() { -1.0 } else { 1.0 };
                f.seen += usize::from(!hidden(*at + (out - n * out.dot(n)).normalize_or_zero() * 0.0015 + n * 0.0003, n, &body, &cloth));
            }
        }
        f.torn = self.torn(&x, &cloth, &body);
        let outer = &triangles[self.facing.len()..self.facing.len() + self.layer.len()];
        let outer_edges = across(outer);
        let shown = std::cell::OnceCell::new();
        for v in covered {
            let (p, n) = (skin[*v as usize], body.normal(*v));
            let part = w.zones[*v as usize];
            if cloth.ahead(p, n, 0.0, FOLD, 1.0, part).is_some() {
                continue;
            }
            if hidden(p + n * 0.0003, n, &body, &cloth) {
                continue;
            }
            if let Some(d) = cloth.ahead(p, -n, 0.0, 0.03, -1.0, part) {
                let near = (0..x.len() as u32).min_by(|a, b| x[*a as usize].distance_squared(p).total_cmp(&x[*b as usize].distance_squared(p))).unwrap_or(0);
                f.proud.push((*v, d, near));
            } else if body.gap(p, n, FOLD, u16::MAX).is_none() && !inside(shown.get_or_init(|| Surface::new(&x, outer, &outer_edges, &self.parts[..x.len()])), p) {
                f.bare.push(*v);
            }
        }
        f
    }

    /// Triangles of the cloth `x` that show inside out: from the middle of an inner triangle, or of an outer one that
    /// faces the wrong way, a line of sight leaves on the outer side with no outer cloth over it.
    pub fn torn(&self, x: &[Vec3], cloth: &Surface, body: &Surface) -> usize {
        self.torn_at(x, cloth, body).len()
    }

    /// Which triangles `torn` counts, by their place in `layer`, and whether each is outer cloth turned round.
    pub fn torn_at(&self, x: &[Vec3], cloth: &Surface, body: &Surface) -> Vec<(usize, bool)> {
        let half = (self.points.len() / 2) as u32;
        let outer: Vec<[u32; 3]> = self.layer.iter().map(|t| t.map(|v| v + half)).collect();
        let over = Surface::new(x, &outer, &[], &[]);
        let way = normals(x, &outer);
        let mut lined = vec![false; self.layer.len()];
        self.facing.iter().for_each(|i| lined[*i as usize] = true);
        let facing = |t: &[u32; 3]| {
            let c = t.map(|v| x[v as usize]);
            (c[1] - c[0]).cross(c[2] - c[0]).normalize_or_zero()
        };
        self.layer
            .iter()
            .zip(&outer)
            .enumerate()
            .filter_map(|(i, (t, o))| {
                let out = o.iter().map(|v| way[*v as usize]).sum::<Vec3>().normalize_or_zero();
                let turned = facing(o).dot(out) < 0.0;
                if !turned && !lined[i] {
                    return None;
                }
                let from = if turned { o } else { t };
                let mid = from.iter().map(|v| x[*v as usize]).sum::<Vec3>() / 3.0;
                ((turned || over.ahead(mid, out, 0.0, 0.01, 1.0, u16::MAX).is_none()) && !hidden(mid + out * 0.0002, out, body, cloth)).then_some((i, turned))
            })
            .collect()
    }

    /// Both garments in one pose: the one underneath, then this one over it. `gone` holds the body triangles not drawn.
    pub fn on_top(&self, mine: &Shell, under: &Garment, theirs: &Shell, body: &Surface, m: &[Mat4], gone: &[bool]) -> (Vec<Vec3>, Vec<Vec3>) {
        let below = under.worn(theirs, body, m, gone);
        let mut x = skinned(&self.points, &self.weights, m);
        mine.wear_over(&self.triangles, body, |t| !gone[t as usize], &Under { points: &below, triangles: &under.triangles, parts: &under.parts }, &mut x);
        (below, x)
    }

    /// This garment worn over `under` through the poses: cuts between the two, cuts by the skin neither hides, and
    /// the poses with any.
    pub fn layered(&self, under: &Garment, w: &Wearer, poses: &[Posed]) -> ([usize; 3], Vec<String>) {
        let mut gone = vec![false; w.triangles.len()];
        self.hide.iter().chain(&under.hide).for_each(|t| gone[*t as usize] = true);
        let (mine, theirs, whole) = (self.shell_of(), under.shell_of(), across(&under.triangles));
        let one = |pose: &Posed| {
            let skin = skinned(&w.points, &w.weights, &pose.skin);
            let body = Surface::new(&skin, &w.triangles, &w.across, &w.zones);
            let (below, x) = self.on_top(&mine, under, &theirs, &body, &pose.skin, &gone);
            let (own, low) = (Surface::new(&x, &self.triangles, &[], &[]), Surface::new(&below, &under.triangles, &whole, &under.parts));
            let torn = self.torn(&x, &own, &body) + under.torn(&below, &low, &body);
            let below = low;
            let (mut cloth, mut bare, mut hits) = (0, 0, Vec::new());
            for t in &self.triangles {
                let c = t.map(|v| x[v as usize]);
                below.crossing(c, u16::MAX, &mut hits);
                cloth += hits.len();
                body.crossing(c, t.iter().fold(0, |m, v| m | self.parts[*v as usize]), &mut hits);
                bare += hits.iter().filter(|h| !gone[h.0 as usize]).count();
            }
            [cloth, bare, torn]
        };
        let mut found = vec![[0; 3]; poses.len()];
        let each = poses.len().div_ceil(WORKERS).max(1);
        std::thread::scope(|s| {
            for (some, out) in poses.chunks(each).zip(found.chunks_mut(each)) {
                let one = &one;
                s.spawn(move || some.iter().zip(out).for_each(|(p, f)| *f = one(p)));
            }
        });
        let failed = poses.iter().zip(&found).filter(|(_, f)| f.iter().sum::<usize>() > 0).map(|(p, _)| p.name.clone()).collect();
        ([0, 1, 2].map(|k| found.iter().map(|f| f[k]).sum()), failed)
    }

    /// Clearances fall off gently round a raised point.
    fn even(&mut self, half: usize) {
        let shell = Shell::new(&self.layer, self.clearance[..half].to_vec(), self.parts[..half].to_vec());
        for _ in 0..12 {
            for v in 0..half {
                let most = shell.beside(v).iter().map(|u| self.clearance[*u as usize]).fold(0.0f32, f32::max) - 4.0 * SLOPE;
                if self.clearance[v] < most {
                    let up = most - self.clearance[v];
                    self.clearance[v] += up;
                    self.clearance[v + half] += up;
                }
            }
        }
    }

    pub fn check(&mut self, w: &Wearer, poses: &[Posed]) -> Found {
        let covered = self.start(w);
        self.run(w, poses, &covered, false)
    }

    /// Raises clearances until the body stays inside the garment in every pose, up to `most_mm`.
    pub fn fit(&mut self, w: &Wearer, poses: &[Posed], rounds: usize, most_mm: f32, mut say: impl FnMut(usize, &Found, f32)) -> bool {
        let covered = self.start(w);
        for round in 0..rounds {
            let mut raised = false;
            let f = self.run(w, poses, &covered, true);
            say(round, &f, self.clearance.iter().copied().fold(0.0f32, f32::max) * 1000.0);
            if f.failed.is_empty() {
                return true;
            }
            let mut left = f.failed;
            for _ in 0..8 {
                self.cap(most_mm / 1000.0);
                let some: Vec<Posed> = poses.iter().filter(|p| left.contains(&p.name)).map(|p| Posed { name: p.name.clone(), skin: p.skin.clone() }).collect();
                let f = self.run(w, &some, &covered, true);
                if f.failed.is_empty() {
                    break;
                }
                raised = true;
                left = f.failed;
            }
            self.cap(most_mm / 1000.0);
            if !raised && round > 1 {
                break;
            }
        }
        false
    }

    fn cap(&mut self, most: f32) {
        let half = self.points.len() / 2;
        for v in 0..half {
            let over = self.clearance[v] - most;
            if over > 0.0 {
                self.clearance[v] -= over;
                self.clearance[v + half] -= over;
            }
        }
    }
}
