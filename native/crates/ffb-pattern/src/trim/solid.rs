use glam::{DMat3, DVec2, DVec3, EulerRot};

/// A rigid part of a garment as it lies on the cloth: x and y along it, z out of it, in millimetres.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Solid {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub groups: Vec<SolidGroup>,
}

/// A run of triangles in one material.
#[derive(Debug, Clone, PartialEq)]
pub struct SolidGroup {
    pub first: usize,
    pub count: usize,
    pub finish: &'static str,
    pub color: [f32; 3],
    pub metal: f32,
    pub rough: f32,
    /// Cubic millimetres, for the weight.
    pub volume: f64,
}

/// What a part is made of: its colour, how metallic and how rough it is, and its weight in grams a cubic centimetre.
pub struct Finish {
    pub name: &'static str,
    pub color: [f32; 3],
    pub metal: f32,
    pub rough: f32,
    pub density: f64,
}

const fn finish(name: &'static str, color: [f32; 3], metal: f32, rough: f32, density: f64) -> Finish {
    Finish { name, color, metal, rough, density }
}

pub const FINISHES: [Finish; 16] = [
    finish("brass", [0.84, 0.66, 0.32], 1.0, 0.3, 8.4),
    finish("antique brass", [0.5, 0.38, 0.2], 1.0, 0.5, 8.4),
    finish("gold", [0.95, 0.76, 0.34], 1.0, 0.18, 8.4),
    finish("silver", [0.82, 0.82, 0.84], 1.0, 0.2, 7.8),
    finish("nickel", [0.7, 0.69, 0.66], 1.0, 0.3, 8.0),
    finish("gunmetal", [0.26, 0.27, 0.3], 1.0, 0.35, 7.8),
    finish("copper", [0.8, 0.48, 0.32], 1.0, 0.3, 8.9),
    finish("black metal", [0.06, 0.06, 0.065], 0.8, 0.4, 7.8),
    finish("plastic", [0.14, 0.14, 0.15], 0.0, 0.4, 1.2),
    finish("resin", [0.86, 0.8, 0.7], 0.0, 0.22, 1.2),
    finish("pearl", [0.93, 0.91, 0.88], 0.1, 0.15, 2.7),
    finish("horn", [0.3, 0.2, 0.13], 0.0, 0.3, 1.3),
    finish("wood", [0.55, 0.36, 0.2], 0.0, 0.6, 0.7),
    finish("leather", [0.36, 0.2, 0.11], 0.0, 0.7, 0.9),
    finish("rubber", [0.1, 0.1, 0.1], 0.0, 0.85, 1.1),
    finish("cord", [0.2, 0.18, 0.17], 0.0, 0.9, 0.6),
];

pub fn finish_named(name: &str) -> Option<&'static Finish> {
    FINISHES.iter().find(|f| f.name == name)
}

const ROUND: usize = 32;
const WIRE: usize = 12;

/// A surface of its own points, each with the way it faces.
#[derive(Default, Clone)]
pub struct Shape {
    pub p: Vec<DVec3>,
    pub n: Vec<DVec3>,
    pub t: Vec<[u32; 3]>,
}

impl Shape {
    fn put(&mut self, p: DVec3, n: DVec3) -> u32 {
        self.p.push(p);
        self.n.push(n.normalize_or(DVec3::Z));
        self.p.len() as u32 - 1
    }

    pub fn join(&mut self, other: &Shape) {
        let at = self.p.len() as u32;
        self.p.extend(&other.p);
        self.n.extend(&other.n);
        self.t.extend(other.t.iter().map(|t| t.map(|i| i + at)));
    }

    pub fn placed(mut self, turn: [f64; 3], at: DVec3) -> Shape {
        let m = DMat3::from_euler(EulerRot::ZYX, turn[2].to_radians(), turn[1].to_radians(), turn[0].to_radians());
        self.p.iter_mut().for_each(|p| *p = m * *p + at);
        self.n.iter_mut().for_each(|n| *n = m * *n);
        self
    }

    pub fn volume(&self) -> f64 {
        self.t.iter().map(|t| self.p[t[0] as usize].dot(self.p[t[1] as usize].cross(self.p[t[2] as usize])) / 6.0).sum::<f64>().abs()
    }

    /// Joins neighbouring rings of `k` points each, smooth along and round, or flat across a crease.
    fn rings(&mut self, first: u32, rings: u32, k: u32, close: bool) {
        for r in 0..if close { rings } else { rings - 1 } {
            let (a, b) = (first + r * k, first + ((r + 1) % rings) * k);
            for i in 0..k {
                let j = (i + 1) % k;
                self.t.push([a + i, b + i, b + j]);
                self.t.push([a + i, b + j, a + j]);
            }
        }
    }
}

/// A profile of (radius, height) turned round the z axis, given from the foot outward and up. Corners sharper than
/// about 35 degrees stay sharp.
pub fn turned(profile: &[[f64; 2]], sides: usize) -> Shape {
    let mut s = Shape::default();
    let pts: Vec<DVec2> = profile.iter().map(|p| DVec2::new(p[0].max(0.0), p[1])).collect();
    let face = |i: usize| {
        let d = (pts[i + 1] - pts[i]).normalize_or_zero();
        DVec2::new(d.y, -d.x)
    };
    for i in 0..pts.len().saturating_sub(1) {
        if pts[i].distance_squared(pts[i + 1]) < 1.0e-12 {
            continue;
        }
        let own = face(i);
        let smooth = |o: Option<DVec2>| o.filter(|o| o.dot(own) > 0.82).map_or(own, |o| (o + own).normalize_or(own));
        let ends = [(pts[i], smooth(i.checked_sub(1).map(face))), (pts[i + 1], smooth((i + 2 < pts.len()).then(|| face(i + 1))))];
        let first = s.p.len() as u32;
        for (q, n) in ends {
            for k in 0..sides {
                let (sn, cs) = (k as f64 / sides as f64 * std::f64::consts::TAU).sin_cos();
                s.put(DVec3::new(q.x * cs, q.x * sn, q.y), DVec3::new(n.x * cs, n.x * sn, n.y));
            }
        }
        let k = sides as u32;
        for a in 0..k {
            let b = (a + 1) % k;
            if pts[i].x > 1.0e-9 {
                s.t.push([first + a, first + b, first + k + b]);
            }
            if pts[i + 1].x > 1.0e-9 {
                s.t.push([first + a, first + k + b, first + k + a]);
            }
        }
    }
    s
}

/// A wire along a path, its section `across` wide in the plane of the cloth and `high` out of it.
pub fn wire(path: &[DVec3], across: f64, high: f64, closed: bool) -> Shape {
    let mut pts: Vec<DVec3> = Vec::new();
    for p in path {
        if pts.last().is_none_or(|l| l.distance_squared(*p) > 1.0e-8) {
            pts.push(*p);
        }
    }
    if closed && pts.len() > 2 && pts[0].distance_squared(pts[pts.len() - 1]) < 1.0e-8 {
        pts.pop();
    }
    let n = pts.len();
    let mut s = Shape::default();
    if n < 2 {
        return s;
    }
    let along = |i: usize| {
        let (a, b) = if closed { (pts[(i + n - 1) % n], pts[(i + 1) % n]) } else { (pts[i.saturating_sub(1)], pts[(i + 1).min(n - 1)]) };
        (b - a).normalize_or(DVec3::X)
    };
    let mut up = if along(0).z.abs() > 0.9 { DVec3::X } else { DVec3::Z };
    let ring = |s: &mut Shape, c: DVec3, d: DVec3, up: DVec3, k: f64, lean: f64| {
        let side = d.cross(up).normalize_or(DVec3::Y);
        let up = side.cross(d);
        for i in 0..WIRE {
            let (sn, cs) = (i as f64 / WIRE as f64 * std::f64::consts::TAU).sin_cos();
            let out = side * (cs * high) + up * (sn * across);
            s.put(c + side * (cs * across * k) + up * (sn * high * k), out * k.max(0.05) + d * lean * across.max(high));
        }
    };
    let mut count = 0u32;
    if !closed {
        let d = along(0);
        for k in [0.0, 0.6, 0.9] {
            ring(&mut s, pts[0] - d * (across.min(high) * 0.6 * (1.0 - k)), d, up, k, k - 1.0);
            count += 1;
        }
    }
    for (i, p) in pts.iter().enumerate() {
        let d = along(i);
        up = (up - d * up.dot(d)).normalize_or(up);
        ring(&mut s, *p, d, up, 1.0, 0.0);
        count += 1;
    }
    if !closed {
        let d = along(n - 1);
        for k in [0.9, 0.6, 0.0] {
            ring(&mut s, pts[n - 1] + d * (across.min(high) * 0.6 * (1.0 - k)), d, up, k, 1.0 - k);
            count += 1;
        }
    }
    s.rings(0, count, WIRE as u32, closed);
    s
}

fn area(l: &[DVec2]) -> f64 {
    (0..l.len()).map(|i| l[i].perp_dot(l[(i + 1) % l.len()])).sum::<f64>() / 2.0
}

fn within(p: DVec2, a: DVec2, b: DVec2, c: DVec2) -> bool {
    (b - a).perp_dot(p - a) >= 0.0 && (c - b).perp_dot(p - b) >= 0.0 && (a - c).perp_dot(p - c) >= 0.0
}

/// Cuts an outline with holes into triangles by clipping ears. The holes are first joined to the outline by a cut.
fn fill(outline: &[DVec2], holes: &[Vec<DVec2>]) -> (Vec<DVec2>, Vec<[usize; 3]>) {
    let mut ring: Vec<DVec2> = outline.to_vec();
    let mut order: Vec<&Vec<DVec2>> = holes.iter().collect();
    let right = |h: &[DVec2]| h.iter().map(|p| p.x).fold(f64::MIN, f64::max);
    order.sort_by(|a, b| right(b).total_cmp(&right(a)));
    for h in order {
        let start = (0..h.len()).max_by(|a, b| h[*a].x.total_cmp(&h[*b].x)).unwrap_or(0);
        let from = h[start];
        let faces = |i: usize| {
            let n = ring.len();
            let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            let (left, right) = ((b - a).perp_dot(from - a) >= 0.0, (c - b).perp_dot(from - b) >= 0.0);
            if (b - a).perp_dot(c - b) >= 0.0 { left && right } else { left || right }
        };
        let clear = |to: DVec2| {
            let rims = holes.iter().filter(|o| !std::ptr::eq(*o, h)).chain(std::iter::once(&ring));
            rims.flat_map(|l| (0..l.len()).map(move |i| (l[i], l[(i + 1) % l.len()]))).all(|(a, b)| {
                let (d, e) = (to - from, b - a);
                let det = d.perp_dot(e);
                if det.abs() < 1.0e-12 {
                    return true;
                }
                let (t, u) = ((a - from).perp_dot(e) / det, (a - from).perp_dot(d) / det);
                !(t > 1.0e-6 && t < 1.0 - 1.0e-6 && (-1.0e-9..=1.0 + 1.0e-9).contains(&u))
            })
        };
        let mut near: Vec<usize> = (0..ring.len()).collect();
        near.sort_by(|a, b| ring[*a].distance_squared(from).total_cmp(&ring[*b].distance_squared(from)));
        let Some(at) = near.into_iter().find(|i| faces(*i) && clear(ring[*i])) else { continue };
        let mut cut: Vec<DVec2> = (0..=h.len()).map(|k| h[(start + k) % h.len()]).collect();
        cut.push(ring[at]);
        let tail = ring.split_off(at + 1);
        ring.extend(cut);
        ring.extend(tail);
    }
    let mut left: Vec<usize> = (0..ring.len()).collect();
    let mut out = Vec::new();
    while left.len() > 3 {
        let m = left.len();
        let ear = (0..m).find(|&i| {
            let (a, b, c) = (ring[left[(i + m - 1) % m]], ring[left[i]], ring[left[(i + 1) % m]]);
            (b - a).perp_dot(c - b) > 1.0e-12 && left.iter().all(|&k| ring[k] == a || ring[k] == b || ring[k] == c || !within(ring[k], a, b, c))
        });
        let i = ear.unwrap_or_else(|| (0..m).find(|&i| (ring[left[i]] - ring[left[(i + m - 1) % m]]).perp_dot(ring[left[(i + 1) % m]] - ring[left[i]]).abs() < 1.0e-12).unwrap_or(0));
        let t = [left[(i + m - 1) % m], left[i], left[(i + 1) % m]];
        if ear.is_some() {
            out.push(t);
        }
        left.remove(i);
    }
    if left.len() == 3 {
        out.push([left[0], left[1], left[2]]);
    }
    (ring, out)
}

fn inset(l: &[DVec2], d: f64) -> Vec<DVec2> {
    let n = l.len();
    (0..n)
        .map(|i| {
            let (a, b) = ((l[i] - l[(i + n - 1) % n]).normalize_or_zero(), (l[(i + 1) % n] - l[i]).normalize_or_zero());
            let m = (DVec2::new(-a.y, a.x) + DVec2::new(-b.y, b.x)).normalize_or_zero();
            l[i] + m * (d / m.dot(DVec2::new(-b.y, b.x)).max(0.5))
        })
        .collect()
}

/// A flat piece cut to an outline, `depth` high, with its edges broken by `soft` and round or shaped holes through it.
pub fn plate(outline: &[DVec2], holes: &[Vec<DVec2>], depth: f64, soft: f64) -> Shape {
    let mut s = Shape::default();
    let mut outer: Vec<DVec2> = outline.to_vec();
    outer.dedup_by(|a, b| a.distance_squared(*b) < 1.0e-8);
    if outer.len() > 1 && outer[0].distance_squared(outer[outer.len() - 1]) < 1.0e-8 {
        outer.pop();
    }
    if outer.len() < 3 {
        return s;
    }
    if area(&outer) < 0.0 {
        outer.reverse();
    }
    let holes: Vec<Vec<DVec2>> = holes
        .iter()
        .filter(|h| h.len() > 2)
        .map(|h| if area(h) > 0.0 { h.iter().rev().copied().collect() } else { h.clone() })
        .collect();
    let soft = soft.clamp(0.0, depth * 0.49);
    let top: Vec<DVec2> = if soft > 0.0 { inset(&outer, soft) } else { outer.clone() };
    let (ring, tris) = fill(&top, &holes);
    for (z, up) in [(depth, true), (0.0, false)] {
        let first = s.p.len() as u32;
        ring.iter().for_each(|p| {
            s.put(p.extend(z), if up { DVec3::Z } else { DVec3::NEG_Z });
        });
        s.t.extend(tris.iter().map(|t| {
            let [a, b, c] = t.map(|i| first + i as u32);
            if up { [a, b, c] } else { [a, c, b] }
        }));
    }
    let mut walls = |loops: &[(&[DVec2], f64)]| {
        let (low, high) = (loops[0], loops[1]);
        let n = low.0.len();
        for i in 0..n {
            let j = (i + 1) % n;
            let q = [low.0[i].extend(low.1), low.0[j].extend(low.1), high.0[j].extend(high.1), high.0[i].extend(high.1)];
            let face = (q[1] - q[0]).cross(q[3] - q[0]).normalize_or_zero();
            let turn = |k: usize| {
                let (a, b, c) = (low.0[(k + n - 1) % n], low.0[k], low.0[(k + 1) % n]);
                let (d, e) = ((b - a).normalize_or_zero(), (c - b).normalize_or_zero());
                let lean = face.z;
                let m = (DVec2::new(d.y, -d.x) + DVec2::new(e.y, -e.x)).normalize_or_zero() * (1.0 - lean * lean).max(0.0).sqrt();
                if d.dot(e) > 0.82 { m.extend(lean) } else { face }
            };
            let (ni, nj) = (turn(i), turn(j));
            let k = [s.put(q[0], ni), s.put(q[1], nj), s.put(q[2], nj), s.put(q[3], ni)];
            s.t.push([k[0], k[1], k[2]]);
            s.t.push([k[0], k[2], k[3]]);
        }
    };
    if soft > 0.0 {
        walls(&[(&top, 0.0), (&outer, soft)]);
        walls(&[(&outer, soft), (&outer, depth - soft)]);
        walls(&[(&outer, depth - soft), (&top, depth)]);
    } else {
        walls(&[(&outer, 0.0), (&outer, depth)]);
    }
    for h in &holes {
        walls(&[(h, 0.0), (h, depth)]);
    }
    s
}

pub fn circle(at: DVec2, r: f64, sides: usize) -> Vec<DVec2> {
    (0..sides).map(|k| at + DVec2::from_angle(k as f64 / sides as f64 * std::f64::consts::TAU) * r).collect()
}

/// A rectangle with round corners, anticlockwise from its right side.
pub fn rounded(w: f64, h: f64, r: f64) -> Vec<DVec2> {
    let r = r.clamp(0.0, w.min(h) / 2.0);
    let steps = if r > 1.0e-6 { ((r * 4.0).ceil() as usize).clamp(2, 6) } else { 0 };
    let mut out = Vec::new();
    for (q, (x, y)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].into_iter().enumerate() {
        let c = DVec2::new(x * (w / 2.0 - r), y * (h / 2.0 - r));
        for k in 0..=steps {
            let a = (q as f64 + if steps > 0 { k as f64 / steps as f64 } else { 0.5 }) * std::f64::consts::FRAC_PI_2;
            out.push(c + DVec2::from_angle(a) * r);
        }
    }
    out
}

/// A round button or stud: a rim round a dished face, with up to eight thread holes through the dish.
pub fn disc(r: f64, depth: f64, dish: f64, holes: usize, hole: f64, spread: f64) -> Shape {
    let soft = (depth * 0.32).min(r * 0.3);
    let arc = |c: [f64; 2], a0: f64, a1: f64| -> Vec<[f64; 2]> {
        (0..=5)
            .map(|k| {
                let (sn, cs) = (a0 + (a1 - a0) * k as f64 / 5.0).to_radians().sin_cos();
                [c[0] + soft * cs, c[1] + soft * sn]
            })
            .collect()
    };
    let face = depth - dish.clamp(0.0, depth * 0.7);
    let well = if holes > 0 || dish > 0.0 { r * 0.66 } else { 0.0 };
    let mut profile = vec![[well, 0.0]];
    profile.extend(arc([r - soft, soft], -90.0, 0.0));
    profile.extend(arc([r - soft, depth - soft], 0.0, 90.0));
    if well > 0.0 {
        profile.extend([[r * 0.84, depth], [r * 0.74, depth - dish * 0.55], [well, face]]);
    } else {
        profile.push([0.0, depth]);
    }
    let mut s = turned(&profile, ROUND);
    if well > 0.0 {
        let cut: Vec<Vec<DVec2>> = (0..holes)
            .map(|k| circle(DVec2::from_angle((k as f64 + if holes == 4 { 0.5 } else { 0.0 }) / holes as f64 * std::f64::consts::TAU) * spread, hole, 12))
            .collect();
        let inner = plate(&circle(DVec2::ZERO, well, ROUND), &cut, face, 0.0);
        s.join(&inner);
    }
    s
}

pub fn ball(r: f64, squash: f64) -> Shape {
    let profile: Vec<[f64; 2]> = (0..=12)
        .map(|k| {
            let (sn, cs) = (k as f64 / 12.0 * std::f64::consts::PI - std::f64::consts::FRAC_PI_2).sin_cos();
            [r * cs, r * squash * (1.0 + sn)]
        })
        .collect();
    turned(&profile, ROUND)
}

/// Rounds a path of corners into a smooth one (Catmull-Rom), for hooks and bent wire.
pub fn eased(path: &[DVec3], closed: bool) -> Vec<DVec3> {
    let n = path.len();
    if n < 3 {
        return path.to_vec();
    }
    let at = |i: i64| if closed { path[i.rem_euclid(n as i64) as usize] } else { path[i.clamp(0, n as i64 - 1) as usize] };
    let mut out = Vec::new();
    for i in 0..if closed { n } else { n - 1 } as i64 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for k in 0..6 {
            let t = k as f64 / 6.0;
            out.push(0.5 * ((2.0 * b) + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t + (3.0 * b - a - 3.0 * c + d) * t * t * t));
        }
    }
    if !closed {
        out.push(path[n - 1]);
    }
    out
}
