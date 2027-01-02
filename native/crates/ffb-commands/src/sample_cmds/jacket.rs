//! A zip jacket of our own: two fronts closed down the middle, a back, two sleeves to the wrist and a standing
//! collar. It is cut on the same measured shoulder line as the T-shirt, with the ease of a light jacket worn over
//! a shirt, so its size is what its tape says and not how the cloth was set down.

use serde_json::json;

use super::draft::{
    bodice, fit_armhole, finish_panel, graded, lens, mirrored_sleeve, poly_len, seam, shoulder_seam, side_sum, sleeve_panel, span, Bod, Builder, Draft, Kind, PanelDraft, SleeveCut, SpanRef, NECK_DEPTH, P2,
};
use super::info::Info;
use super::size::Cut;

const CHEST_EASE: f64 = 150.0;
const HIP_EASE: f64 = 90.0;
/// How far below the hip the hem hangs.
const BELOW_HIP: f64 = 15.0;
const COLLAR: f64 = 42.0;
const BACK_DROP: f64 = 22.0;
const D_TOP: f64 = 12.0;
/// Room under a sleeve's cuff and its upper arm, over the arm's own radius.
const SLEEVE: SleeveCut = SleeveCut { long: true, cuff: 12.0, upper: 21.0 };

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

pub fn jacket(info: &Info, cut: &Cut) -> Draft {
    let chest = cut.bust + CHEST_EASE;
    let hem = chest.max(cut.hip + HIP_EASE);
    let own = Cut::body(info);
    let yoke = graded(info, fit_armhole(info, (own.bust + CHEST_EASE) / 4.0 + 5.0, None, D_TOP), cut);
    let y0 = yoke.y0;
    let hem_y = info.y_hip - BELOW_HIP - cut.length();
    let lh = y0 - hem_y;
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
    let mut band = Builder::start([-round / 2.0, 0.0]);
    band.line_to("bottom", [round / 2.0, 0.0]);
    band.line_to("end_r", [round / 2.0, COLLAR]);
    band.line_to("top", [-round / 2.0, COLLAR]);
    band.close_line("end_l");
    let (high, low) = (info.march_up(y0, yoke.neck(true)[1] - BACK_DROP, 0.0, true, &|_| D_TOP), info.march_up(y0, yoke.neck(false)[1] - front_drop, 0.0, false, &|_| D_TOP));
    let mut collar = finish_panel("Jacket Collar", Kind::Band, false, band.finish(), high, vec![(0.0, round / 2.0), (COLLAR, round / 2.0)]);
    collar.d_top = D_TOP;
    collar.ad = COLLAR;
    collar.tip = (high - low).max(0.0);
    let front_r = other(front.clone(), "Jacket Front R");
    let part = |a: f64, b: f64| SpanRef { panel: 5, run: "bottom".into(), t: Some((a / round, b / round)) };
    let seams = vec![
        seam("side +x", vec![span(0, "side_r")], vec![span(1, "side_l")], true),
        seam("side -x", vec![span(4, "side_l")], vec![span(1, "side_r")], true),
        shoulder_seam("shoulder +x", span(0, "shoulder_r"), span(1, "shoulder_l"), 1.0, &yoke),
        shoulder_seam("shoulder -x", span(4, "shoulder_l"), span(1, "shoulder_r"), -1.0, &yoke),
        seam("zip", vec![span(0, "centre")], vec![span(4, "centre")], true),
        seam("sleeve tube +x", vec![span(2, "side_l")], vec![span(2, "side_r")], false),
        seam("sleeve tube -x", vec![span(3, "side_l")], vec![span(3, "side_r")], false),
        seam("cap front +x", vec![span(2, "cap_f")], vec![span(0, "armhole_r")], false),
        seam("cap back +x", vec![span(2, "cap_b")], vec![span(1, "armhole_l")], false),
        seam("cap front -x", vec![span(3, "cap_f")], vec![span(4, "armhole_l")], false),
        seam("cap back -x", vec![span(3, "cap_b")], vec![span(1, "armhole_r")], false),
        seam("collar back -x", vec![span(1, "neck_r")], vec![part(0.0, neck_b / 2.0)], false),
        seam("collar back +x", vec![span(1, "neck_l")], vec![part(round - neck_b / 2.0, round)], false),
        seam("collar back seam", vec![span(5, "end_l")], vec![span(5, "end_r")], false),
        seam("collar front -x", vec![span(4, "neck")], vec![part(round / 2.0 - neck_f, round / 2.0)], false),
        seam("collar front +x", vec![span(0, "neck")], vec![part(round / 2.0, round / 2.0 + neck_f)], false),
    ];
    let report = json!({
        "bust": cut.bust, "hip": cut.hip, "chest_ease": CHEST_EASE, "armhole_front": ah_f, "armhole_back": ah_b, "cap_height": cap, "hem_y": hem_y, "chest_line_y": y0,
        "size": cut.size, "size_chart": cut.chart, "neck_width": 2.0 * yoke.x_np, "shoulder_seam": yoke.line, "collar": round,
        "finished": {"chest": chest, "hem": hem, "length": yoke.neck(true)[1] + lh, "shoulder_width": 2.0 * yoke.shoulder(true)[0], "sleeve": sleeve_length, "upper_arm": sleeve_width, "cuff": cuff}
    });
    Draft { title: "Zip Jacket".into(), panels: vec![front, back, sleeve_l, sleeve_r, front_r, collar], seams, report, circles: false }
}
