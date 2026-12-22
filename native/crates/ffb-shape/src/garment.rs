//! A draped garment made into one a character can wear in any app: two layers with a thickness between them, skin
//! weights read from the nearest body surface and smoothed over the cloth, and a clearance per point. `check` runs
//! it through poses with `settle` and counts where the body shows through; `fit` raises the clearances until it
//! does not, or says that it cannot.

use std::collections::HashMap;

use ffb_body::{ik, measure, skin, Body};
use glam::{Mat4, Quat, Vec3, Vec4};

use crate::settle::{across, answers, Shell, Surface, ARM, FORE, LEG, SHIN, TRUNK};

const SMOOTH: usize = 14;
const LOOSE: usize = 90;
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
}

#[derive(Debug, Clone, Default)]
pub struct Found {
    pub frames: usize,
    pub crossings: usize,
    pub worst: usize,
    pub worst_frame: String,
    pub frames_crossed: usize,
    /// Crossings where the skin that comes through is itself inside another part of the body.
    pub buried: usize,
    pub outside: usize,
    pub deepest_push: f32,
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
        let zones = body.weights.iter().map(|w| w.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map_or(TRUNK, |x| joint_zone[x.0 as usize])).collect();
        Wearer { points: body.positions.iter().map(metres).collect(), triangles: body.triangles.clone(), weights: body.weights.clone(), zones, across: across(&body.triangles), rest: frames_of(body, None, [0.0; 3]), joint_zone }
    }

    /// Skin matrices of a body pose (rotations relative to rest and a whole-body offset in millimetres).
    pub fn pose(&self, body: &Body, name: &str, pose: &std::collections::BTreeMap<String, [f32; 4]>, offset: [f32; 3]) -> Posed {
        Posed { name: name.into(), skin: frames_of(body, Some(pose), offset).iter().zip(&self.rest).map(|(m, r)| *m * r.inverse()).collect() }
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
fn dress(w: &Wearer, points: &[Vec3], out: &[Vec3], shell: &Shell) -> Vec<[(u16, f32); 4]> {
    let mid: Vec<(Vec3, Vec3)> = w.triangles.iter().map(|t| { let p = t.map(|v| w.points[v as usize]); ((p[0] + p[1] + p[2]) / 3.0, (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero()) }).collect();
    let joints = w.rest.len();
    let mut table = vec![0.0f32; points.len() * joints];
    let mut away = vec![0.0f32; points.len()];
    for (v, (p, n)) in points.iter().zip(out).enumerate() {
        let near = mid.iter().enumerate().map(|(f, (m, k))| (f, m.distance(*p) + 0.06 * (1.0 - n.dot(*k)))).min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |x| x.0);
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
    for round in 0..SMOOTH + LOOSE {
        let mut next = rows.clone();
        for v in 0..points.len() {
            let k = if round < SMOOTH { 0.5 } else { 0.6 * ((away[v] - 0.012) / 0.05).clamp(0.0, 1.0) };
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
pub fn from_cloth(w: &Wearer, cloth: &[[f32; 3]], triangles: &[[u32; 3]], thickness_mm: f32, clearance_mm: f32) -> Result<Garment, String> {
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
    let weights = dress(w, &points, &out, &bare);
    let parts: Vec<u16> = weights.iter().map(|r| answers(|part| w.share(r, part))).collect();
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
    g.triangles = layer.iter().map(|t| [t[0], t[2], t[1]]).chain(layer.iter().map(|t| t.map(|v| v + c))).collect();
    g.triangles.extend(rim.iter().flat_map(|(a, b)| [[*a, *b, b + c], [*a, b + c, a + c]]));
    g.layer = layer;
    Ok(g)
}

impl Garment {
    /// The settle data of both layers.
    pub fn shell_of(&self) -> Shell {
        self.shell(true)
    }

    fn shell(&self, thick: bool) -> Shell {
        let n = self.points.len() / 2;
        if thick {
            Shell::new(&self.triangles, self.clearance.clone(), self.parts.clone())
        } else {
            Shell::new(&self.layer, self.clearance[..n].to_vec(), self.parts[..n].to_vec())
        }
    }

    /// The garment on a posed body: skinned, then moved clear of it.
    pub fn worn(&self, shell: &Shell, body: &Surface, m: &[Mat4], thick: bool) -> Vec<Vec3> {
        let n = if thick { self.points.len() } else { self.points.len() / 2 };
        let mut x = skinned(&self.points[..n], &self.weights[..n], m);
        shell.settle(body, &mut x);
        x
    }

    /// Runs the poses. With `raise`, clearances grow where the body came through.
    fn run(&mut self, w: &Wearer, poses: &[Posed], thick: bool, raise: bool) -> Found {
        let mut found = Found { frames: poses.len(), ..Found::default() };
        let half = self.points.len() / 2;
        let mut shell = self.shell(thick);
        let triangles = if thick { self.triangles.clone() } else { self.layer.clone() };
        let mut hits = Vec::new();
        for pose in poses {
            let skin = skinned(&w.points, &w.weights, &pose.skin);
            let body = Surface::new(&skin, &w.triangles, &w.across, &w.zones);
            let x = self.worn(&shell, &body, &pose.skin, thick);
            let mut here = 0;
            let mut grow: Vec<u32> = Vec::new();
            for t in &triangles {
                let mask = t.iter().fold(0, |m, v| m | self.parts[*v as usize]);
                body.crossing(t.map(|v| x[v as usize]), mask, &mut hits);
                for f in &hits {
                    let own = w.triangles[*f as usize];
                    let zone = own.iter().fold(0, |m, v| m | w.zones[*v as usize]);
                    let mid = own.iter().map(|v| skin[*v as usize]).sum::<Vec3>() / 3.0;
                    if body.nearest(mid, !zone).is_some_and(|(d, _, _)| d < 0.0) {
                        found.buried += 1;
                        continue;
                    }
                    here += 1;
                    grow.extend(t);
                }
            }
            if here > 0 {
                found.frames_crossed += 1;
                found.crossings += here;
                if here > found.worst {
                    found.worst = here;
                    found.worst_frame = pose.name.clone();
                }
            }
            if raise && !grow.is_empty() {
                grow.sort_unstable();
                grow.dedup();
                for v in grow {
                    let v = v as usize % half;
                    self.clearance[v] += STEP_UP;
                    self.clearance[v + half] += STEP_UP;
                }
                self.even(half);
                shell = self.shell(thick);
            }
        }
        found
    }

    /// Clearances fall off gently round a raised point.
    fn even(&mut self, half: usize) {
        let shell = self.shell(false);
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
        self.run(w, poses, true, false)
    }

    /// Raises clearances until the body stays inside the garment in every pose, up to `most_mm`.
    pub fn fit(&mut self, w: &Wearer, poses: &[Posed], rounds: usize, most_mm: f32, mut say: impl FnMut(usize, &Found, f32)) -> bool {
        for round in 0..rounds {
            let f = self.run(w, poses, false, true);
            let most = self.clearance.iter().copied().fold(0.0f32, f32::max) * 1000.0;
            say(round, &f, most);
            if f.crossings == 0 {
                return true;
            }
            let half = self.points.len() / 2;
            for v in 0..half {
                let over = self.clearance[v] - most_mm / 1000.0;
                if over > 0.0 {
                    self.clearance[v] -= over;
                    self.clearance[v + half] -= over;
                }
            }
        }
        false
    }
}
