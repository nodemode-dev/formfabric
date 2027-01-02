use serde_json::{json, Value};

use super::info::Info;
use super::size::Cut;

pub type P2 = [f64; 2];

pub fn d2(a: P2, b: P2) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

#[derive(Clone)]
pub struct DPt {
    pub p: P2,
    pub h_in: Option<P2>,
    pub h_out: Option<P2>,
    pub smooth: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bodice,
    Sleeve,
    Band,
    Skirt,
    Leg,
    /// A tube sewn to the end of the sleeve at this place in the list.
    Cuff(usize),
    /// A piece that lies on the panel at this place in the list, drawn where it lies.
    Patch(usize),
}

#[derive(Clone)]
pub struct Sleeve {
    pub sign: f64,
    pub bw: f64,
    pub hw: f64,
    pub ls: f64,
    pub cap: Vec<P2>,
    pub front: (usize, String),
    pub back: (usize, String),
}

#[derive(Clone)]
pub struct PanelDraft {
    pub name: String,
    pub kind: Kind,
    pub back: bool,
    pub pts: Vec<DPt>,
    pub runs: Vec<(String, usize, usize)>,
    pub y0: f64,
    pub side_sum: Vec<(f64, f64)>,
    pub hip_clamp: Option<f64>,
    pub ad: f64,
    pub d_top: f64,
    pub sleeve: Option<Sleeve>,
    pub leg: Option<super::legs::Leg>,
    pub pd: f64,
    pub notches: Vec<(String, f64)>,
    pub march: bool,
    /// How much lower the middle of a band lies than its two ends, as a collar's front does than its back.
    pub tip: f64,
    /// The length of a band that goes once round the body, from the front back to the front.
    pub round: Option<f64>,
    /// Which of the draft's own fabrics it is cut from.
    pub cloth: usize,
}

#[derive(Clone)]
pub struct SpanRef {
    pub panel: usize,
    pub run: String,
    pub t: Option<(f64, f64)>,
}

#[derive(Clone)]
pub struct SeamDraft {
    pub name: String,
    pub a: Vec<SpanRef>,
    pub b: Vec<SpanRef>,
    pub fix: bool,
    /// A shoulder seam lies on the body's shoulder line: its side, where it starts beside the neck, its length.
    pub ridge: Option<(f64, f64, f64)>,
}

/// A cloth a draft brings with it: a preset, its name here and its colour.
pub struct Cloth {
    pub preset: &'static str,
    pub name: &'static str,
    pub color: [f32; 4],
    /// How many layers it is worn in: a knitted band is folded double, which is what makes a collar stand.
    pub plies: f64,
}

/// A piece sewn flat onto another panel along a line drawn on that panel: `runs` of the piece, in the order the line
/// goes.
pub struct Patch {
    pub piece: usize,
    pub on: usize,
    pub line: Vec<P2>,
    pub runs: Vec<&'static str>,
}

/// What a garment has besides panels and seams.
#[derive(Default)]
pub struct Extra {
    pub cloths: Vec<Cloth>,
    /// The two sides of a zip from the hem up, and how much of it is closed.
    pub zip: Option<(Vec<SpanRef>, Vec<SpanRef>, f64)>,
    pub patches: Vec<Patch>,
    /// Topstitched lines, and how far inside the edge each runs.
    pub stitches: Vec<(Vec<SpanRef>, f64)>,
    /// Where each panel lies on the pattern table, its lower left corner.
    pub table: Vec<P2>,
}

pub struct Draft {
    pub title: String,
    pub panels: Vec<PanelDraft>,
    pub seams: Vec<SeamDraft>,
    pub report: Value,
    pub circles: bool,
    pub extra: Extra,
}

pub(super) fn span(panel: usize, run: &str) -> SpanRef {
    SpanRef { panel, run: run.to_string(), t: None }
}

pub(super) fn seam(name: &str, a: Vec<SpanRef>, b: Vec<SpanRef>, fix: bool) -> SeamDraft {
    SeamDraft { name: name.to_string(), a, b, fix, ridge: None }
}

pub(super) fn shoulder_seam(name: &str, a: SpanRef, b: SpanRef, sign: f64, y: &Yoke) -> SeamDraft {
    SeamDraft { name: name.to_string(), a: vec![a], b: vec![b], fix: true, ridge: Some((sign, y.x_np, y.line)) }
}

pub fn bez(p: [P2; 4], t: f64) -> P2 {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    [a * p[0][0] + b * p[1][0] + c * p[2][0] + d * p[3][0], a * p[0][1] + b * p[1][1] + c * p[2][1] + d * p[3][1]]
}

pub fn bez_poly(p: [P2; 4], n: usize) -> Vec<P2> {
    (0..=n).map(|k| bez(p, k as f64 / n as f64)).collect()
}

pub fn poly_len(pts: &[P2]) -> f64 {
    pts.windows(2).map(|w| d2(w[0], w[1])).sum()
}

#[derive(Default)]
pub(super) struct Builder {
    pts: Vec<DPt>,
    runs: Vec<(String, usize, usize)>,
}

impl Builder {
    pub(super) fn start(p: P2) -> Builder {
        Builder { pts: vec![DPt { p, h_in: None, h_out: None, smooth: false }], runs: Vec::new() }
    }

    pub(super) fn line_to(&mut self, name: &str, p: P2) {
        let first = self.pts.len() - 1;
        self.pts.push(DPt { p, h_in: None, h_out: None, smooth: false });
        self.runs.push((name.to_string(), first, 1));
    }

    pub(super) fn close_line(&mut self, name: &str) {
        self.runs.push((name.to_string(), self.pts.len() - 1, 1));
    }

    pub(super) fn curve(&mut self, name: &str, samples: &[P2], closing: bool) {
        let n = samples.len() - 1;
        let first = self.pts.len() - 1;
        let tan = |i: usize| -> P2 {
            if i == 0 {
                [samples[1][0] - samples[0][0], samples[1][1] - samples[0][1]]
            } else if i == n {
                [samples[n][0] - samples[n - 1][0], samples[n][1] - samples[n - 1][1]]
            } else {
                [(samples[i + 1][0] - samples[i - 1][0]) * 0.5, (samples[i + 1][1] - samples[i - 1][1]) * 0.5]
            }
        };
        let t0 = tan(0);
        let last = self.pts.len() - 1;
        self.pts[last].h_out = Some([t0[0] / 3.0, t0[1] / 3.0]);
        #[allow(clippy::needless_range_loop)]
        for i in 1..=n {
            let t = tan(i);
            let h_in = Some([-t[0] / 3.0, -t[1] / 3.0]);
            if i == n && closing {
                self.pts[0].h_in = h_in;
            } else {
                let interior = i < n;
                self.pts.push(DPt { p: samples[i], h_in, h_out: if interior { Some([t[0] / 3.0, t[1] / 3.0]) } else { None }, smooth: interior });
            }
        }
        self.runs.push((name.to_string(), first, n));
    }

    pub(super) fn finish(self) -> (Vec<DPt>, Vec<(String, usize, usize)>) {
        (self.pts, self.runs)
    }
}

pub fn seg_bez(pts: &[DPt], i: usize) -> [P2; 4] {
    let a = &pts[i];
    let b = &pts[(i + 1) % pts.len()];
    let h0 = a.h_out.unwrap_or([0.0, 0.0]);
    let h1 = b.h_in.unwrap_or([0.0, 0.0]);
    [a.p, [a.p[0] + h0[0], a.p[1] + h0[1]], [b.p[0] + h1[0], b.p[1] + h1[1]], b.p]
}

impl PanelDraft {
    pub fn run(&self, name: &str) -> Option<(usize, usize)> {
        self.runs.iter().find(|r| r.0 == name).map(|r| (r.1, r.2))
    }

    pub fn run_poly(&self, name: &str, t: Option<(f64, f64)>) -> Vec<P2> {
        let Some((first, count)) = self.run(name) else { return Vec::new() };
        let mut out: Vec<P2> = Vec::new();
        for s in first..first + count {
            let b = seg_bez(&self.pts, s);
            let (t0, t1) = match t {
                Some(x) if count == 1 => x,
                _ => (0.0, 1.0),
            };
            let n = 10;
            for k in 0..=n {
                if k == 0 && !out.is_empty() {
                    continue;
                }
                out.push(bez(b, t0 + (t1 - t0) * k as f64 / n as f64));
            }
        }
        out
    }

    pub fn json_points(&self) -> Value {
        Value::Array(
            self.pts
                .iter()
                .map(|q| {
                    let mut v = json!({"p": q.p, "kind": if q.smooth { "smooth" } else { "corner" }});
                    if let Some(h) = q.h_in {
                        v["h_in"] = json!(h);
                    }
                    if let Some(h) = q.h_out {
                        v["h_out"] = json!(h);
                    }
                    v
                })
                .collect(),
        )
    }

    pub(super) fn mirror_x(&mut self, width: f64) {
        let n = self.pts.len();
        let mut m: Vec<DPt> = self
            .pts
            .iter()
            .map(|q| DPt { p: [width - q.p[0], q.p[1]], h_in: q.h_in.map(|h| [-h[0], h[1]]), h_out: q.h_out.map(|h| [-h[0], h[1]]), smooth: q.smooth })
            .collect();
        m.reverse();
        for q in m.iter_mut() {
            std::mem::swap(&mut q.h_in, &mut q.h_out);
        }
        self.pts = m;
        for r in self.runs.iter_mut() {
            r.1 = (2 * n - 1 - r.1 - r.2) % n;
        }
    }
}

pub(super) struct Bod {
    pub side: Vec<P2>,
    pub np: P2,
    pub sp: P2,
    pub drop: f64,
    pub arm_in: f64,
    pub arm_lo: f64,
    pub neck_steps: usize,
}

fn armhole_curve(b: &Bod, ua: P2, sp: P2) -> Vec<P2> {
    let ad = sp[1];
    let dx = ua[0] - sp[0];
    let p1 = [sp[0] - b.arm_in, ad * 0.6];
    let p2 = [sp[0] + 0.50 * dx, ua[1] + b.arm_lo * ad];
    bez_poly([sp, p1, p2, ua], 6)
}

#[allow(clippy::type_complexity)]
pub(super) fn bodice(b: &Bod) -> (Vec<DPt>, Vec<(String, usize, usize)>, Vec<P2>) {
    let last = *b.side.last().unwrap_or(&[200.0, -300.0]);
    let ua = b.side[0];
    let (sp, np) = (b.sp, b.np);
    let mut bd = Builder::start([-last[0], last[1]]);
    bd.line_to("hem", [last[0], last[1]]);
    let right: Vec<P2> = b.side.iter().rev().copied().collect();
    if right.len() == 2 {
        bd.line_to("side_r", right[1]);
    } else {
        bd.curve("side_r", &right, false);
    }
    let ah = armhole_curve(b, ua, sp);
    let ah_r: Vec<P2> = ah.iter().rev().copied().collect();
    bd.curve("armhole_r", &ah_r, false);
    bd.line_to("shoulder_r", np);
    let mut neck = Vec::new();
    for k in 0..=b.neck_steps {
        let a = std::f64::consts::PI * k as f64 / b.neck_steps as f64;
        neck.push([np[0] * a.cos(), np[1] - b.drop * a.sin()]);
    }
    bd.curve("neck", &neck, false);
    bd.line_to("shoulder_l", [-sp[0], sp[1]]);
    let ah_l: Vec<P2> = ah.iter().map(|p| [-p[0], p[1]]).collect();
    bd.curve("armhole_l", &ah_l, false);
    let left: Vec<P2> = b.side.iter().map(|p| [-p[0], p[1]]).collect();
    if left.len() == 2 {
        bd.close_line("side_l");
    } else {
        bd.curve("side_l", &left, true);
    }
    let (pts, runs) = bd.finish();
    (pts, runs, ah)
}

pub(super) fn side_sum(front: &[P2], back: &[P2]) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    for p in front.iter().rev() {
        let xb = interp(back, p[1]);
        out.push((p[1], p[0] + xb));
    }
    out
}

fn interp(poly: &[P2], y: f64) -> f64 {
    let mut pts: Vec<P2> = poly.to_vec();
    pts.sort_by(|a, b| a[1].total_cmp(&b[1]));
    if y <= pts[0][1] {
        return pts[0][0];
    }
    for w in pts.windows(2) {
        if y <= w[1][1] {
            let t = (y - w[0][1]) / (w[1][1] - w[0][1]).max(1e-9);
            return w[0][0] + (w[1][0] - w[0][0]) * t;
        }
    }
    pts[pts.len() - 1][0]
}

const NECK_ROOM: f64 = 28.0;
pub(super) const NECK_DEPTH: f64 = 1.2;
const SHOULDER_ROOM: f64 = 8.0;
const SIDE_SHARE: f64 = 0.8;
const FRONT_MORE: f64 = 40.0;

/// Where the neck and shoulder points of one bodice lie on paper, the front first, then the back: the line
/// between them is as long as the body's own shoulder line on both, and each point is as high over the chest
/// line as a tape over that side of the body says.
#[derive(Clone, Copy)]
pub(super) struct Yoke {
    pub y0: f64,
    pub x_np: f64,
    pub line: f64,
    height: [f64; 2],
    drop: [f64; 2],
}

impl Yoke {
    pub fn neck(&self, back: bool) -> P2 {
        [self.x_np, self.height[usize::from(back)]]
    }

    pub fn shoulder(&self, back: bool) -> P2 {
        let k = usize::from(back);
        [self.x_np + (self.line * self.line - self.drop[k] * self.drop[k]).sqrt(), self.height[k] - self.drop[k]]
    }
}

const TAPES: [f64; 5] = [-8.0, -4.0, 0.0, 4.0, 8.0];

fn yoke(info: &Info, y0: f64, strap: Option<f64>, d_top: f64) -> Yoke {
    let x_np = info.neck_r + NECK_ROOM;
    let wide = info.measure("shoulder_width") * 0.5 + SHOULDER_ROOM;
    let plain = (wide - x_np).max(40.0);
    let tape = |x: f64, back: bool| {
        let mut all: Vec<f64> = TAPES.iter().flat_map(|t| [info.over(x + t, y0, back, d_top), info.over(-x - t, y0, back, d_top)]).collect();
        all.sort_by(f64::total_cmp);
        0.5 * (all[TAPES.len() - 1] + all[TAPES.len()])
    };
    let height = [tape(x_np, false), tape(x_np, true)];
    let Some(r) = info.ridge(1.0, x_np, strap.unwrap_or(plain * 1.3) + 20.0) else {
        let line = strap.unwrap_or(plain);
        return Yoke { y0, x_np, line, height, drop: [0.35 * line; 2] };
    };
    let line = strap.unwrap_or_else(|| r.out_to(wide)).clamp(20.0, r.total());
    let end = r.at(line);
    let x = (SIDE_SHARE * info.half_width(y0)).clamp(x_np + 10.0, end[0].abs().max(x_np + 10.0));
    let below = r.at(r.out_to(x))[1] - end[1];
    let side = [tape(x, false) - below, tape(x, true) - below];
    let point = [side[0].min(side[1] + FRONT_MORE), side[1]];
    let drop = [0, 1].map(|k| (height[k] - point[k]).clamp(0.15 * line, 0.75 * line));
    Yoke { y0, x_np, line, height, drop }
}

fn armhole_target(info: &Info) -> f64 {
    std::f64::consts::PI * info.arms[0].root_radius() * 1.02
}

/// The yoke of the body's own size let out to another size. The body is measured once, so every measurement grows
/// from size to size by the same amount.
pub(super) fn graded(info: &Info, y: Yoke, cut: &Cut) -> Yoke {
    let deeper = cut.depth().max(y.y0 + 4.0 - info.y_armpit);
    let line = (y.line + cut.shoulder()).max(30.0);
    Yoke { y0: y.y0 - deeper, x_np: y.x_np + cut.neck(), line, height: y.height.map(|h| h + deeper), drop: y.drop.map(|d| d * line / y.line) }
}

pub(super) fn fit_armhole(info: &Info, cw: f64, strap: Option<f64>, d_top: f64) -> Yoke {
    let target = armhole_target(info);
    let mut delta = 12.0;
    loop {
        let y = yoke(info, info.y_armpit - delta, strap, d_top);
        let hole = |back: bool| -> f64 {
            let (np, sp) = (y.neck(back), y.shoulder(back));
            let probe = Bod { side: vec![[cw, 0.0], [cw, -100.0]], np, sp, drop: 60.0, arm_in: if strap.is_some() { 16.0 } else { 4.0 }, arm_lo: if strap.is_some() { 0.16 } else { 0.10 }, neck_steps: 4 };
            poly_len(&armhole_curve(&probe, [cw, 0.0], sp))
        };
        if 0.5 * (hole(false) + hole(true)) >= target || delta > 90.0 {
            return y;
        }
        delta += 3.0;
    }
}

pub(super) fn finish_panel(name: &str, kind: Kind, back: bool, built: (Vec<DPt>, Vec<(String, usize, usize)>), y0: f64, side_sum: Vec<(f64, f64)>) -> PanelDraft {
    PanelDraft { name: name.to_string(), kind, back, pts: built.0, runs: built.1, y0, side_sum, hip_clamp: None, ad: 200.0, d_top: 10.0, sleeve: None, leg: None, pd: 22.0, notches: Vec::new(), march: kind == Kind::Bodice, tip: 0.0, round: None, cloth: 0 }
}

/// What a sleeve is cut with: to the wrist or to the upper arm, and the room round the cuff and the upper arm over
/// the arm's own radius.
#[derive(Clone, Copy)]
pub(super) struct SleeveCut {
    pub long: bool,
    pub cuff: f64,
    pub upper: f64,
    /// How much of the length a cuff takes over.
    pub less: f64,
}

const SHORT_SLEEVE: SleeveCut = SleeveCut { long: false, cuff: 15.0, upper: 14.0, less: 0.0 };
/// The share of the arm's length from the armpit to the wrist.
const TO_WRIST: f64 = 0.8;
/// How thick a wrist is next to the upper arm.
const WRIST_SHARE: f64 = 0.62;

pub(super) fn sleeve_panel(info: &Info, arm_index: usize, ah_f: f64, ah_b: f64, cut: &Cut, name: &str, with: SleeveCut) -> (PanelDraft, f64) {
    let arm = &info.arms[arm_index];
    let own = info.measure("arm_length");
    let plain = if with.long { (own * TO_WRIST).max(300.0) } else { (own * 0.32).clamp(100.0, 260.0) };
    let ls = (plain + cut.sleeve() - with.less).max(80.0);
    let a_c0 = ls * 0.9 + 30.0;
    let tau = std::f64::consts::TAU;
    let under = if with.long { WRIST_SHARE * arm.radius(60.0) } else { arm.radius(a_c0) };
    let hw = (tau * (under + with.cuff) + 0.8 * cut.upper_arm()).max(tau * (under + 3.0));
    let bw = (tau * (arm.radius(60.0) + with.upper) + cut.upper_arm()).max(tau * (arm.radius(60.0) + 3.0)).min(0.80 * (ah_f + ah_b)).max(hw * 1.05);
    let half = |h: f64, ch: f64| -> Vec<P2> { bez_poly([[0.0, 0.0], [0.30 * h, 0.10 * ch], [0.55 * h, 0.98 * ch], [h, ch]], 24) };
    let solve = |lo: f64, hi: f64, short: &dyn Fn(f64) -> bool| -> f64 {
        let (mut lo, mut hi) = (lo, hi);
        for _ in 0..60 {
            let mid = 0.5 * (lo + hi);
            if short(mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    };
    let high = |h: f64| solve(5.0, 400.0, &|ch| poly_len(&half(h, ch)) + poly_len(&half(bw - h, ch)) < (ah_f + ah_b) * 1.02);
    let h = solve(0.3 * bw, 0.7 * bw, &|h| poly_len(&half(h, high(h))) < ah_f * 1.02);
    let ch = high(h);
    let (left, right) = (half(h, ch), half(bw - h, ch));
    let mut cap: Vec<P2> = left.clone();
    for p in right.iter().rev().skip(1) {
        cap.push([bw - p[0], p[1]]);
    }
    let hl = (bw - hw) * 0.5;
    let mut bd = Builder::start([hl, -ls]);
    bd.line_to("hem", [hl + hw, -ls]);
    bd.line_to("side_r", [bw, 0.0]);
    let sb: Vec<P2> = right.iter().step_by(4).map(|p| [bw - p[0], p[1]]).collect();
    let sf: Vec<P2> = left.iter().rev().step_by(4).copied().collect();
    bd.curve("cap_b", &sb, false);
    bd.curve("cap_f", &sf, false);
    bd.close_line("side_l");
    let mut p = finish_panel(name, Kind::Sleeve, false, bd.finish(), 0.0, Vec::new());
    p.sleeve = Some(Sleeve { sign: 1.0, bw, hw, ls, cap, front: (0, "armhole_r".into()), back: (1, "armhole_l".into()) });
    (p, ch)
}

pub fn mirrored_sleeve(mut p: PanelDraft, name: &str) -> PanelDraft {
    let bw = p.sleeve.as_ref().map(|s| s.bw).unwrap_or(0.0);
    p.mirror_x(bw);
    if let Some(s) = p.sleeve.as_mut() {
        s.sign = -1.0;
        s.front.1 = "armhole_l".into();
        s.back.1 = "armhole_r".into();
    }
    p.name = name.to_string();
    p
}

pub(super) fn lens(pts: &[DPt], runs: &[(String, usize, usize)], name: &str) -> f64 {
    let Some(r) = runs.iter().find(|r| r.0 == name) else { return 0.0 };
    (r.1..r.1 + r.2).map(|i| poly_len(&bez_poly(seg_bez(pts, i), 16))).sum()
}

#[allow(clippy::type_complexity)]
pub fn tshirt(info: &Info, cut: &Cut) -> Draft {
    let (b, h) = (cut.bust, cut.hip);
    let ease = 100.0;
    let hem_y = info.y_hip - 20.0 - cut.length();
    let chest = b + ease;
    let hem = chest.max(h + 50.0);
    let d_top = 10.0;
    let own = Cut::body(info);
    let yoke = graded(info, fit_armhole(info, (own.bust + ease) / 4.0 + 5.0, None, d_top), cut);
    let y0 = yoke.y0;
    let lh = y0 - hem_y;
    let mk = |back: bool| -> (Vec<DPt>, Vec<(String, usize, usize)>, Vec<P2>) {
        let sgn = if back { -1.0 } else { 1.0 };
        let cw = chest / 4.0 + 5.0 * sgn;
        let hwd = hem / 4.0 + 5.0 * sgn;
        bodice(&Bod {
            side: vec![[cw, 0.0], [hwd, -lh]],
            np: yoke.neck(back),
            sp: yoke.shoulder(back),
            drop: if back { 22.0 } else { yoke.x_np * NECK_DEPTH },
            arm_in: 4.0,
            arm_lo: 0.10,
            neck_steps: if back { 6 } else { 8 },
        })
    };
    let (fp, fr, fah) = mk(false);
    let (bp, br, bah) = mk(true);
    let sumt = side_sum(
        &[[chest / 4.0 + 5.0, 0.0], [hem / 4.0 + 5.0, -lh]],
        &[[chest / 4.0 - 5.0, 0.0], [hem / 4.0 - 5.0, -lh]],
    );
    let mut front = finish_panel("T-Shirt Front", Kind::Bodice, false, (fp, fr), y0, sumt.clone());
    let mut back = finish_panel("T-Shirt Back", Kind::Bodice, true, (bp, br), y0, sumt);
    front.ad = yoke.shoulder(false)[1];
    back.ad = yoke.shoulder(true)[1];
    front.d_top = d_top;
    back.d_top = d_top;
    let ah_f = poly_len(&fah);
    let ah_b = poly_len(&bah);
    let (sleeve_l, ch) = sleeve_panel(info, 0, ah_f, ah_b, cut, "T-Shirt Sleeve L", SHORT_SLEEVE);
    let (sleeve_length, sleeve_width) = sleeve_l.sleeve.as_ref().map_or((0.0, 0.0), |s| (s.ls + ch, s.bw));
    let cap_len = lens(&sleeve_l.pts, &sleeve_l.runs, "cap_f") + lens(&sleeve_l.pts, &sleeve_l.runs, "cap_b");
    let sleeve_r = mirrored_sleeve(sleeve_l.clone(), "T-Shirt Sleeve R");
    front.notches = vec![("shoulder_r".into(), 0.0), ("armhole_r".into(), 0.0)];
    back.notches = vec![("shoulder_l".into(), 1.0), ("armhole_l".into(), 1.0)];
    let mut sleeve_l = sleeve_l;
    let mut sleeve_r = sleeve_r;
    sleeve_l.notches = vec![("cap_b".into(), 1.0)];
    sleeve_r.notches = vec![("cap_b".into(), 1.0)];
    let panels = vec![front, back, sleeve_l, sleeve_r];
    let seams = vec![
        seam("side +x", vec![span(0, "side_r")], vec![span(1, "side_l")], true),
        seam("side -x", vec![span(0, "side_l")], vec![span(1, "side_r")], true),
        shoulder_seam("shoulder +x", span(0, "shoulder_r"), span(1, "shoulder_l"), 1.0, &yoke),
        shoulder_seam("shoulder -x", span(0, "shoulder_l"), span(1, "shoulder_r"), -1.0, &yoke),
        seam("sleeve tube +x", vec![span(2, "side_l")], vec![span(2, "side_r")], false),
        seam("sleeve tube -x", vec![span(3, "side_l")], vec![span(3, "side_r")], false),
        seam("cap front +x", vec![span(2, "cap_f")], vec![span(0, "armhole_r")], false),
        seam("cap back +x", vec![span(2, "cap_b")], vec![span(1, "armhole_l")], false),
        seam("cap front -x", vec![span(3, "cap_f")], vec![span(0, "armhole_l")], false),
        seam("cap back -x", vec![span(3, "cap_b")], vec![span(1, "armhole_r")], false),
    ];
    let report = json!({
        "bust": b, "hip": h, "chest_ease": ease, "armhole_front": ah_f, "armhole_back": ah_b, "cap_length": cap_len,
        "cap_ease_percent": (cap_len / (ah_f + ah_b) - 1.0) * 100.0, "cap_height": ch, "hem_y": hem_y, "chest_line_y": y0,
        "size": cut.size, "size_chart": cut.chart, "neck_width": 2.0 * yoke.x_np, "shoulder_seam": yoke.line,
        "finished": {"chest": chest, "hem": hem, "length": yoke.neck(true)[1] + lh, "shoulder_width": 2.0 * yoke.shoulder(true)[0], "sleeve": sleeve_length, "upper_arm": sleeve_width}
    });
    Draft { title: "Basic T-Shirt".into(), panels, seams, report, circles: false, extra: Extra::default() }
}

fn skirt_outline(side: &[P2]) -> (Vec<DPt>, Vec<(String, usize, usize)>) {
    let top = side[0];
    let last = side[side.len() - 1];
    let mut bd = Builder::start([-last[0], last[1]]);
    bd.line_to("hem", [last[0], last[1]]);
    let right: Vec<P2> = side.iter().rev().copied().collect();
    if right.len() == 2 {
        bd.line_to("side_r", right[1]);
    } else {
        bd.curve("side_r", &right, false);
    }
    bd.line_to("top", [-top[0], top[1]]);
    let left: Vec<P2> = side.iter().map(|p| [-p[0], p[1]]).collect();
    if left.len() == 2 {
        bd.close_line("side_l");
    } else {
        bd.curve("side_l", &left, true);
    }
    bd.finish()
}

pub fn skirt(info: &Info) -> Draft {
    let w = info.measure("waist").max(450.0);
    let h = info.measure("hip").max(700.0);
    let band_h = 36.0;
    let y_band = info.y_waist + 10.0;
    let y0 = y_band - band_h;
    let wl = w + 25.0;
    let hem_y = info.y_knee + 45.0;
    let hip_drop = (info.y_hip - y0).min(-60.0);
    let hem_drop = hem_y - y0;
    let hip_half = (h + 50.0) / 4.0;
    let hem_half = hip_half + 60.0;
    let mk = |sgn: f64| -> Vec<P2> { vec![[wl / 4.0 + 5.0 * sgn, 0.0], [hip_half + 5.0 * sgn, hip_drop], [hem_half + 5.0 * sgn, hem_drop]] };
    let (fs, bs) = (mk(1.0), mk(-1.0));
    let sums: Vec<(f64, f64)> = (0..3).map(|i| (fs[i][1], fs[i][0] + bs[i][0])).collect();
    let mut table = sums.clone();
    table.reverse();
    let mut front = finish_panel("Skirt Front", Kind::Skirt, false, skirt_outline(&fs), y0, table.clone());
    let mut back = finish_panel("Skirt Back", Kind::Skirt, true, skirt_outline(&bs), y0, table);
    front.hip_clamp = Some(info.y_hip);
    back.hip_clamp = Some(info.y_hip);
    let mut bd = Builder::start([-wl / 2.0, -band_h]);
    bd.line_to("bottom", [wl / 2.0, -band_h]);
    bd.line_to("end_r", [wl / 2.0, 0.0]);
    bd.line_to("top", [-wl / 2.0, 0.0]);
    bd.close_line("end_l");
    let band = finish_panel("Waistband", Kind::Band, false, bd.finish(), y_band, vec![(-band_h, wl / 2.0), (0.0, wl / 2.0)]);
    let wf = wl / 4.0 + 5.0;
    let t0 = (wl / 2.0 - wf) / wl;
    let t1 = (wl / 2.0 + wf) / wl;
    let sp = |panel: usize, run: &str, a: f64, b: f64| SpanRef { panel, run: run.to_string(), t: Some((a, b)) };
    let seams = vec![
        seam("side +x", vec![span(0, "side_r")], vec![span(1, "side_l")], true),
        seam("side -x", vec![span(0, "side_l")], vec![span(1, "side_r")], true),
        seam("waistband front", vec![span(0, "top")], vec![sp(2, "bottom", t0, t1)], true),
        seam("waistband back -x", vec![sp(1, "top", 0.0, 0.5)], vec![sp(2, "bottom", 0.0, t0)], true),
        seam("waistband back +x", vec![sp(1, "top", 0.5, 1.0)], vec![sp(2, "bottom", t1, 1.0)], true),
        seam("waistband closure", vec![span(2, "end_l")], vec![span(2, "end_r")], false),
    ];
    let mut panels = vec![front, back, band];
    for p in panels.iter_mut() {
        p.d_top = MIN_D_TOP;
    }
    let report = json!({"waist": w, "hip": h, "waistband_length": wl, "hem_y": hem_y, "waist_y": info.y_waist, "hip_y": info.y_hip, "length_waist_to_hem": info.y_waist - hem_y});
    Draft { title: "A-Line Skirt".into(), panels, seams, report, circles: false, extra: Extra::default() }
}

const MIN_D_TOP: f64 = 8.0;
const TAPER_EASE: f64 = 40.0;
const TAPER_REACH: f64 = 0.75;

fn clear_taper(info: &Info, waist_half: f64, chest_half: f64, y_waist: f64, y_chest: f64) -> f64 {
    let span = y_chest - y_waist;
    if span <= 1.0 {
        return waist_half;
    }
    let mut need = waist_half;
    let mut y = y_waist;
    while y < y_waist + span * TAPER_REACH {
        let t = (y - y_waist) / span;
        let body = (info.ring_perimeter(y) + TAPER_EASE) / 4.0;
        need = need.max((body - t * chest_half) / (1.0 - t));
        y += 10.0;
    }
    need
}

pub fn dress(info: &Info) -> Draft {
    let b = info.measure("bust").max(600.0);
    let w = info.measure("waist").max(450.0);
    let h = info.measure("hip").max(700.0);
    let hem_y = info.y_knee + 45.0;
    let d_top = 10.0;
    let chest_half = (b + 60.0) / 4.0;
    let yoke = fit_armhole(info, chest_half - 5.0, Some(48.0), d_top);
    let y0 = yoke.y0;
    let waist_drop = (info.y_waist - y0).min(-120.0);
    let waist_half = clear_taper(info, (w + 80.0) / 4.0, chest_half - 10.0, y0 + waist_drop, y0);
    let hip_half = (h + 60.0) / 4.0;
    let hem_half = hip_half + 70.0;
    let hip_drop = (info.y_hip - y0).min(waist_drop - 60.0);
    let hem_drop = hem_y - y0;
    let side = |sgn: f64| -> Vec<P2> {
        vec![[chest_half - 10.0 + 5.0 * sgn, 0.0], [waist_half + 4.0 * sgn, waist_drop], [hip_half + 5.0 * sgn, hip_drop], [hem_half + 5.0 * sgn, hem_drop]]
    };
    let mk = |back: bool| {
        let sgn = if back { -1.0 } else { 1.0 };
        bodice(&Bod {
            side: side(sgn),
            np: yoke.neck(back),
            sp: yoke.shoulder(back),
            drop: if back { 40.0 } else { info.neck_r * 1.9 },
            arm_in: 16.0,
            arm_lo: 0.16,
            neck_steps: 8,
        })
    };
    let (fp, fr, _) = mk(false);
    let (bp, br, _) = mk(true);
    let (fs, bs) = (side(1.0), side(-1.0));
    let table: Vec<(f64, f64)> = (0..4).rev().map(|i| (fs[i][1], fs[i][0] + bs[i][0])).collect();
    let mut front = finish_panel("Dress Front", Kind::Bodice, false, (fp, fr), y0, table.clone());
    let mut back = finish_panel("Dress Back", Kind::Bodice, true, (bp, br), y0, table);
    for p in [&mut front, &mut back] {
        p.ad = yoke.shoulder(p.back)[1];
        p.d_top = d_top;
        p.hip_clamp = Some(info.y_hip);
    }
    let seams = vec![
        seam("side +x", vec![span(0, "side_r")], vec![span(1, "side_l")], true),
        seam("side -x", vec![span(0, "side_l")], vec![span(1, "side_r")], true),
        shoulder_seam("shoulder +x", span(0, "shoulder_r"), span(1, "shoulder_l"), 1.0, &yoke),
        shoulder_seam("shoulder -x", span(0, "shoulder_l"), span(1, "shoulder_r"), -1.0, &yoke),
    ];
    let report = json!({"bust": b, "waist": w, "hip": h, "hem_y": hem_y, "chest_line_y": y0, "waist_finished": 4.0 * waist_half});
    Draft { title: "Sleeveless Dress".into(), panels: vec![front, back], seams, report, circles: false, extra: Extra::default() }
}
