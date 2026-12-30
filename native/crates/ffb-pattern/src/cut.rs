use crate::geom::*;
use crate::{path, polygon, Point, PointKind, SeamEnd};

const STEPS: usize = 64;
const TOL: f64 = 0.1;

#[derive(Debug, Clone, Copy)]
struct Hit {
    seg: usize,
    t: f64,
    s: f64,
}

fn hits(points: &[Point], origin: V2, dir: V2) -> Vec<Hit> {
    let mut out = Vec::new();
    for i in 0..points.len() {
        let seg = path::seg(points, i);
        let f = |t: f64| cross(dir, sub(seg.at(t), origin));
        let (mut prev, mut fp) = (0.0, f(0.0));
        for k in 1..=STEPS {
            let t = k as f64 / STEPS as f64;
            let fc = f(t);
            if (fp >= 0.0) != (fc >= 0.0) {
                let (mut lo, mut hi) = (prev, t);
                for _ in 0..60 {
                    let mid = 0.5 * (lo + hi);
                    if (f(mid) >= 0.0) == (fp >= 0.0) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let tt = 0.5 * (lo + hi);
                out.push(Hit { seg: i, t: tt, s: dot(dir, sub(seg.at(tt), origin)) });
            }
            prev = t;
            fp = fc;
        }
    }
    out
}

/// The part of a segment of the whole outline that a segment of a piece is; None is the cut edge.
type Part = Option<(usize, f64, f64)>;

pub struct Cut {
    pub first: Vec<Point>,
    pub second: Vec<Point>,
    pub length: f64,
    parts: [Vec<Part>; 2],
}

impl Cut {
    /// Where a seam end on the whole outline lies on the pieces with these panel ids, in the direction it ran.
    pub fn ends(&self, end: &SeamEnd, panels: [u32; 2]) -> Vec<SeamEnd> {
        let (lo, hi) = (end.t0.min(end.t1), end.t0.max(end.t1));
        let mut out: Vec<(f64, SeamEnd)> = Vec::new();
        for (parts, panel) in self.parts.iter().zip(panels) {
            for (segment, part) in parts.iter().enumerate() {
                let Some((_, u0, u1)) = part.filter(|p| p.0 == end.segment) else { continue };
                let (a, b) = (lo.max(u0), hi.min(u1));
                if b - a > 1e-6 {
                    let at = |t: f64| ((t - u0) / (u1 - u0)).clamp(0.0, 1.0);
                    out.push((a, SeamEnd { panel, inner: None, segment, t0: at(a), t1: at(b) }));
                }
            }
        }
        out.sort_by(|x, y| x.0.total_cmp(&y.0));
        let ends = out.into_iter().map(|(_, e)| e);
        if end.t0 <= end.t1 {
            ends.collect()
        } else {
            ends.rev().map(|e| SeamEnd { t0: e.t1, t1: e.t0, ..e }).collect()
        }
    }
}

pub fn cut(outline: &[Point], from: V2, to: V2) -> Result<Cut, String> {
    let dir = unit(sub(to, from)).ok_or("the cut line has no length")?;
    if outline.len() < 3 {
        return Err("the outline needs at least 3 points".into());
    }
    let ring = path::flatten(outline, true, TOL);
    let mut found = hits(outline, from, dir);
    found.sort_by(|a, b| a.s.total_cmp(&b.s));
    let middle = 0.5 * dot(dir, sub(to, from));
    let mut best: Option<(usize, f64)> = None;
    for k in 0..found.len().saturating_sub(1) {
        let (a, b) = (found[k], found[k + 1]);
        let mid = add(from, mul(dir, 0.5 * (a.s + b.s)));
        if b.s - a.s < 1e-6 || !polygon::contains(&ring, mid) {
            continue;
        }
        let gap = if middle < a.s { a.s - middle } else if middle > b.s { middle - b.s } else { 0.0 };
        if best.is_none_or(|(_, g)| gap < g) {
            best = Some((k, gap));
        }
    }
    let (k, _) = best.ok_or("the line does not cross the panel")?;
    let (h0, h1) = (found[k], found[k + 1]);
    let mut pts = outline.to_vec();
    let mut parts: Vec<Part> = (0..pts.len()).map(|k| Some((k, 0.0, 1.0))).collect();
    let mut place = |pts: &mut Vec<Point>, h: Hit| -> usize {
        if h.t < 1e-6 {
            h.seg
        } else if h.t > 1.0 - 1e-6 {
            (h.seg + 1) % pts.len()
        } else {
            if let Some((k, a, b)) = parts[h.seg] {
                let m = a + (b - a) * h.t;
                parts[h.seg] = Some((k, a, m));
                parts.insert(h.seg + 1, Some((k, m, b)));
            }
            path::split_at(pts, h.seg, h.t)
        }
    };
    let (late, early) = if (h0.seg, h0.t) > (h1.seg, h1.t) { (h0, h1) } else { (h1, h0) };
    let j = place(&mut pts, late);
    let early = if early.seg == late.seg && late.t > 1e-6 && late.t < 1.0 - 1e-6 { Hit { t: early.t / late.t, ..early } } else { early };
    let i = place(&mut pts, early);
    let j = if early.t > 1e-6 && early.t < 1.0 - 1e-6 && j >= i { j + 1 } else { j };
    if i == j {
        return Err("the cut meets the outline at one point only".into());
    }
    let n = pts.len();
    let (i, j) = (i.min(j), i.max(j));
    let mut first: Vec<Point> = pts[i..=j].to_vec();
    let mut second: Vec<Point> = pts[j..].iter().chain(pts[..=i].iter()).cloned().collect();
    let parts = [
        parts[i..j].iter().copied().chain([None]).collect(),
        parts[j..].iter().chain(&parts[..i]).copied().chain([None]).collect(),
    ];
    for piece in [&mut first, &mut second] {
        if let Some(last) = piece.last_mut() {
            last.h_out = None;
            last.kind = PointKind::Corner;
        }
        if let Some(head) = piece.first_mut() {
            head.h_in = None;
            head.kind = PointKind::Corner;
        }
    }
    if first.len() < 3 || second.len() < 3 || n < 4 {
        return Err("the cut leaves a piece with fewer than 3 points".into());
    }
    Ok(Cut { first, second, length: h1.s - h0.s, parts })
}
