use glam::DVec3;

use super::draft::{d2, Draft, Kind, PanelDraft, P2};
use super::hang::{loose, Hang};
use super::info::{add, arc_total, at_arc, len, lerp, mul, sub, Info, MARCH, RING_N, V};

const SUPPORT: f64 = 90.0;
const MIN_D: f64 = 7.0;
const ROOT_AXIAL: f64 = 6.0;
/// How far down a sleeve that passes the elbow lies round the arm itself, bend and all, as a share of its length.
const ON_ARM: f64 = 0.35;
/// How far to either side of the elbow its bend is shared out, in millimetres.
const ELBOW: f64 = 60.0;
/// How far apart round the body the heights of a panel are worked out, in millimetres.
const COLUMN: f64 = 10.0;
/// The end of a band that goes once round: one step further is its start again.
const ALMOST: f64 = 0.999;
/// How far off the panel under it a patch is laid, in millimetres, and the step its slope is read from.
const LAID: f64 = 3.0;
const SLOPE: f64 = 4.0;

struct Loft {
    sign: f64,
    table: Vec<V>,
    centre: V,
    a: V,
    b: V,
    radius: f64,
    cap_x: Vec<f64>,
    cap_y: Vec<f64>,
    cap_f: Vec<f64>,
    bw: f64,
    hw: f64,
    ls: f64,
    pub cuff: f64,
}

pub struct Fitter<'a> {
    info: &'a Info,
    draft: &'a Draft,
    hangs: Vec<Option<Hang>>,
    climbs: Vec<Option<Climb>>,
    corr: Vec<Vec<(P2, V)>>,
    lofts: Vec<Option<Loft>>,
}

fn at_frac(poly: &[P2], tau: f64) -> P2 {
    let total: f64 = poly.windows(2).map(|w| d2(w[0], w[1])).sum();
    let mut left = tau.clamp(0.0, 1.0) * total;
    for w in poly.windows(2) {
        let l = d2(w[0], w[1]);
        if left <= l || l < 1e-12 {
            let t = if l < 1e-12 { 0.0 } else { left / l };
            return [w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t];
        }
        left -= l;
    }
    poly[poly.len() - 1]
}

fn interp_table(xs: &[f64], ys: &[f64], x: f64) -> f64 {
    if x <= xs[0] {
        return ys[0];
    }
    for i in 1..xs.len() {
        if x <= xs[i] {
            let t = (x - xs[i - 1]) / (xs[i] - xs[i - 1]).max(1e-12);
            return ys[i - 1] + (ys[i] - ys[i - 1]) * t;
        }
    }
    ys[ys.len() - 1]
}

/// How high a panel reaches above the chest line, by how far it goes round the body and up it.
struct Climb {
    from: f64,
    rows: Vec<Vec<f64>>,
}

impl Climb {
    fn at(&self, q: P2) -> f64 {
        let mix = |list: &dyn Fn(usize) -> f64, last: usize, f: f64| {
            let f = f.clamp(0.0, last as f64);
            let i = (f.floor() as usize).min(last.saturating_sub(1));
            let w = f - i as f64;
            list(i) * (1.0 - w) + list((i + 1).min(last)) * w
        };
        let up = |k: usize| mix(&|i| self.rows[k][i], self.rows[k].len() - 1, q[1] / MARCH);
        mix(&up, self.rows.len() - 1, (q[0] - self.from) / COLUMN)
    }
}

/// The middle of an arm with its elbow rounded off, as a sleeve goes round it: on a sharp bend the rings of cloth on
/// the inside would lie through each other.
fn eased(arm: &super::info::Arm, t: f64) -> (V, V, V) {
    let near = [-1.0, -0.5, 0.0, 0.5, 1.0].map(|k| arm.along(t + k * ELBOW));
    let mean = |pick: fn(&(V, V, V)) -> V| mul(near.iter().fold([0.0; 3], |s, a| add(s, pick(a))), 1.0 / near.len() as f64);
    let unit = |v: V| mul(v, 1.0 / len(v).max(1e-9));
    (mean(|a| a.0), unit(mean(|a| a.1)), unit(mean(|a| a.2)))
}

impl<'a> Fitter<'a> {
    pub fn new(info: &'a Info, draft: &'a Draft) -> Fitter<'a> {
        let n = draft.panels.len();
        let hangs = draft
            .panels
            .iter()
            .map(|p| {
                let bottom = p.pts.iter().map(|q| q.p[1]).fold(0.0, f64::min);
                (!p.side_sum.is_empty() && matches!(p.kind, Kind::Bodice | Kind::Skirt)).then(|| Hang::new(info, p.y0, p.y0 + bottom))
            })
            .collect();
        let mut f = Fitter { info, draft, hangs, climbs: Vec::new(), corr: vec![Vec::new(); n], lofts: (0..n).map(|_| None).collect() };
        f.climbs = draft.panels.iter().map(|p| p.march.then(|| f.climb(p))).collect();
        f.build_corrections();
        for i in 0..n {
            if draft.panels[i].kind == Kind::Sleeve {
                f.lofts[i] = f.build_loft(i);
            }
        }
        f
    }

    fn climb(&self, p: &PanelDraft) -> Climb {
        let xs = p.pts.iter().map(|q| q.p[0]);
        let (from, to) = xs.fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
        let top = p.pts.iter().map(|q| q.p[1]).fold(0.0, f64::max) + MARCH;
        let columns = ((to - from) / COLUMN).ceil().max(1.0) as usize;
        let rows = (0..=columns).map(|k| self.info.march(p.y0, top, from + k as f64 * COLUMN, p.back, &|v| self.d_at(p, v))).collect();
        Climb { from, rows }
    }

    pub fn cuff_axial(&self, pi: usize) -> Option<f64> {
        self.lofts[pi].as_ref().map(|l| l.cuff)
    }

    fn girth(&self, p: &PanelDraft, y: f64) -> f64 {
        let (ys, sums): (Vec<f64>, Vec<f64>) = p.side_sum.iter().copied().unzip();
        2.0 * interp_table(&ys, &sums, y)
    }

    fn d_at(&self, p: &PanelDraft, y: f64) -> f64 {
        if p.side_sum.is_empty() {
            return MIN_D;
        }
        let at = |yy: f64| -> f64 {
            let y_w = p.y0 + yy;
            let ring_y = match p.hip_clamp {
                Some(c) if y_w < c => c,
                _ => y_w,
            };
            let per = self.info.ring_perimeter(ring_y);
            ((self.girth(p, yy) - per) / std::f64::consts::TAU).clamp(MIN_D, 260.0)
        };
        if y <= 0.0 {
            at(y)
        } else {
            let d0 = at(0.0);
            let k = (y / p.ad.max(1.0)).clamp(0.0, 1.0);
            d0 + (p.d_top - d0) * k
        }
    }

    fn base(&self, pi: usize, q: P2) -> V {
        let p = &self.draft.panels[pi];
        let y_w = match &self.climbs[pi] {
            Some(c) if q[1] > 0.0 => c.at(q),
            _ => p.y0 + q[1],
        };
        let ring_y = match p.hip_clamp {
            Some(c) if y_w < c => c,
            _ => y_w,
        };
        let pts = match &self.hangs[pi] {
            Some(h) if q[1] <= 0.0 => h.at(self.info, y_w, ring_y, self.girth(p, q[1])),
            _ => loose(&self.info.ring_pts(ring_y, 0.0), self.info.ring(ring_y).c, self.d_at(p, q[1]), self.info.room(y_w)),
        };
        let start = if p.back { RING_N / 2 } else { 0 };
        let a = at_arc(&pts, start, p.round.map_or(q[0], |whole| (q[0] / whole).clamp(0.0, ALMOST) * arc_total(&pts)));
        if p.tip == 0.0 {
            return [a[0], y_w, a[1]];
        }
        let half = p.side_sum.first().map_or(1.0, |s| s.1);
        [a[0], y_w - p.tip * (0.5 + 0.5 * (std::f64::consts::PI * q[0] / half).cos()), a[1]]
    }

    #[allow(clippy::type_complexity)]
    fn build_circles(&mut self) {
        let d = self.draft;
        let sets: [(usize, bool, [(&str, f64); 2]); 2] = [(0, true, [("armhole_r", 1.0), ("armhole_l", -1.0)]), (1, false, [("armhole_l", 1.0), ("armhole_r", -1.0)])];
        for (pi, front, runs) in sets {
            for (run, sign) in runs {
                let Some(arm) = self.info.arms.iter().find(|a| a.sign == sign) else { continue };
                let mut poly = d.panels[pi].run_poly(run, None);
                let rises = poly.first().map(|p| p[1]) < poly.last().map(|p| p[1]);
                if rises != front {
                    poly.reverse();
                }
                for k in 0..=20 {
                    let t = k as f64 / 20.0;
                    let q = at_frac(&poly, t);
                    let g = if front { 0.5 * t } else { 0.5 + 0.5 * t };
                    let target = arm.circle(g, arm.root_radius(), ROOT_AXIAL);
                    let base = self.base(pi, q);
                    self.corr[pi].push((q, sub(target, base)));
                }
            }
        }
        let shoulders: [(&str, &str, f64); 2] = [("shoulder_r", "shoulder_l", 1.0), ("shoulder_l", "shoulder_r", -1.0)];
        for (fr, br, sign) in shoulders {
            let Some(arm) = self.info.arms.iter().find(|a| a.sign == sign) else { continue };
            let orient = |mut poly: Vec<P2>| -> Vec<P2> {
                if poly.first().map(|p| p[0].abs()) < poly.last().map(|p| p[0].abs()) {
                    poly.reverse();
                }
                poly
            };
            let pf = orient(d.panels[0].run_poly(fr, None));
            let pb = orient(d.panels[1].run_poly(br, None));
            if pf.len() < 2 || pb.len() < 2 {
                continue;
            }
            let np_f = pf[pf.len() - 1];
            let np_b = pb[pb.len() - 1];
            let np_mid = lerp(self.base(0, np_f), self.base(1, np_b), 0.5);
            let sp = arm.circle(0.5, arm.root_radius(), ROOT_AXIAL);
            for (pi, poly) in [(0usize, &pf), (1usize, &pb)] {
                for k in 0..=12 {
                    let t = k as f64 / 12.0;
                    let q = at_frac(poly, t);
                    let target = lerp(sp, np_mid, t);
                    let base = self.base(pi, q);
                    self.corr[pi].push((q, sub(target, base)));
                }
            }
        }
    }

    fn build_corrections(&mut self) {
        if self.draft.circles {
            self.build_circles();
        }
        for s in &self.draft.seams {
            if !s.fix {
                continue;
            }
            let poly = |refs: &[super::draft::SpanRef]| -> Vec<P2> {
                let mut out: Vec<P2> = Vec::new();
                for r in refs {
                    let pl = self.draft.panels[r.panel].run_poly(&r.run, r.t);
                    if out.is_empty() {
                        out = pl;
                    } else {
                        out.extend(pl.into_iter().skip(1));
                    }
                }
                out
            };
            let (pa, pb) = (poly(&s.a), poly(&s.b));
            if pa.len() < 2 || pb.len() < 2 {
                continue;
            }
            let (ia, ib) = (s.a[0].panel, s.b[0].panel);
            let from_neck = pa[0][0].abs() < pa[pa.len() - 1][0].abs();
            let ridge = s.ridge.and_then(|(sign, x, l)| self.info.ridge(sign, x, l).map(|r| (r, l)));
            let n = 16;
            for k in 0..=n {
                let t = k as f64 / n as f64;
                let qa = at_frac(&pa, t);
                let qb = at_frac(&pb, 1.0 - t);
                let (ma, mb) = (self.base(ia, qa), self.base(ib, qb));
                let target = match &ridge {
                    Some((r, l)) => add(r.at(if from_neck { t } else { 1.0 - t } * l), [0.0, self.draft.panels[ia].d_top, 0.0]),
                    None => lerp(ma, mb, 0.5),
                };
                self.corr[ia].push((qa, sub(target, ma)));
                self.corr[ib].push((qb, sub(target, mb)));
            }
        }
    }

    fn displacement(&self, pi: usize, q: P2) -> V {
        let list = &self.corr[pi];
        let mut num = [0.0; 3];
        let mut den = 0.0;
        let mut dmin = f64::MAX;
        for (c, dv) in list {
            let d = d2(*c, q);
            dmin = dmin.min(d);
            if d >= SUPPORT {
                continue;
            }
            let w = ((SUPPORT - d) / (SUPPORT * d.max(1.0))).powi(2);
            num = add(num, mul(*dv, w));
            den += w;
        }
        if den <= 0.0 || dmin >= SUPPORT {
            return [0.0; 3];
        }
        let fall = (1.0 - dmin / SUPPORT).powi(2);
        mul(num, fall / den)
    }

    fn push_out(&self, v: V, extra: f64) -> V {
        let (p, _) = ffb_sim::collide::resolve(std::slice::from_ref(&self.info.prep), DVec3::new(v[0], v[1], v[2]), self.info.skin + extra);
        [p.x, p.y, p.z]
    }

    fn torso(&self, pi: usize, q: P2) -> V {
        let m = add(self.base(pi, q), self.displacement(pi, q));
        self.push_out(m, 1.5)
    }

    fn build_loft(&self, pi: usize) -> Option<Loft> {
        let p = &self.draft.panels[pi];
        let sl = p.sleeve.as_ref()?;
        let arm = self.info.arms.iter().find(|a| a.sign == sl.sign)?;
        let mut cap_x = Vec::new();
        let mut cap_y = Vec::new();
        let mut cap_f = Vec::new();
        let run = |part: &[P2]| -> f64 { part.windows(2).map(|w| d2(w[0], w[1])).sum::<f64>().max(1e-9) };
        let top = sl.cap.len() / 2;
        let (front_run, back_run) = (run(&sl.cap[..=top]), run(&sl.cap[top..]));
        let mut f = 0.0;
        for (i, c) in sl.cap.iter().enumerate() {
            if i > 0 {
                f += 0.5 * d2(sl.cap[i - 1], *c) / if i <= top { front_run } else { back_run };
            }
            cap_x.push(c[0]);
            cap_y.push(c[1]);
            cap_f.push(f);
        }
        let n = 160;
        let mut table = Vec::with_capacity(n + 1);
        let (fi, fr) = &sl.front;
        let (bi, br) = &sl.back;
        let mut front = self.draft.panels[*fi].run_poly(fr, None);
        if front.first().map(|p| p[1]) > front.last().map(|p| p[1]) {
            front.reverse();
        }
        let mut back = self.draft.panels[*bi].run_poly(br, None);
        if back.first().map(|p| p[1]) < back.last().map(|p| p[1]) {
            back.reverse();
        }
        for k in 0..=n {
            let f = k as f64 / n as f64;
            if self.draft.circles {
                table.push(arm.circle(f, arm.root_radius(), ROOT_AXIAL));
            } else if f <= 0.5 {
                table.push(self.torso(*fi, at_frac(&front, f / 0.5)));
            } else {
                table.push(self.torso(*bi, at_frac(&back, (f - 0.5) / 0.5)));
            }
        }
        let radius = sl.hw / std::f64::consts::TAU;
        let mut best = (f64::MAX, 100.0);
        let mut t = 60.0;
        while t < (arm.length + 120.0).max(sl.ls + SUPPORT) {
            let (c, down, front_dir) = arm.along(t);
            let mut err = 0.0;
            for (k, l) in table.iter().enumerate().step_by(4) {
                let f = k as f64 / n as f64;
                let th = std::f64::consts::TAU * f;
                let r = add(c, add(mul(down, radius * th.cos()), mul(front_dir, radius * th.sin())));
                let xn = interp_table(&cap_f, &cap_x, f);
                let pat = interp_table(&cap_x, &cap_y, xn) + sl.ls;
                err += (len(sub(*l, r)) - pat).powi(2);
            }
            if err < best.0 {
                best = (err, t);
            }
            t += 2.0;
        }
        let (centre, down, front_dir) = arm.along(best.1);
        Some(Loft { sign: sl.sign, table, centre, a: down, b: front_dir, radius, cap_x, cap_y, cap_f, bw: sl.bw, hw: sl.hw, ls: sl.ls, cuff: best.1 })
    }

    fn sleeve(&self, pi: usize, q: P2) -> V {
        let Some(l) = self.lofts[pi].as_ref() else { return [0.0; 3] };
        let x = if l.sign < 0.0 { l.bw - q[0] } else { q[0] };
        let y = q[1];
        let (xl, xr) = if y >= 0.0 {
            (0.0, l.bw)
        } else {
            let k = (-y / l.ls).clamp(0.0, 1.0);
            let xl = (l.bw - l.hw) * 0.5 * k;
            (xl, l.bw - xl)
        };
        let fx = ((x - xl) / (xr - xl).max(1e-6)).clamp(0.0, 1.0);
        let xn = fx * l.bw;
        let f = interp_table(&l.cap_x, &l.cap_f, xn);
        let ycap = interp_table(&l.cap_x, &l.cap_y, xn);
        let t = ((ycap - y) / (ycap + l.ls).max(1e-6)).clamp(0.0, 1.0);
        let n = l.table.len() - 1;
        let fi = f.clamp(0.0, 1.0) * n as f64;
        let i = (fi.floor() as usize).min(n - 1);
        let w = fi - i as f64;
        let top = lerp(l.table[i], l.table[i + 1], w);
        let th = std::f64::consts::TAU * f;
        let ring = add(l.centre, add(mul(l.a, l.radius * th.cos()), mul(l.b, l.radius * th.sin())));
        let straight = lerp(top, ring, t);
        let Some(arm) = self.info.arms.iter().find(|a| a.sign == l.sign && l.cuff > a.length) else { return self.push_out(straight, 1.5) };
        let (c, down, front) = eased(arm, l.cuff * t);
        let radius = l.radius + (l.bw / std::f64::consts::TAU - l.radius) * (1.0 - t);
        let round = add(c, add(mul(down, radius * th.cos()), mul(front, radius * th.sin())));
        let on = (t / ON_ARM).min(1.0);
        self.push_out(lerp(straight, round, on * on * (3.0 - 2.0 * on)), 1.5)
    }

    /// A cuff goes on round the arm where its sleeve ends, each point below the one of the sleeve it is sewn to.
    fn cuff(&self, pi: usize, on: usize, q: P2) -> V {
        let Some(l) = self.lofts[on].as_ref() else { return [0.0; 3] };
        let Some(arm) = self.info.arms.iter().find(|a| a.sign == l.sign) else { return [0.0; 3] };
        let wide = self.draft.panels[pi].round.unwrap_or(l.hw);
        let share = if l.sign < 0.0 { 1.0 - q[0] / wide } else { q[0] / wide };
        let th = std::f64::consts::TAU * interp_table(&l.cap_x, &l.cap_f, share.clamp(0.0, 1.0) * l.bw);
        let (c, down, front) = eased(arm, l.cuff - q[1]);
        let radius = wide / std::f64::consts::TAU;
        self.push_out(add(c, add(mul(down, radius * th.cos()), mul(front, radius * th.sin()))), 1.5)
    }

    fn patch(&self, on: usize, q: P2) -> V {
        let at = self.torso(on, q);
        let (x, y) = (sub(self.torso(on, [q[0] + SLOPE, q[1]]), at), sub(self.torso(on, [q[0], q[1] + SLOPE]), at));
        let n = [x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0]];
        let c = self.info.ring(at[1]).c;
        let out = if n[0] * (at[0] - c[0]) + n[2] * (at[2] - c[1]) < 0.0 { -LAID } else { LAID };
        add(at, mul(n, out / len(n).max(1e-9)))
    }

    pub fn point(&self, pi: usize, q: P2) -> V {
        match self.draft.panels[pi].kind {
            Kind::Cuff(on) => self.cuff(pi, on, q),
            Kind::Patch(on) => self.patch(on, q),
            Kind::Sleeve => self.sleeve(pi, q),
            Kind::Leg => match &self.draft.panels[pi].leg {
                Some(leg) => self.push_out(super::legs::place(self.info, &self.draft.panels[pi], leg, q), 1.5),
                None => [0.0; 3],
            },
            _ => self.torso(pi, q),
        }
    }
}
