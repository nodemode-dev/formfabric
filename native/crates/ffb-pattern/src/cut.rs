use crate::geom::*;
use crate::{path, polygon, Point, PointKind};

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

pub struct Cut {
    pub first: Vec<Point>,
    pub second: Vec<Point>,
    pub length: f64,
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
    let place = |pts: &mut Vec<Point>, h: Hit| -> usize {
        if h.t < 1e-6 {
            h.seg
        } else if h.t > 1.0 - 1e-6 {
            (h.seg + 1) % pts.len()
        } else {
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
    Ok(Cut { first, second, length: h1.s - h0.s })
}
