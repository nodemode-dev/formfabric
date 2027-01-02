//! A zip jacket of our own: two fronts that a zip closes from the hem through the collar, a back, a slanted hand pocket
//! on each front, sleeves gathered into knitted cuffs, a knitted hem band and a standing collar. It is cut on the same
//! measured shoulder line as the T-shirt, with the ease of a light jacket worn over a shirt, so its size is what its
//! tape says and not how the cloth was set down.

use serde_json::json;

use super::draft::{
    bodice, fit_armhole, finish_panel, graded, lens, mirrored_sleeve, poly_len, seam, shoulder_seam, side_sum, sleeve_panel, span, Bod, Builder, Cloth, Draft, Extra, Kind, PanelDraft, Patch, SleeveCut, SpanRef, NECK_DEPTH, P2,
};
use super::info::Info;
use super::size::Cut;

const CHEST_EASE: f64 = 150.0;
const HIP_EASE: f64 = 110.0;
/// How far below the hip the hem hangs.
const BELOW_HIP: f64 = 15.0;
const COLLAR: f64 = 55.0;
const BACK_DROP: f64 = 22.0;
const D_TOP: f64 = 12.0;
/// The knitted bands, and how much cloth blouses over them.
const HEM_BAND: f64 = 62.0;
const CUFF: f64 = 64.0;
const BLOUSE: f64 = 16.0;
/// A band is this much of the edge it gathers, and a hem band no tighter than this over the hip.
const GATHER: f64 = 0.86;
const CUFF_GATHER: f64 = 0.76;
const BAND_EASE: f64 = 30.0;
/// Room under a sleeve's end and its upper arm, over the arm's own radius.
const SLEEVE: SleeveCut = SleeveCut { long: true, cuff: 12.0, upper: 21.0, less: CUFF - BLOUSE };
/// How much of the zip is closed when the jacket is opened: to the chest, so that the collar falls open.
const CLOSED: f64 = 0.7;
/// The pocket: how far from the hem and the side seam it stays, how high it is, where its opening starts at the side,
/// and where its inner edge and the top of its opening lie, as shares of the front's width.
const POCKET_IN: f64 = 14.0;
const POCKET: f64 = 205.0;
const OPENING: f64 = 62.0;
const POCKET_X: [f64; 2] = [0.34, 0.66];
const ORANGE: [f32; 4] = [0.89, 0.54, 0.25, 1.0];
const DEEP_ORANGE: [f32; 4] = [0.72, 0.36, 0.13, 1.0];

fn half(whole: &[P2], width: P2, lh: f64, neck: P2, drop: f64) -> Builder {
    let mut b = Builder::start([0.0, -lh]);
    b.line_to("hem", [width[1], -lh]);
    b.line_to("side_r", [width[0], 0.0]);
    let up: Vec<P2> = whole.iter().rev().copied().collect();
    b.curve("armhole_r", &up, false);
    b.line_to("shoulder_r", neck);
    let round: Vec<P2> = (0..=5)
        .map(|k| {
            let a = std::f64::consts::FRAC_PI_2 * f64::from(k) / 5.0;
            [neck[0] * a.cos(), neck[1] - drop * a.sin()]
        })
        .collect();
    b.curve("neck", &round, false);
    b.close_line("centre");
    b
}

fn other(mut p: PanelDraft, name: &str) -> PanelDraft {
    p.mirror_x(0.0);
    p.name = name.to_string();
    for r in &mut p.runs {
        if let Some(stem) = r.0.strip_suffix("_r") {
            r.0 = format!("{stem}_l");
        }
    }
    p
}

/// A straight band drawn from x = 0, its seam edge at y = 0 and the band above it (`up`) or below it.
fn band(name: &str, kind: Kind, whole: f64, high: f64, up: bool, y0: f64) -> PanelDraft {
    let (low, top) = if up { (0.0, high) } else { (-high, 0.0) };
    let mut b = Builder::start([0.0, low]);
    b.line_to("bottom", [whole, low]);
    b.line_to("end_r", [whole, top]);
    b.line_to("top", [0.0, top]);
    b.close_line("end_l");
    let mut p = finish_panel(name, kind, false, b.finish(), y0, vec![(low, whole / 2.0), (top, whole / 2.0)]);
    p.round = Some(whole);
    p.d_top = D_TOP;
    p
}

/// The pocket of the left front, where it lies on that front: sewn along its top, its inner edge, its foot and the
/// start of the side, and open on the slant a hand goes in at.
fn pocket(on: usize, side: &dyn Fn(f64) -> f64, lh: f64) -> PanelDraft {
    let foot = POCKET_IN - lh;
    let wide = side(foot);
    let out = |y: f64| side(y) - POCKET_IN;
    let mut b = Builder::start([POCKET_X[0] * wide, foot]);
    b.line_to("foot", [out(foot), foot]);
    b.line_to("side", [out(foot + OPENING), foot + OPENING]);
    b.line_to("opening", [POCKET_X[1] * wide, foot + POCKET]);
    b.line_to("top", [POCKET_X[0] * wide, foot + POCKET]);
    b.close_line("inner");
    let mut p = finish_panel("Jacket Pocket L", Kind::Patch(on), false, b.finish(), 0.0, Vec::new());
    p.pd = 16.0;
    p
}

/// Where a pocket is sewn: the line along its runs, from one end of the opening round to the other.
fn sewn(p: &PanelDraft, piece: usize, on: usize, runs: [&'static str; 4]) -> Patch {
    let mut line: Vec<P2> = Vec::new();
    for (k, r) in runs.iter().enumerate() {
        let poly = p.run_poly(r, None);
        line.extend(poly.first().filter(|_| k == 0).copied());
        line.extend(poly.last().copied());
    }
    Patch { piece, on, line, runs: runs.to_vec() }
}

pub fn jacket(info: &Info, cut: &Cut) -> Draft {
    let chest = cut.bust + CHEST_EASE;
    let hem = chest.max(cut.hip + HIP_EASE);
    let own = Cut::body(info);
    let yoke = graded(info, fit_armhole(info, (own.bust + CHEST_EASE) / 4.0 + 5.0, None, D_TOP), cut);
    let y0 = yoke.y0;
    let hem_y = info.y_hip - BELOW_HIP - cut.length();
    let lh = y0 - hem_y - HEM_BAND + BLOUSE;
    let quarter = |back: bool| -> P2 {
        let k = if back { -5.0 } else { 5.0 };
        [chest / 4.0 + k, hem / 4.0 + k]
    };
    let whole = |back: bool, drop: f64| {
        let w = quarter(back);
        bodice(&Bod { side: vec![[w[0], 0.0], [w[1], -lh]], np: yoke.neck(back), sp: yoke.shoulder(back), drop, arm_in: 4.0, arm_lo: 0.10, neck_steps: 6 })
    };
    let front_drop = yoke.x_np * NECK_DEPTH;
    let (_, _, hole_f) = whole(false, front_drop);
    let (back_pts, back_runs, hole_b) = whole(true, BACK_DROP);
    let (wf, wb) = (quarter(false), quarter(true));
    let sums = side_sum(&[[wf[0], 0.0], [wf[1], -lh]], &[[wb[0], 0.0], [wb[1], -lh]]);
    let mut front = finish_panel("Jacket Front L", Kind::Bodice, false, half(&hole_f, wf, lh, yoke.neck(false), front_drop).finish(), y0, sums.clone());
    let mut back = finish_panel("Jacket Back", Kind::Bodice, true, (back_pts, back_runs), y0, sums);
    front.ad = yoke.shoulder(false)[1];
    back.ad = yoke.shoulder(true)[1];
    if let Some((first, count)) = back.run("neck") {
        back.runs.extend([("neck_r".to_string(), first, count / 2), ("neck_l".to_string(), first + count / 2, count - count / 2)]);
    }
    front.d_top = D_TOP;
    back.d_top = D_TOP;
    front.notches = vec![("shoulder_r".into(), 0.0), ("armhole_r".into(), 0.0)];
    back.notches = vec![("shoulder_l".into(), 1.0), ("armhole_l".into(), 1.0)];
    let (ah_f, ah_b) = (poly_len(&hole_f), poly_len(&hole_b));
    let (mut sleeve_l, cap) = sleeve_panel(info, 0, ah_f, ah_b, cut, "Jacket Sleeve L", SLEEVE);
    let (sleeve_length, sleeve_width, cuff) = sleeve_l.sleeve.as_ref().map_or((0.0, 0.0, 0.0), |s| (s.ls + cap, s.bw, s.hw));
    sleeve_l.notches = vec![("cap_b".into(), 1.0)];
    let mut sleeve_r = mirrored_sleeve(sleeve_l.clone(), "Jacket Sleeve R");
    if let Some(s) = sleeve_r.sleeve.as_mut() {
        s.front.0 = 4;
    }
    let (neck_f, neck_b) = (lens(&front.pts, &front.runs, "neck"), lens(&back.pts, &back.runs, "neck"));
    let round = 2.0 * neck_f + neck_b;
    let (high, low) = (info.march_up(y0, yoke.neck(true)[1] - BACK_DROP, 0.0, true, &|_| D_TOP), info.march_up(y0, yoke.neck(false)[1] - front_drop, 0.0, false, &|_| D_TOP));
    let mut collar = band("Jacket Collar", Kind::Band, round, COLLAR, true, high);
    collar.ad = COLLAR;
    collar.tip = (high - low).max(0.0);
    collar.cloth = 2;
    collar.pd = 14.0;
    let front_r = other(front.clone(), "Jacket Front R");
    let whole_hem = 2.0 * (wf[1] + wb[1]);
    let belt = (whole_hem * GATHER).max((cut.hip + BAND_EASE).min(whole_hem));
    let mut hem_band = band("Jacket Hem Band", Kind::Band, belt, HEM_BAND, false, y0 - lh);
    let wrist = cuff * CUFF_GATHER;
    let (mut cuff_l, mut cuff_r) = (band("Jacket Cuff L", Kind::Cuff(2), wrist, CUFF, false, 0.0), band("Jacket Cuff R", Kind::Cuff(3), wrist, CUFF, false, 0.0));
    for p in [&mut hem_band, &mut cuff_l, &mut cuff_r] {
        p.cloth = 1;
        p.pd = 18.0;
    }
    let pocket_l = pocket(0, &|y| wf[0] + (wf[1] - wf[0]) * (-y / lh), lh);
    let mut pocket_r = other(pocket_l.clone(), "Jacket Pocket R");
    pocket_r.kind = Kind::Patch(4);
    let patches = vec![sewn(&pocket_l, 9, 0, ["top", "inner", "foot", "side"]), sewn(&pocket_r, 10, 4, ["side", "foot", "inner", "top"])];
    let part = |a: f64, b: f64| SpanRef { panel: 5, run: "bottom".into(), t: Some((a / round, b / round)) };
    let hang = |a: f64, b: f64| SpanRef { panel: 6, run: "top".into(), t: Some((1.0 - b / whole_hem, 1.0 - a / whole_hem)) };
    let up = |panel: usize, run: &str, rises: bool| SpanRef { panel, run: run.into(), t: Some(if rises { (0.0, 1.0) } else { (1.0, 0.0) }) };
    let zip = (vec![up(6, "end_l", false), up(0, "centre", false), up(5, "end_l", false)], vec![up(6, "end_r", true), up(4, "centre", true), up(5, "end_r", true)], CLOSED);
    let pocketed = |panel: usize, runs: [&str; 5]| -> Vec<SpanRef> { runs.iter().map(|r| span(panel, r)).collect() };
    let stitches = vec![
        (vec![span(0, "centre")], 9.0),
        (vec![span(4, "centre")], 9.0),
        (pocketed(9, ["foot", "side", "opening", "top", "inner"]), 4.0),
        (pocketed(10, ["inner", "top", "opening", "side", "foot"]), 4.0),
        (vec![span(0, "armhole_r")], 5.0),
        (vec![span(4, "armhole_l")], 5.0),
        (vec![span(1, "armhole_l")], 5.0),
        (vec![span(1, "armhole_r")], 5.0),
    ];
    let seams = vec![
        seam("side +x", vec![span(0, "side_r")], vec![span(1, "side_l")], true),
        seam("side -x", vec![span(4, "side_l")], vec![span(1, "side_r")], true),
        shoulder_seam("shoulder +x", span(0, "shoulder_r"), span(1, "shoulder_l"), 1.0, &yoke),
        shoulder_seam("shoulder -x", span(4, "shoulder_l"), span(1, "shoulder_r"), -1.0, &yoke),
        seam("sleeve tube +x", vec![span(2, "side_l")], vec![span(2, "side_r")], false),
        seam("sleeve tube -x", vec![span(3, "side_l")], vec![span(3, "side_r")], false),
        seam("cap front +x", vec![span(2, "cap_f")], vec![span(0, "armhole_r")], false),
        seam("cap back +x", vec![span(2, "cap_b")], vec![span(1, "armhole_l")], false),
        seam("cap front -x", vec![span(3, "cap_f")], vec![span(4, "armhole_l")], false),
        seam("cap back -x", vec![span(3, "cap_b")], vec![span(1, "armhole_r")], false),
        seam("collar front +x", vec![span(0, "neck")], vec![part(0.0, neck_f)], false),
        seam("collar back +x", vec![span(1, "neck_l")], vec![part(neck_f, round / 2.0)], false),
        seam("collar back -x", vec![span(1, "neck_r")], vec![part(round / 2.0, round - neck_f)], false),
        seam("collar front -x", vec![span(4, "neck")], vec![part(round - neck_f, round)], false),
        seam("hem front +x", vec![span(0, "hem")], vec![hang(0.0, wf[1])], false),
        seam("hem back", vec![span(1, "hem")], vec![hang(wf[1], whole_hem - wf[1])], false),
        seam("hem front -x", vec![span(4, "hem")], vec![hang(whole_hem - wf[1], whole_hem)], false),
        seam("cuff +x", vec![span(2, "hem")], vec![span(7, "top")], false),
        seam("cuff -x", vec![span(3, "hem")], vec![span(8, "top")], false),
        seam("cuff tube +x", vec![span(7, "end_l")], vec![span(7, "end_r")], false),
        seam("cuff tube -x", vec![span(8, "end_l")], vec![span(8, "end_r")], false),
    ];
    let report = json!({
        "bust": cut.bust, "hip": cut.hip, "chest_ease": CHEST_EASE, "armhole_front": ah_f, "armhole_back": ah_b, "cap_height": cap, "hem_y": hem_y, "chest_line_y": y0,
        "size": cut.size, "size_chart": cut.chart, "neck_width": 2.0 * yoke.x_np, "shoulder_seam": yoke.line, "collar": round,
        "finished": {"chest": chest, "hem": hem, "hem_band": belt, "length": yoke.neck(true)[1] + lh + HEM_BAND, "shoulder_width": 2.0 * yoke.shoulder(true)[0], "sleeve": sleeve_length + CUFF, "upper_arm": sleeve_width, "sleeve_end": cuff, "cuff": wrist}
    });
    let cloths = vec![
        Cloth { preset: "cotton_twill", name: "Jacket twill", color: ORANGE, plies: 1.0 },
        Cloth { preset: "rib_knit", name: "Rib knit bands", color: DEEP_ORANGE, plies: 1.0 },
        Cloth { preset: "rib_knit", name: "Rib knit collar, double", color: DEEP_ORANGE, plies: 2.0 },
    ];
    let panels = vec![front, back, sleeve_l, sleeve_r, front_r, collar, hem_band, cuff_l, cuff_r, pocket_l, pocket_r];
    let table = spread(&panels, [[4, 1, 0, 9, 10].as_slice(), &[3, 2, 8, 7], &[5, 6]]);
    Draft { title: "Zip Jacket".into(), panels, seams, report, circles: false, extra: Extra { cloths, zip: Some(zip), patches, stitches, table } }
}

/// Lays the panels out in rows on the pattern table, each row as given and below the one before.
fn spread(panels: &[PanelDraft], rows: [&[usize]; 3]) -> Vec<P2> {
    let size = |p: &PanelDraft| {
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for q in &p.pts {
            for c in 0..2 {
                lo[c] = lo[c].min(q.p[c]);
                hi[c] = hi[c].max(q.p[c]);
            }
        }
        [hi[0] - lo[0], hi[1] - lo[1]]
    };
    let mut out = vec![[0.0; 2]; panels.len()];
    let mut y = 0.0;
    for row in rows {
        y -= row.iter().map(|i| size(&panels[*i])[1]).fold(0.0, f64::max) + 60.0;
        let mut x = 0.0;
        for i in row {
            out[*i] = [x, y];
            x += size(&panels[*i])[0] + 60.0;
        }
    }
    out
}
