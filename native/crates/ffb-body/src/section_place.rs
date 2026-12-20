use crate::math::V3;
use crate::measure::Slicer;

#[derive(Debug, Clone, PartialEq)]
pub struct HalfLoops {
    pub y: f32,
    pub front: Vec<[f32; 2]>,
    pub back: Vec<[f32; 2]>,
    pub mid_z: f32,
}

fn length(line: &[[f32; 2]]) -> f32 {
    line.windows(2).map(|w| ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt()).sum()
}

impl HalfLoops {
    pub fn front_length(&self) -> f32 {
        length(&self.front)
    }

    pub fn back_length(&self) -> f32 {
        length(&self.back)
    }
}

pub fn half_loops(slicer: &Slicer, y: f32) -> Option<HalfLoops> {
    let hull = slicer.torso_loop(y)?.pts;
    if hull.len() < 3 {
        return None;
    }
    let (lo, hi) = hull.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
    let mid = 0.5 * (lo + hi);
    let n = hull.len();
    let mut cuts: Vec<(usize, [f32; 2])> = Vec::new();
    for i in 0..n {
        let (a, b) = (hull[i], hull[(i + 1) % n]);
        if (a[1] - mid) * (b[1] - mid) < 0.0 || (a[1] == mid && b[1] != mid) {
            let t = (mid - a[1]) / (b[1] - a[1]);
            cuts.push((i, [a[0] + (b[0] - a[0]) * t, mid]));
        }
    }
    if cuts.len() < 2 {
        return None;
    }
    let (c0, c1) = (cuts[0], cuts[cuts.len() - 1]);
    let walk = |from: (usize, [f32; 2]), to: (usize, [f32; 2])| -> Vec<[f32; 2]> {
        let mut out = vec![from.1];
        let mut i = (from.0 + 1) % n;
        let stop = (to.0 + 1) % n;
        let mut guard = 0;
        while i != stop && guard <= n {
            out.push(hull[i]);
            i = (i + 1) % n;
            guard += 1;
        }
        out.push(to.1);
        out
    };
    let mut first = walk(c0, c1);
    let mut second = walk(c1, c0);
    let side = |l: &[[f32; 2]]| l.iter().map(|p| p[1] - mid).sum::<f32>();
    if side(&first) < side(&second) {
        std::mem::swap(&mut first, &mut second);
    }
    for line in [&mut first, &mut second] {
        if line.first().map(|p| p[0]) > line.last().map(|p| p[0]) {
            line.reverse();
        }
    }
    Some(HalfLoops { y, front: first, back: second, mid_z: mid })
}

pub fn walk(line: &[[f32; 2]], centre: [f32; 2], s: f32) -> ([f32; 2], [f32; 2]) {
    let outward = |p: [f32; 2], t: [f32; 2]| {
        let mut nrm = [t[1], -t[0]];
        if nrm[0] * (p[0] - centre[0]) + nrm[1] * (p[1] - centre[1]) < 0.0 {
            nrm = [-nrm[0], -nrm[1]];
        }
        nrm
    };
    let unit = |a: [f32; 2], b: [f32; 2]| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-6);
        [d[0] / l, d[1] / l]
    };
    let n = line.len();
    if n < 2 {
        return (line.first().copied().unwrap_or(centre), [0.0, 1.0]);
    }
    if s <= 0.0 {
        let t = unit(line[1], line[0]);
        let p = [line[0][0] + t[0] * -s, line[0][1] + t[1] * -s];
        return (p, outward(line[0], unit(line[0], line[1])));
    }
    let mut left = s;
    for w in line.windows(2) {
        let seg = ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt();
        if left <= seg && seg > 0.0 {
            let f = left / seg;
            let p = [w[0][0] + (w[1][0] - w[0][0]) * f, w[0][1] + (w[1][1] - w[0][1]) * f];
            return (p, outward(p, unit(w[0], w[1])));
        }
        left -= seg;
    }
    let t = unit(line[n - 2], line[n - 1]);
    let p = [line[n - 1][0] + t[0] * left, line[n - 1][1] + t[1] * left];
    (p, outward(line[n - 1], t))
}

pub fn topology_hash(triangles: &[[u32; 3]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |v: u64| {
        for b in v.to_le_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    eat(triangles.len() as u64);
    for t in triangles.iter().step_by((triangles.len() / 4096).max(1)) {
        for v in t {
            eat(u64::from(*v));
        }
    }
    h
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn closest(p: V3, a: V3, b: V3, c: V3) -> [f32; 3] {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return [1.0 - v, v, 0.0];
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [1.0 - w, 0.0, w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [0.0, 1.0 - w, w];
    }
    let denom = 1.0 / (va + vb + vc);
    let (v, w) = (vb * denom, vc * denom);
    [1.0 - v - w, v, w]
}

fn corners(pos: &[V3], t: [u32; 3]) -> Option<[V3; 3]> {
    Some([*pos.get(t[0] as usize)?, *pos.get(t[1] as usize)?, *pos.get(t[2] as usize)?])
}

fn mix(c: [V3; 3], bary: [f32; 3]) -> V3 {
    let mut out = [0.0; 3];
    for (k, o) in out.iter_mut().enumerate() {
        *o = c[0][k] * bary[0] + c[1][k] * bary[1] + c[2][k] * bary[2];
    }
    out
}

fn normal(c: [V3; 3]) -> V3 {
    let n = cross(sub(c[1], c[0]), sub(c[2], c[0]));
    let l = dot(n, n).sqrt().max(1e-12);
    [n[0] / l, n[1] / l, n[2] / l]
}

pub fn bind(pos: &[V3], triangles: &[[u32; 3]], p: V3) -> Option<(u32, [f32; 3], f32)> {
    let mut best: Option<(f32, u32, [f32; 3], f32)> = None;
    for (i, t) in triangles.iter().enumerate() {
        let Some(c) = corners(pos, *t) else { continue };
        let bary = closest(p, c[0], c[1], c[2]);
        let q = mix(c, bary);
        let d = sub(p, q);
        let dist = dot(d, d);
        if best.as_ref().is_none_or(|b| dist < b.0) {
            best = Some((dist, i as u32, bary, dot(d, normal(c))));
        }
    }
    best.map(|(_, t, bary, off)| (t, bary, off))
}

pub fn resolve(pos: &[V3], triangles: &[[u32; 3]], triangle: u32, bary: [f32; 3], offset: f32) -> Option<V3> {
    let c = corners(pos, *triangles.get(triangle as usize)?)?;
    let q = mix(c, bary);
    let n = normal(c);
    Some([q[0] + n[0] * offset, q[1] + n[1] * offset, q[2] + n[2] * offset])
}
