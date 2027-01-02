//! Makes a garment in another size from its own pieces. Where each piece sits on the body says what it is: a piece of
//! the trunk grows in parts at the neck, the shoulder and the side, a sleeve or a leg round its middle and along it,
//! and every piece sewn to those follows through its seams, so a seam that matched still matches.

use std::collections::{BTreeMap, BTreeSet};

use ffb_pattern::geom::{add, dot, len, mul, sub, V2};
use ffb_pattern::sew::{end_path, side_length};
use ffb_pattern::{dart, path, Garment, Panel, Point, SeamEnd};
use serde_json::{json, Value};

use crate::sample_cmds::Info;

const STEP_MM: f64 = 60.0;
/// Millimetres for one step of 60 mm of chest, as the samples are graded: the armhole takes `DEPTH` of the length and
/// the body below it `LENGTH`.
const NECK: f64 = 2.5;
const SHOULDER: f64 = 6.0;
const DEPTH: f64 = 7.0;
const LENGTH: f64 = 7.0;
const SLEEVE: f64 = 6.0;
const UPPER_ARM: f64 = 18.0;
const INSEAM: f64 = 6.0;
const RISE: f64 = 5.0;
const AT_WRIST: f64 = 0.45;
const AT_ANKLE: f64 = 0.5;
const SNAP: f64 = 25.0;
const BAND_HIGH: f64 = 130.0;
const BAND_LONG: f64 = 2.2;

/// How much bigger round the body the new size is, in millimetres, and in steps of the size chart.
#[derive(Debug, Clone, Copy)]
pub struct Change {
    pub bust: f64,
    pub waist: f64,
    pub hip: f64,
    pub length: f64,
}

impl Change {
    fn steps(&self) -> f64 {
        self.bust / STEP_MM
    }
}

#[derive(Debug, Clone)]
enum Map {
    /// The piece keeps its shape.
    Stay,
    Trunk { up: V2, across: V2, h0: f64, a0: f64, reach: f64, levels: [f64; 4], marks: [f64; 2], girth: [f64; 3], steps: f64, long: f64 },
    /// Round a middle line by a factor at the top, at the widest place and at the end, and along it.
    Limb { up: V2, across: V2, mid: f64, top: f64, end: f64, wide: [f64; 2], cap: f64, longer: f64 },
    /// Along a band, in parts that each follow the seam they are sewn to.
    Band { along: V2, cuts: Vec<(f64, f64)> },
    Scale { mid: V2, k: f64 },
}

fn through(t: &[(f64, f64)], x: f64) -> f64 {
    let n = t.len();
    if n < 2 {
        return t.first().map_or(x, |p| x + p.1 - p.0);
    }
    let i = (1..n - 1).find(|i| x < t[*i].0).unwrap_or(n - 1);
    let (a, b) = (t[i - 1], t[i]);
    let k = (x - a.0) / (b.0 - a.0).max(1.0e-9);
    a.1 + (b.1 - a.1) * k
}

impl Map {
    fn at(&self, p: V2) -> V2 {
        match self {
            Map::Stay => p,
            Map::Trunk { up, across, h0, a0, reach, levels, marks, girth, steps, long } => {
                let (a, h) = (dot(p, *across) - a0, h0 + dot(p, *up));
                let [chest, waist, hip, shoulder] = *levels;
                let round = if h >= chest {
                    girth[0]
                } else if h >= waist {
                    girth[1] + (girth[0] - girth[1]) * (h - waist) / (chest - waist).max(1.0)
                } else {
                    girth[2] + (girth[1] - girth[2]) * ((h - hip) / (waist - hip).max(1.0)).clamp(0.0, 1.0)
                } / 4.0;
                let s = a.abs();
                let low = round * (s / reach).min(1.0);
                let high = through(&[(0.0, 0.0), (marks[0], NECK * steps), (marks[1], SHOULDER * steps), (*reach, round)], s.min(*reach));
                let k = ((h - chest + 30.0) / 60.0).clamp(0.0, 1.0);
                let out = low + (high - low) * k;
                let rise = if h > chest { DEPTH * steps * ((h - chest) / (shoulder - chest).max(1.0)).min(1.0) } else { -long * ((chest - h) / (chest - hip).max(1.0)).min(1.0) };
                add(p, add(mul(*across, out * a.signum()), mul(*up, rise)))
            }
            Map::Limb { up, across, mid, top, end, wide, cap, longer } => {
                let (a, h) = (dot(p, *across) - mid, dot(p, *up));
                let t = ((top - h) / (top - end).max(1.0)).clamp(0.0, 1.0);
                let k = wide[0] + (wide[1] - wide[0]) * t;
                let rise = if h > *top { (h - top) * (cap - 1.0) } else { -longer * t };
                add(p, add(mul(*across, a * (k - 1.0)), mul(*up, rise)))
            }
            Map::Band { along, cuts } => {
                let x = dot(p, *along);
                add(p, mul(*along, through(cuts, x) - x))
            }
            Map::Scale { mid, k } => add(*mid, mul(sub(p, *mid), *k)),
        }
    }

    fn points(&self, pts: &mut [Point]) {
        for q in pts {
            let p = self.at(q.p);
            for h in [&mut q.h_in, &mut q.h_out].into_iter().flatten() {
                *h = sub(self.at(add(q.p, *h)), p);
            }
            q.p = p;
        }
    }
}

fn eval(g: &Garment, e: &SeamEnd, t: f64) -> Option<V2> {
    let (pts, closed) = end_path(g, e)?;
    (e.segment < path::seg_count(pts.len(), closed)).then(|| path::seg(pts, e.segment).at(t))
}

fn box_of(p: &Panel, d: V2) -> (f64, f64) {
    path::flatten(&p.outline, true, 0.5).iter().map(|q| dot(*q, d)).fold((f64::MAX, f64::MIN), |m, x| (m.0.min(x), m.1.max(x)))
}

/// A line fitted to values over a flat piece: its direction on the piece, its slope and its value at the origin.
fn lean(flat: &[V2], value: impl Fn(usize) -> f64) -> Option<(V2, f64, f64)> {
    let n = flat.len() as f64;
    if flat.len() < 3 {
        return None;
    }
    let (mut m, mut v) = ([0.0; 2], 0.0);
    for (i, p) in flat.iter().enumerate() {
        m = add(m, *p);
        v += value(i);
    }
    (m, v) = (mul(m, 1.0 / n), v / n);
    let (mut xx, mut xy, mut yy, mut xv, mut yv) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (i, p) in flat.iter().enumerate() {
        let (d, w) = (sub(*p, m), value(i) - v);
        xx += d[0] * d[0];
        xy += d[0] * d[1];
        yy += d[1] * d[1];
        xv += d[0] * w;
        yv += d[1] * w;
    }
    let det = xx * yy - xy * xy;
    if det.abs() < 1.0e-6 {
        return None;
    }
    let g = [(xv * yy - yv * xy) / det, (yv * xx - xv * xy) / det];
    let slope = len(g);
    (slope > 0.2).then(|| (mul(g, 1.0 / slope), slope, v - dot(g, m)))
}

/// The nearer of the piece's own two directions, when a fitted one is within 25 degrees of it.
fn squared(d: V2) -> V2 {
    [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]].into_iter().find(|a| dot(*a, d) > 0.906).unwrap_or(d)
}

/// A piece as it is worn: flat points and where each is on the body.
pub struct Worn {
    pub id: u32,
    pub flat: Vec<V2>,
    pub at: Vec<[f32; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    Trunk,
    Arm(usize),
    Leg,
    Follow,
    Patch,
}

fn part_of(info: &Info, g: &Garment, p: &Panel, w: &Worn) -> Part {
    let below = |e: &SeamEnd| e.panel != p.id && e.inner.is_some() && g.panels.iter().any(|q| q.id == e.panel && q.layer < p.layer);
    let on = |s: &[SeamEnd]| s.iter().any(|e| e.panel == p.id);
    if g.seams.iter().any(|s| (on(&s.a) && s.b.iter().any(below)) || (on(&s.b) && s.a.iter().any(below))) {
        return Part::Patch;
    }
    let ((x0, x1), (y0, y1)) = (box_of(p, [1.0, 0.0]), box_of(p, [0.0, 1.0]));
    let (small, large) = ((x1 - x0).min(y1 - y0), (x1 - x0).max(y1 - y0));
    if small < BAND_HIGH && large / small.max(1.0) > BAND_LONG {
        return Part::Follow;
    }
    let n = w.at.len().max(1) as f64;
    for (k, arm) in info.arms.iter().enumerate() {
        let on = w
            .at
            .iter()
            .filter(|q| {
                let d: [f64; 3] = std::array::from_fn(|i| f64::from(q[i]) - arm.shoulder[i]);
                let t: f64 = (0..3).map(|i| d[i] * arm.axis[i]).sum();
                let c = arm.along(t.max(0.0)).0;
                let off = (0..3).map(|i| (f64::from(q[i]) - c[i]).powi(2)).sum::<f64>().sqrt();
                t > 10.0 && off < arm.radius(t) + 110.0
            })
            .count() as f64;
        if on / n > 0.6 {
            return Part::Arm(k);
        }
    }
    let deep = |q: &&[f32; 3]| f64::from(q[1]) < info.y_crotch - 60.0;
    let z = info.arms.first().map_or(0.0, |a| a.shoulder[2]);
    let between = w.at.iter().filter(deep).any(|q| q[0].abs() < 60.0 && (f64::from(q[2]) - z).abs() < 70.0);
    if between {
        return Part::Leg;
    }
    let low = w.at.iter().filter(|q| f64::from(q[1]) < info.y_neck + 20.0).count() as f64;
    if low / n > 0.5 {
        Part::Trunk
    } else {
        Part::Follow
    }
}

struct Trunk {
    up: V2,
    across: V2,
    h0: f64,
    a0: Option<f64>,
    front: bool,
}

/// The seams of a garment as pairs of sides, with the closed part of a zip left out: its sides grow alike.
fn pairs(g: &Garment) -> impl Iterator<Item = (&Vec<SeamEnd>, &Vec<SeamEnd>, bool)> {
    g.seams.iter().map(|s| (&s.a, &s.b, s.reversed))
}

fn trunks(info: &Info, g: &Garment, worn: &BTreeMap<u32, &Worn>, ids: &[u32]) -> BTreeMap<u32, Trunk> {
    let z = info.arms.first().map_or(0.0, |a| a.shoulder[2]);
    let mut out = BTreeMap::new();
    for id in ids {
        let (Some(w), Some(p)) = (worn.get(id), g.panels.iter().find(|p| p.id == *id)) else { continue };
        let up = squared(lean(&w.flat, |i| f64::from(w.at[i][1])).map_or([0.0, 1.0], |l| l.0));
        let mut across = [up[1], -up[0]];
        let n = w.at.len() as f64;
        let h0 = w.flat.iter().zip(&w.at).map(|(p, q)| f64::from(q[1]) - dot(*p, up)).sum::<f64>() / n;
        let near: Vec<(f64, f64)> = w.flat.iter().zip(&w.at).filter(|(_, q)| q[0].abs() < 90.0).map(|(p, q)| (dot(*p, across), f64::from(q[0]))).collect();
        let touches = w.at.iter().any(|q| q[0].abs() < SNAP as f32);
        let mut a0 = None;
        if touches && near.len() > 2 {
            let m = near.len() as f64;
            let (ma, mx) = (near.iter().map(|q| q.0).sum::<f64>() / m, near.iter().map(|q| q.1).sum::<f64>() / m);
            let (va, c) = near.iter().fold((0.0, 0.0), |s, q| (s.0 + (q.0 - ma).powi(2), s.1 + (q.0 - ma) * (q.1 - mx)));
            let slope = c / va.max(1.0e-9);
            if slope < 0.0 {
                across = mul(across, -1.0);
            }
            if slope.abs() > 0.3 {
                let (lo, hi) = box_of(p, across);
                let at = (ma - mx / slope) * if slope < 0.0 { -1.0 } else { 1.0 };
                let snapped = [lo, hi, (lo + hi) / 2.0].into_iter().min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs())).filter(|c| (c - at).abs() < SNAP);
                a0 = Some(snapped.unwrap_or(at));
            }
        }
        let front = w.at.iter().map(|q| f64::from(q[2]) - z).sum::<f64>() > 0.0;
        out.insert(*id, Trunk { up, across, h0, a0, front });
    }
    level(g, &mut out, ids);
    out
}

/// Where two sides of a seam meet: matching points of each, ten along it.
fn meets(g: &Garment, a: &[SeamEnd], b: &[SeamEnd], reversed: bool) -> Vec<((u32, V2), (u32, V2))> {
    let spread = |ends: &[SeamEnd]| -> Option<Vec<(u32, V2)>> {
        let whole = side_length(g, ends)?;
        let mut out = Vec::new();
        for k in 0..=10 {
            let mut rest = whole * k as f64 / 10.0;
            for (i, e) in ends.iter().enumerate() {
                let l = side_length(g, std::slice::from_ref(e))?;
                if rest <= l + 1.0e-6 || i + 1 == ends.len() {
                    let t = (rest / l.max(1.0e-9)).min(1.0);
                    out.push((e.panel, eval(g, e, e.t0 + (e.t1 - e.t0) * t)?));
                    break;
                }
                rest -= l;
            }
        }
        Some(out)
    };
    let (Some(x), Some(mut y)) = (spread(a), spread(b)) else { return Vec::new() };
    if reversed {
        y.reverse();
    }
    x.into_iter().zip(y).collect()
}

/// Gives neighbouring trunk pieces one height where they meet, and carries the distance from the centre line on to
/// pieces that do not reach it, the steepest seams first.
fn level(g: &Garment, t: &mut BTreeMap<u32, Trunk>, ids: &[u32]) {
    type Meet = Vec<((u32, V2), (u32, V2))>;
    let mut joins: Vec<(f64, Meet)> = Vec::new();
    for (a, b, reversed) in pairs(g) {
        let m = meets(g, a, b, reversed);
        let (Some(first), Some(last)) = (m.first(), m.last()) else { continue };
        let ((pa, _), (pb, _)) = *first;
        if pa == pb || m.iter().any(|q| q.0 .0 != pa || q.1 .0 != pb) {
            continue;
        }
        if let (Some(ta), true) = (t.get(&pa), t.contains_key(&pb)) {
            let d = sub(last.0 .1, first.0 .1);
            joins.push((dot(d, ta.up).abs() - dot(d, ta.across).abs(), m));
        }
    }
    joins.sort_by(|a, b| b.0.total_cmp(&a.0));
    let Some(start) = ids.iter().copied().filter(|i| t.contains_key(i)).max_by(|a, b| {
        let size = |i: &u32| g.panels.iter().find(|p| p.id == *i).map_or(0.0, |p| box_of(p, t[i].up).1 - box_of(p, t[i].up).0);
        size(a).total_cmp(&size(b))
    }) else {
        return;
    };
    let mut done = BTreeSet::from([start]);
    while let Some((_, m)) = joins.iter().find(|(_, m)| done.contains(&m[0].0 .0) != done.contains(&m[0].1 .0)) {
        let flip = !done.contains(&m[0].0 .0);
        let (from, to) = if flip { (m[0].1 .0, m[0].0 .0) } else { (m[0].0 .0, m[0].1 .0) };
        let n = m.len() as f64;
        let of = |q: &((u32, V2), (u32, V2))| if flip { (q.1 .1, q.0 .1) } else { (q.0 .1, q.1 .1) };
        let gap = m.iter().map(|q| t[&from].h0 + dot(of(q).0, t[&from].up) - dot(of(q).1, t[&to].up)).sum::<f64>() / n;
        if let Some(x) = t.get_mut(&to) {
            x.h0 = gap;
        }
        done.insert(to);
    }
    for _ in 0..ids.len() {
        for (steep, m) in &joins {
            let (a, b) = (m[0].0 .0, m[0].1 .0);
            if *steep < 0.0 || t[&a].a0.is_some() == t[&b].a0.is_some() {
                continue;
            }
            let flip = t[&a].a0.is_none();
            let (from, to) = if flip { (b, a) } else { (a, b) };
            let of = |q: &((u32, V2), (u32, V2))| if flip { (q.1 .1, q.0 .1) } else { (q.0 .1, q.1 .1) };
            let n = m.len() as f64;
            let out = m.iter().map(|q| dot(of(q).0, t[&from].across) - t[&from].a0.unwrap_or(0.0)).sum::<f64>() / n;
            let edge = m.iter().map(|q| dot(of(q).1, t[&to].across)).sum::<f64>() / n;
            let Some(p) = g.panels.iter().find(|p| p.id == to) else { continue };
            let (lo, hi) = box_of(p, t[&to].across);
            let inner = (edge - lo) < (hi - edge);
            if let Some(x) = t.get_mut(&to) {
                x.a0 = Some(if inner { edge - out.abs() } else { edge + out.abs() });
            }
        }
    }
}

fn follow_link(g: &mut Garment, source: u32) {
    let Some(from) = g.panels.iter().find(|p| p.id == source).cloned() else { return };
    let mut next = g.panels.iter().flat_map(|p| p.inner.iter().map(|i| i.id)).max().unwrap_or(0) + 1;
    for i in ffb_pattern::link::derived_of(g, source) {
        ffb_pattern::link::sync(&from, &mut g.panels[i], &mut next);
    }
}

struct Work<'a> {
    old: &'a Garment,
    new: Garment,
    maps: BTreeMap<u32, Map>,
    /// Inner lines a pocket is sewn to, which move as they are.
    held: BTreeSet<(u32, u32)>,
}

impl Work<'_> {
    fn put(&mut self, id: u32, map: Map) -> Result<(), String> {
        let (Some(was), Some(now)) = (self.old.panels.iter().find(|p| p.id == id), self.new.panels.iter_mut().find(|p| p.id == id)) else { return Ok(()) };
        if was.link.is_none() {
            let mut p = was.clone();
            map.points(&mut p.outline);
            for inner in &mut p.inner {
                if self.held.contains(&(id, inner.id)) {
                    let n = inner.points.len().max(1) as f64;
                    let mid = mul(inner.points.iter().fold([0.0; 2], |s, q| add(s, q.p)), 1.0 / n);
                    let by = sub(map.at(mid), mid);
                    inner.points.iter_mut().for_each(|q| q.p = add(q.p, by));
                } else {
                    map.points(&mut inner.points);
                }
            }
            for l in p.grain_line.iter_mut().flatten() {
                *l = map.at(*l);
            }
            for q in &mut p.prints {
                q.position = map.at(q.position);
            }
            dart::validate_outline(&p.outline).map_err(|e| format!("{} cannot be made in this size: {e}", if was.name.is_empty() { format!("panel {id}") } else { was.name.clone() }))?;
            let keep = (now.position, now.rotation, now.mirror);
            *now = p;
            (now.position, now.rotation, now.mirror) = keep;
            follow_link(&mut self.new, id);
        }
        for h in self.new.hardware.iter_mut().filter(|h| h.anchor.panel == id) {
            if let Some(o) = self.old.hardware.iter().find(|o| o.id == h.id) {
                h.anchor.point = map.at(o.anchor.point);
            }
        }
        self.maps.insert(id, map);
        self.spans(id);
        Ok(())
    }

    /// Puts the ends of every seam, zip and stitch that start or stop inside an edge where that place went.
    fn spans(&mut self, id: u32) {
        let (old, map) = (self.old, &self.maps[&id]);
        let Some(panel) = self.new.panels.iter().find(|p| p.id == id).cloned() else { return };
        let fix = |was: &SeamEnd, now: &mut SeamEnd| {
            if was.panel != id {
                return;
            }
            let Some((pts, closed)) = panel.path(was.inner) else { return };
            if was.segment >= path::seg_count(pts.len(), closed) {
                return;
            }
            let seg = path::seg(pts, was.segment);
            for (t, out) in [(was.t0, &mut now.t0), (was.t1, &mut now.t1)] {
                if (1.0e-6..=1.0 - 1.0e-6).contains(&t) {
                    if let Some(p) = eval(old, was, t) {
                        *out = seg.nearest(map.at(p)).0.clamp(0.0, 1.0);
                    }
                }
            }
        };
        let all = |was: &[SeamEnd], now: &mut [SeamEnd]| was.iter().zip(now).for_each(|(w, n)| fix(w, n));
        let g = &mut self.new;
        old.seams.iter().zip(&mut g.seams).for_each(|(w, n)| (all(&w.a, &mut n.a), all(&w.b, &mut n.b)).0);
        old.zippers.iter().zip(&mut g.zippers).for_each(|(w, n)| (all(&w.a, &mut n.a), all(&w.b, &mut n.b)).0);
        old.stitches.iter().zip(&mut g.stitches).for_each(|(w, n)| all(&w.spans, &mut n.spans));
        old.finishes.iter().zip(&mut g.finishes).for_each(|(w, n)| all(&w.spans, &mut n.spans));
    }

    /// How a seam's other side grew, for every seam end of a piece: the end, and the other side's new length over its old.
    fn pulls(&self, id: u32, settled: &BTreeSet<u32>) -> Vec<(SeamEnd, f64)> {
        let mut out = Vec::new();
        for (k, s) in self.old.seams.iter().enumerate() {
            for (own, other, other_new) in [(&s.a, &s.b, &self.new.seams[k].b), (&s.b, &s.a, &self.new.seams[k].a)] {
                if !own.iter().any(|e| e.panel == id) || other.iter().any(|e| e.panel == id || !settled.contains(&e.panel)) {
                    continue;
                }
                if let (Some(was), Some(now)) = (side_length(self.old, other), side_length(&self.new, other_new)) {
                    if was > 1.0 {
                        out.extend(own.iter().filter(|e| e.panel == id).map(|e| (e.clone(), now / was)));
                    }
                }
            }
        }
        out
    }

    /// The parts of a band along its length, each as long as the seam it is sewn to asks for.
    fn band(&self, p: &Panel, settled: &BTreeSet<u32>) -> Option<Map> {
        let along: V2 = { let (x, y) = (box_of(p, [1.0, 0.0]), box_of(p, [0.0, 1.0])); if x.1 - x.0 >= y.1 - y.0 { [1.0, 0.0] } else { [0.0, 1.0] } };
        let (lo, hi) = box_of(p, along);
        let mut parts: Vec<(f64, f64, f64)> = Vec::new();
        for (e, k) in self.pulls(p.id, settled) {
            let (Some(a), Some(b)) = (eval(self.old, &e, e.t0), eval(self.old, &e, e.t1)) else { continue };
            let (x, y) = (dot(a, along), dot(b, along));
            let whole = side_length(self.old, std::slice::from_ref(&e)).unwrap_or(0.0);
            if (x - y).abs() > 0.5 * whole && parts.iter().all(|q| x.max(y) <= q.0 + 1.0 || x.min(y) >= q.1 - 1.0) {
                parts.push((x.min(y), x.max(y), k));
            }
        }
        if parts.is_empty() {
            return None;
        }
        parts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let whole: f64 = parts.iter().map(|q| q.1 - q.0).sum();
        let mean = parts.iter().map(|q| (q.1 - q.0) * q.2).sum::<f64>() / whole.max(1.0e-6);
        let mut cuts = vec![(lo, lo)];
        let mut step = |to: f64, k: f64| {
            let last = cuts[cuts.len() - 1];
            if to > last.0 + 1.0e-6 {
                cuts.push((to, last.1 + (to - last.0) * k));
            }
        };
        for (a, b, k) in &parts {
            step(*a, mean);
            step(*b, *k);
        }
        step(hi, mean);
        Some(Map::Band { along, cuts })
    }
}

fn limb(p: &Panel, up: V2, top: f64, wide: [f64; 2], longer: f64) -> Map {
    let across = [up[1], -up[0]];
    let (lo, hi) = box_of(p, across);
    Map::Limb { up, across, mid: (lo + hi) / 2.0, top, end: box_of(p, up).0, wide, cap: 1.0, longer }
}

fn name(p: &Panel) -> String {
    if p.name.is_empty() { format!("Panel {}", p.id) } else { p.name.clone() }
}

/// The garment in the new size, with a report of what each piece is and how it grew.
pub fn regrade(info: &Info, old: &Garment, worn: &[Worn], c: &Change) -> Result<(Garment, Value), String> {
    let steps = c.steps();
    let worn: BTreeMap<u32, &Worn> = worn.iter().map(|w| (w.id, w)).collect();
    let mut parts: BTreeMap<u32, Part> = BTreeMap::new();
    for p in old.panels.iter().filter(|p| !p.state.disabled) {
        parts.insert(p.id, worn.get(&p.id).map_or(Part::Follow, |w| part_of(info, old, p, w)));
    }
    let of = |want: fn(&Part) -> bool| parts.iter().filter(|(_, q)| want(q)).map(|(i, _)| *i).collect::<Vec<u32>>();
    let (trunk, arms, legs, patches) = (of(|q| *q == Part::Trunk), of(|q| matches!(q, Part::Arm(_))), of(|q| *q == Part::Leg), of(|q| *q == Part::Patch));
    let panel = |id: u32| old.panels.iter().find(|p| p.id == id);
    let mut held = BTreeSet::new();
    for s in &old.seams {
        for (own, other) in [(&s.a, &s.b), (&s.b, &s.a)] {
            if own.iter().any(|e| patches.contains(&e.panel)) {
                held.extend(other.iter().filter_map(|e| e.inner.map(|i| (e.panel, i))));
            }
        }
    }
    let mut w = Work { old, new: old.clone(), maps: BTreeMap::new(), held };
    let mut settled: BTreeSet<u32> = BTreeSet::new();

    let frames = trunks(info, old, &worn, &trunk);
    let chest = info.y_armpit;
    let girth = [c.bust, c.waist, c.hip];
    for (id, t) in &frames {
        let reach = frames
            .iter()
            .filter(|(_, o)| o.front == t.front)
            .filter_map(|(i, o)| Some((panel(*i)?, o)))
            .map(|(p, o)| {
                let (lo, hi) = box_of(p, o.across);
                let a0 = o.a0.unwrap_or((lo + hi) / 2.0);
                (hi - a0).max(a0 - lo)
            })
            .fold(60.0, f64::max);
        let shoulder = info.arms.first().map_or(reach * 0.8, |a| a.shoulder[0].abs()).min(reach - 15.0);
        let neck = (info.neck_r + 12.0).min(shoulder - 20.0);
        let middle = panel(*id).map_or(0.0, |p| (box_of(p, t.across).0 + box_of(p, t.across).1) / 2.0);
        let a0 = t.a0.unwrap_or(middle);
        let map = Map::Trunk { up: t.up, across: t.across, h0: t.h0, a0, reach, levels: [chest, info.y_waist, info.y_hip, info.y_sp], marks: [neck, shoulder], girth, steps, long: c.length * LENGTH * steps };
        w.put(*id, map)?;
        settled.insert(*id);
    }

    let hip = info.measure("hip").max(700.0);
    for id in &legs {
        let (Some(p), Some(q)) = (panel(*id), worn.get(id)) else { continue };
        let up = squared(lean(&q.flat, |i| f64::from(q.at[i][1])).map_or([0.0, 1.0], |l| l.0));
        let h0 = q.flat.iter().zip(&q.at).map(|(p, a)| f64::from(a[1]) - dot(*p, up)).sum::<f64>() / q.flat.len().max(1) as f64;
        let k = (hip + c.hip) / hip;
        let mut m = limb(p, up, info.y_crotch - h0, [k, 1.0 + (k - 1.0) * AT_ANKLE], c.length * INSEAM * steps);
        if let Map::Limb { cap, top, .. } = &mut m {
            let rise = (box_of(p, up).1 - *top).max(1.0);
            *cap = 1.0 + RISE * steps / rise;
        }
        w.put(*id, m)?;
        settled.insert(*id);
    }

    for (k, arm) in info.arms.iter().enumerate() {
        let own: Vec<u32> = arms.iter().copied().filter(|i| parts[i] == Part::Arm(k)).collect();
        let mut made: Vec<(u32, Map, Vec<usize>)> = Vec::new();
        let mut round = 0.0;
        for id in &own {
            let (Some(p), Some(q)) = (panel(*id), worn.get(id)) else { continue };
            let along = |i: usize| (0..3).map(|j| (f64::from(q.at[i][j]) - arm.shoulder[j]) * arm.axis[j]).sum::<f64>();
            let up = squared(mul(lean(&q.flat, along).map_or([0.0, -1.0], |l| l.0), -1.0));
            let caps: Vec<usize> = old.seams.iter().enumerate().filter(|(_, s)| [(&s.a, &s.b), (&s.b, &s.a)].iter().any(|(x, y)| x.iter().any(|e| e.panel == *id) && y.iter().any(|e| trunk.contains(&e.panel)))).map(|(i, _)| i).collect();
            let low = caps.iter().flat_map(|i| old.seams[*i].a.iter().chain(&old.seams[*i].b)).filter(|e| e.panel == *id).flat_map(|e| [eval(old, e, e.t0), eval(old, e, e.t1)]).flatten().map(|q| dot(q, up)).fold(f64::MAX, f64::min);
            let top = if low == f64::MAX { box_of(p, up).1 } else { low };
            let (lo, hi) = box_of(p, [up[1], -up[0]]);
            round += hi - lo;
            made.push((*id, limb(p, up, top, [1.0, 1.0], c.length * SLEEVE * steps), caps));
        }
        for (id, mut m, caps) in made {
            let grow = (round + UPPER_ARM * steps).max(round * 0.6) / round.max(1.0);
            if let Map::Limb { wide, .. } = &mut m {
                *wide = [grow, 1.0 + (grow - 1.0) * AT_WRIST];
            }
            w.put(id, m.clone())?;
            let sides = |g: &Garment, own: bool| -> f64 {
                caps.iter().flat_map(|i| [(&g.seams[*i].a, &g.seams[*i].b), (&g.seams[*i].b, &g.seams[*i].a)]).filter(|(x, _)| x.iter().any(|e| e.panel == id)).filter_map(|(x, y)| side_length(g, if own { x } else { y })).sum()
            };
            let (cap0, hole0) = (sides(old, true), sides(old, false));
            if cap0 > 1.0 && hole0 > 1.0 {
                let want = cap0 * sides(&w.new, false) / hole0;
                let (mut lo, mut hi) = (0.4, 2.0);
                for _ in 0..24 {
                    let mid = (lo + hi) / 2.0;
                    if let Map::Limb { cap, .. } = &mut m {
                        *cap = mid;
                    }
                    if w.put(id, m.clone()).is_ok() && sides(&w.new, true) < want { lo = mid } else { hi = mid }
                }
                w.put(id, m)?;
            }
            settled.insert(id);
        }
    }

    for id in &patches {
        w.put(*id, Map::Stay)?;
    }
    let mut waiting = of(|q| *q == Part::Follow);
    let mut alone = Vec::new();
    while !waiting.is_empty() {
        let next = waiting.iter().position(|id| !w.pulls(*id, &settled).is_empty());
        let id = waiting.remove(next.unwrap_or(0));
        let Some(p) = panel(id) else { continue };
        let pulls = w.pulls(id, &settled);
        let map = match w.band(p, &settled) {
            Some(m) => m,
            None => {
                let ((x0, x1), (y0, y1)) = (box_of(p, [1.0, 0.0]), box_of(p, [0.0, 1.0]));
                let k = if pulls.is_empty() {
                    alone.push(name(p));
                    1.0 + c.bust / info.measure("bust").max(600.0)
                } else {
                    pulls.iter().map(|q| q.1).sum::<f64>() / pulls.len() as f64
                };
                Map::Scale { mid: [(x0 + x1) / 2.0, (y0 + y1) / 2.0], k }
            }
        };
        w.put(id, map)?;
        settled.insert(id);
    }

    let size = |p: &Panel| { let ((x0, x1), (y0, y1)) = (box_of(p, [1.0, 0.0]), box_of(p, [0.0, 1.0])); [((x1 - x0) * 10.0).round() / 10.0, ((y1 - y0) * 10.0).round() / 10.0] };
    let pieces: Vec<Value> = old
        .panels
        .iter()
        .filter_map(|p| {
            let now = w.new.panels.iter().find(|q| q.id == p.id)?;
            let what = match parts.get(&p.id)? { Part::Trunk => "body", Part::Arm(_) => "sleeve", Part::Leg => "leg", Part::Follow => "follows its seams", Part::Patch => "pocket or patch, kept" };
            Some(json!({"panel": p.id, "name": name(p), "graded_as": what, "was": size(p), "now": size(now)}))
        })
        .collect();
    let mut worst = (0.0f64, Value::Null);
    for (k, s) in old.seams.iter().enumerate() {
        let n = &w.new.seams[k];
        if let (Some(a), Some(b), Some(x), Some(y)) = (side_length(old, &s.a), side_length(old, &s.b), side_length(&w.new, &n.a), side_length(&w.new, &n.b)) {
            let off = (y - x * b / a.max(1.0)).abs();
            if off > worst.0 {
                worst = (off, json!({"seam": s.id, "off_mm": (off * 10.0).round() / 10.0}));
            }
        }
    }
    let mut report = json!({"pieces": pieces, "seams": old.seams.len(), "largest_seam_drift": worst.1});
    if !alone.is_empty() {
        report["guessed"] = json!(alone);
    }
    Ok((w.new, report))
}
