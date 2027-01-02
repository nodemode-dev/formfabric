//! Trousers and shorts: a front and a back per leg, cut from the waist, hip and leg girths, joined by side seams,
//! inseams and the rise. Above the crotch a panel is placed on the torso's ring, below it on its own leg's.

use serde_json::json;

use super::draft::{bez_poly, d2,finish_panel, seam, span, Builder, Draft, Kind, PanelDraft, P2};
use super::info::{dist2, Info, RING_N};

const WAIST_EASE: f64 = 2.0;
const HIP_EASE: f64 = 56.0;
const CROTCH_DROP: f64 = 5.0;
const BACK_RISE: f64 = 22.0;
const TURN: f64 = 45.0;
const NEAR: f64 = 9.0;

/// How a leg panel lies on the body: its leg (+1 the wearer's left), its inner and outer edge by height, and the
/// leg's finished girth by height.
#[derive(Clone)]
pub struct Leg {
    pub sign: f64,
    pub inner: Vec<P2>,
    pub outer: Vec<P2>,
    pub girth: Vec<P2>,
    pub crotch: f64,
}

fn across(edge: &[P2], y: f64) -> f64 {
    let Some(first) = edge.first() else { return 0.0 };
    if y >= first[1] {
        return first[0];
    }
    for w in edge.windows(2) {
        if y >= w[1][1] {
            let t = (w[0][1] - y) / (w[0][1] - w[1][1]).max(1e-9);
            return w[0][0] + (w[1][0] - w[0][0]) * t;
        }
    }
    edge[edge.len() - 1][0]
}

/// The point `share` of the way along a ring from angle `from` to `to` (0 the front, a quarter turn the left).
fn along(pts: &[[f64; 2]], from: f64, to: f64, share: f64) -> [f64; 2] {
    let n = 64;
    let at = |k: usize| {
        let turn = (from + (to - from) * k as f64 / n as f64).rem_euclid(1.0) * RING_N as f64;
        let (i, w) = (turn.floor() as usize % RING_N, turn.fract());
        let (a, b) = (pts[i], pts[(i + 1) % RING_N]);
        [a[0] + (b[0] - a[0]) * w, a[1] + (b[1] - a[1]) * w]
    };
    let line: Vec<[f64; 2]> = (0..=n).map(at).collect();
    let total: f64 = line.windows(2).map(|w| dist2(w[0], w[1])).sum();
    let mut left = share.clamp(0.0, 1.0) * total;
    for w in line.windows(2) {
        let l = dist2(w[0], w[1]);
        if left <= l {
            let t = if l < 1e-9 { 0.0 } else { left / l };
            return [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t];
        }
        left -= l;
    }
    line[n]
}

/// Where a panel point goes on the body before the seams close.
pub fn place(info: &Info, p: &PanelDraft, leg: &Leg, q: P2) -> [f64; 3] {
    let y = p.y0 + q[1];
    let x = q[0] * leg.sign * if p.back { -1.0 } else { 1.0 };
    let (inner, outer) = (across(&leg.inner, q[1]), across(&leg.outer, q[1]));
    let quarter = 0.25 * leg.sign;
    let torso = {
        let share = (x / outer.max(1.0)).clamp(0.0, 1.0);
        let pts = info.ring_pts(y.max(leg.crotch), NEAR);
        if p.back { along(&pts, 0.5, 0.5 - quarter, share) } else { along(&pts, 0.0, quarter, share) }
    };
    let limb = {
        let share = ((x - inner) / (outer - inner).max(1.0)).clamp(0.0, 1.0);
        let bare = info.leg_ring(leg.sign, y);
        let around: f64 = (0..RING_N).map(|k| dist2(bare[k], bare[(k + 1) % RING_N])).sum();
        let d = ((across(&leg.girth, q[1]) - around) / std::f64::consts::TAU).clamp(NEAR, 80.0);
        let pts = info.leg_ring_pts(leg.sign, y, d);
        if p.back { along(&pts, -quarter, -quarter - 0.5 * leg.sign, share) } else { along(&pts, -quarter, quarter, share) }
    };
    let t = ((y - (leg.crotch - 5.0)) / TURN).clamp(0.0, 1.0);
    let t = t * t * (3.0 - 2.0 * t);
    [limb[0] + (torso[0] - limb[0]) * t, y, limb[1] + (torso[1] - limb[1]) * t]
}

struct Cut {
    waist: f64,
    hip: f64,
    fork: f64,
    raise: f64,
    hip_drop: f64,
    crotch_drop: f64,
    hem_drop: f64,
    hem: f64,
}

/// One panel drawn from the centre line (x = 0) out to the side.
fn panel(c: &Cut, name: &str, back: bool, sign: f64, y0: f64, crotch: f64, girth: &[P2]) -> PanelDraft {
    let mid = 0.5 * (c.hip - c.fork);
    let (in_hem, out_hem) = ([mid - 0.5 * c.hem, c.hem_drop], [mid + 0.5 * c.hem, c.hem_drop]);
    let fork = [-c.fork, c.crotch_drop];
    let depth = c.hip_drop - c.crotch_drop;
    let mut bd = Builder::start(in_hem);
    bd.line_to("hem", out_hem);
    let turns = [out_hem, [c.hip, c.crotch_drop], [c.hip, c.hip_drop], [c.waist, 0.0]];
    let mut side: Vec<P2> = vec![out_hem];
    for w in turns.windows(2) {
        let n = (d2(w[0], w[1]) / 60.0).ceil().max(1.0) as usize;
        side.extend((1..=n).map(|k| { let t = k as f64 / n as f64; [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t] }));
    }
    bd.curve("side", &side, false);
    bd.line_to("waist", [0.0, c.raise]);
    let bend = bez_poly([[0.0, c.hip_drop], [0.0, c.hip_drop - 0.62 * depth], [-0.38 * c.fork, c.crotch_drop], fork], 6);
    let mut rise: Vec<P2> = vec![[0.0, c.raise]];
    rise.extend(bend.iter().copied());
    bd.curve("rise", &rise, false);
    bd.close_line("inseam");
    let mut p = finish_panel(name, Kind::Leg, back, bd.finish(), y0, Vec::new());
    let mut inner: Vec<P2> = vec![[0.0, c.hip_drop]];
    inner.extend(bend.iter().copied());
    inner.push(in_hem);
    let outer = vec![[c.waist, 0.0], [c.hip, c.hip_drop], [c.hip, c.crotch_drop], out_hem];
    p.leg = Some(Leg { sign, inner, outer, girth: girth.to_vec(), crotch });
    if (sign < 0.0) != back {
        p.mirror_x(0.0);
    }
    p
}

pub fn draft(info: &Info, long: bool) -> Draft {
    let w = info.measure("waist").max(450.0);
    let h = info.measure("hip").max(700.0);
    let y0 = info.y_waist - 4.0;
    let crotch = info.y_crotch - CROTCH_DROP;
    let knee = info.y_knee.min(crotch - 150.0);
    let hem_y = if long { info.y_floor + 70.0 } else { crotch - 0.45 * (crotch - knee) };
    let around = |y: f64| {
        let r = info.leg_ring(1.0, y);
        (0..RING_N).map(|k| dist2(r[k], r[(k + 1) % RING_N])).sum::<f64>()
    };
    let thigh = around(crotch - 10.0);
    let hip = (h + HIP_EASE) / 4.0;
    let forks = (thigh + 64.0 - 2.0 * hip).clamp(0.10 * h, 0.22 * h);
    let top = 2.0 * hip + forks;
    let widest = (0..=20)
        .map(|k| hem_y + 0.55 * (crotch - hem_y) * k as f64 / 20.0)
        .map(|y| {
            let t = (crotch - y) / (crotch - hem_y).max(1.0);
            top + (around(y) + if long { 48.0 } else { 40.0 } - top) / t
        })
        .fold(0.0f64, f64::max);
    let hem = widest.max(if long { 370.0 } else { 0.0 }).min(0.98 * top);
    let cut = |back: bool| Cut {
        waist: (w + WAIST_EASE) / 4.0,
        hip,
        fork: forks * if back { 0.66 } else { 0.34 },
        raise: if back { BACK_RISE } else { 0.0 },
        hip_drop: (info.y_hip - y0).min(-80.0),
        crotch_drop: crotch - y0,
        hem_drop: hem_y - y0,
        hem: hem * 0.5 + if back { 8.0 } else { -8.0 },
    };
    let girth = [[4.0 * hip, 0.0], [2.0 * hip + forks, crotch - y0], [hem, hem_y - y0]];
    let noun = if long { "Trousers" } else { "Shorts" };
    let (f, b) = (cut(false), cut(true));
    let mk = |back: bool, sign: f64| panel(if back { &b } else { &f }, &format!("{noun} {} {}", if back { "Back" } else { "Front" }, if sign > 0.0 { "L" } else { "R" }), back, sign, y0, crotch, &girth);
    let panels = vec![mk(false, 1.0), mk(false, -1.0), mk(true, 1.0), mk(true, -1.0)];
    let pair = |name: &str, run: &str, a: usize, b: usize| seam(name, vec![span(a, run)], vec![span(b, run)], false);
    let seams = vec![
        pair("side L", "side", 0, 2),
        pair("side R", "side", 1, 3),
        pair("inseam L", "inseam", 0, 2),
        pair("inseam R", "inseam", 1, 3),
        pair("centre front", "rise", 0, 1),
        pair("centre back", "rise", 2, 3),
    ];
    let report = json!({"waist": w, "hip": h, "thigh": thigh, "leg_girth": 2.0 * hip + forks, "hem": hem, "hem_y": hem_y, "crotch_y": crotch, "waist_y": y0});
    Draft { title: if long { "Straight Trousers".into() } else { "Shorts".into() }, panels, seams, report, circles: false, extra: Default::default() }
}
