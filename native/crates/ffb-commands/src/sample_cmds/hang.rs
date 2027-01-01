//! The shape a loose panel has on the body before the drape. Below the chest line cloth hangs straight down from
//! the widest part above it, and what is left of its width stands out at the sides, as it does on a person; laid
//! round the body at one distance it would stand off the waist like a belly.

use std::f64::consts::TAU;

use super::info::{arc_total, hull, outset, radii_about, Info, RING_N};

const STEP: f64 = 6.0;
const NEAR: f64 = 7.0;
const ROUND_SHARE: f64 = 0.65;

type Flat = [f64; 2];

fn stretched(pts: &[Flat], c: Flat, k: Flat) -> Vec<Flat> {
    pts.iter().map(|p| [c[0] + (p[0] - c[0]) * k[0], c[1] + (p[1] - c[1]) * k[1]]).collect()
}

/// How far an outline has to be stretched along one axis, `most` at the most, to be `target` round.
fn reach(pts: &[Flat], c: Flat, axis: usize, target: f64, most: f64) -> f64 {
    let (mut lo, mut hi) = (1.0, most.max(1.0));
    for _ in 0..12 {
        let mid = 0.5 * (lo + hi);
        let k = if axis == 0 { [mid, 1.0] } else { [1.0, mid] };
        if arc_total(&stretched(pts, c, k)) < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// `base` let out by `d` all round, counted in its girth: a share of it evenly, the rest to the sides as far as
/// `room` from the body's middle, where an arm hangs, and what is left then to the front and the back.
pub fn loose(base: &[Flat], c: Flat, d: f64, room: f64) -> Vec<Flat> {
    let half = |p: &[Flat]| p.iter().map(|q| (q[0] - c[0]).abs()).fold(1.0, f64::max);
    let even = d.min(NEAR.max(ROUND_SHARE * d)).min((room - half(base)).max(NEAR));
    let pts = outset(base, c, even);
    if d - even < 0.5 {
        return pts;
    }
    let target = arc_total(base) + TAU * d;
    let wide = stretched(&pts, c, [reach(&pts, c, 0, target, (room / half(&pts)).min(4.0)), 1.0]);
    if arc_total(&wide) > target - 2.0 {
        return wide;
    }
    stretched(&wide, c, [1.0, reach(&wide, c, 1, target, 4.0)])
}

/// What a garment hangs from at each height under its top: the outline of everything above, looked down on.
pub struct Hang {
    top: f64,
    plumb: Vec<Vec<Flat>>,
}

impl Hang {
    pub fn new(info: &Info, top: f64, bottom: f64) -> Hang {
        let mut plumb: Vec<Vec<Flat>> = Vec::new();
        let mut y = top;
        loop {
            let mut pts = info.ring_pts(y, 0.0);
            pts.extend(plumb.last().into_iter().flatten().copied());
            plumb.push(hull(&mut pts));
            if y <= bottom {
                break;
            }
            y -= STEP;
        }
        Hang { top, plumb }
    }

    /// The panels' shape at a height where the garment is `girth` round, over the body's outline there.
    pub fn at(&self, info: &Info, y: f64, ring_y: f64, girth: f64) -> Vec<Flat> {
        let ring = info.ring(ring_y);
        let f = ((self.top - y) / STEP).clamp(0.0, (self.plumb.len() - 1) as f64);
        let (i, w) = (f.floor() as usize, f.fract());
        let (a, b) = (radii_about(&self.plumb[i], ring.c), radii_about(&self.plumb[(i + 1).min(self.plumb.len() - 1)], ring.c));
        let plumb: Vec<f64> = (0..RING_N).map(|k| (a[k] + (b[k] - a[k]) * w).max(ring.r[k])).collect();
        let shape = |t: f64| -> Vec<Flat> {
            (0..RING_N)
                .map(|k| {
                    let (r, th) = (ring.r[k] + (plumb[k] - ring.r[k]) * t, TAU * k as f64 / RING_N as f64);
                    [ring.c[0] + r * th.sin(), ring.c[1] + r * th.cos()]
                })
                .collect()
        };
        let full = shape(1.0);
        let spare = (girth - arc_total(&full)) / TAU;
        if spare >= NEAR {
            return loose(&full, ring.c, spare, info.room(y));
        }
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..10 {
            let mid = 0.5 * (lo + hi);
            if arc_total(&shape(mid)) + TAU * NEAR < girth {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        outset(&shape(lo), ring.c, NEAR)
    }
}
