use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ffb_pattern::{Panel, Place3D};

use super::drape::{placement_signature, rigid_fit};
use super::runtime::{lock, Core, Sheet as Sheets};
use super::SimState;
use crate::mesh_cmds::Built;
use crate::{Edit, Session};

type V2 = [f64; 2];
type V3 = [f32; 3];

const MAX_BINS: usize = 128;

#[derive(Debug, Clone)]
pub(crate) struct Source {
    key: u64,
    place: u64,
    built: Arc<Built>,
}

#[derive(Debug, Clone)]
pub(crate) struct Worn {
    pub key: u64,
    pub place: u64,
    pub points: Vec<V3>,
    built: Arc<Built>,
}

/// A piece that was cut from `whole` and moved on paper. `away` while the cut is undone.
#[derive(Debug)]
struct Kin {
    piece: u32,
    whole: u32,
    moved: V2,
    away: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Carry {
    posed: HashMap<u32, Source>,
    moved: HashSet<u32>,
    kin: Vec<Kin>,
}

fn sub(a: V2, b: V2) -> V2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: V2, b: V2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn on_edge(p: V2, a: V2, b: V2) -> f64 {
    let ab = sub(b, a);
    let l = dot(ab, ab);
    if l > 0.0 {
        (dot(sub(p, a), ab) / l).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn closest(p: V2, t: [V2; 3]) -> ([f64; 3], f64) {
    let [a, b, c] = t;
    let (u, v, w) = (sub(b, a), sub(c, a), sub(p, a));
    let area = u[0] * v[1] - u[1] * v[0];
    if area.abs() > 1e-12 {
        let y = (w[0] * v[1] - w[1] * v[0]) / area;
        let z = (u[0] * w[1] - u[1] * w[0]) / area;
        let x = 1.0 - y - z;
        if x >= 0.0 && y >= 0.0 && z >= 0.0 {
            return ([x, y, z], 0.0);
        }
    }
    let mut best = ([1.0, 0.0, 0.0], f64::MAX);
    for (i, j) in [(0usize, 1usize), (1, 2), (2, 0)] {
        let s = on_edge(p, t[i], t[j]);
        let q = [t[i][0] + (t[j][0] - t[i][0]) * s, t[i][1] + (t[j][1] - t[i][1]) * s];
        let d = sub(p, q);
        let far = dot(d, d);
        if far < best.1 {
            let mut bary = [0.0; 3];
            bary[i] = 1.0 - s;
            bary[j] = s;
            best = (bary, far);
        }
    }
    best
}

struct Sheet<'a> {
    rest: &'a [V2],
    triangles: &'a [[u32; 3]],
    low: V2,
    cell: f64,
    size: [usize; 2],
    bins: Vec<Vec<u32>>,
}

impl<'a> Sheet<'a> {
    fn new(rest: &'a [V2], triangles: &'a [[u32; 3]]) -> Option<Sheet<'a>> {
        let (low, high) = rest.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(l, h), p| ([l[0].min(p[0]), l[1].min(p[1])], [h[0].max(p[0]), h[1].max(p[1])]));
        let wide = sub(high, low);
        if triangles.is_empty() || !wide.iter().all(|x| x.is_finite() && *x >= 0.0) {
            return None;
        }
        let across = ((triangles.len() as f64 / 2.0).sqrt().ceil() as usize).clamp(1, MAX_BINS);
        let cell = (wide[0].max(wide[1]) / across as f64).max(1e-6);
        let size = wide.map(|x| ((x / cell).floor() as usize + 1).min(MAX_BINS + 1));
        let mut sheet = Sheet { rest, triangles, low, cell, size, bins: vec![Vec::new(); size[0] * size[1]] };
        for (i, t) in triangles.iter().enumerate() {
            let c = sheet.corners(*t)?;
            let from = sheet.bin([c[0][0].min(c[1][0]).min(c[2][0]), c[0][1].min(c[1][1]).min(c[2][1])]);
            let to = sheet.bin([c[0][0].max(c[1][0]).max(c[2][0]), c[0][1].max(c[1][1]).max(c[2][1])]);
            for y in from[1]..=to[1] {
                for x in from[0]..=to[0] {
                    sheet.bins[y * size[0] + x].push(i as u32);
                }
            }
        }
        Some(sheet)
    }

    fn corners(&self, t: [u32; 3]) -> Option<[V2; 3]> {
        Some([*self.rest.get(t[0] as usize)?, *self.rest.get(t[1] as usize)?, *self.rest.get(t[2] as usize)?])
    }

    fn bin(&self, p: V2) -> [usize; 2] {
        [0, 1].map(|k| (((p[k] - self.low[k]) / self.cell).floor().max(0.0) as usize).min(self.size[k] - 1))
    }

    fn find(&self, p: V2) -> Option<(usize, [f64; 3], f64)> {
        let at = self.bin(p);
        let edge = [0, 1].map(|k| p[k].clamp(self.low[k], self.low[k] + self.cell * self.size[k] as f64));
        let off = sub(p, edge);
        let off = dot(off, off).sqrt();
        let mut best: Option<(usize, [f64; 3], f64)> = None;
        for ring in 0..self.size[0].max(self.size[1]) {
            if let Some((_, _, far)) = best {
                if far <= 0.0 || far.sqrt() <= (ring as f64 - 1.0) * self.cell - off {
                    break;
                }
            }
            let (x0, x1) = (at[0].saturating_sub(ring), (at[0] + ring).min(self.size[0] - 1));
            let (y0, y1) = (at[1].saturating_sub(ring), (at[1] + ring).min(self.size[1] - 1));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    if x.abs_diff(at[0]).max(y.abs_diff(at[1])) != ring {
                        continue;
                    }
                    for i in &self.bins[y * self.size[0] + x] {
                        let i = *i as usize;
                        let Some(c) = self.corners(self.triangles[i]) else { continue };
                        let (bary, far) = closest(p, c);
                        if best.is_none_or(|b| far < b.2) {
                            best = Some((i, bary, far));
                        }
                    }
                }
            }
        }
        best
    }
}

fn tangents(c: [V2; 3], w: [V3; 3]) -> Option<[[f64; 3]; 2]> {
    let (u, v) = (sub(c[1], c[0]), sub(c[2], c[0]));
    let area = u[0] * v[1] - u[1] * v[0];
    if area.abs() < 1e-12 {
        return None;
    }
    let side = |k: usize| [0, 1, 2].map(|i| f64::from(w[k][i]) - f64::from(w[0][i]));
    let (a, b) = (side(1), side(2));
    let across = [0, 1, 2].map(|i| (a[i] * v[1] - b[i] * u[1]) / area);
    let along = [0, 1, 2].map(|i| (b[i] * u[0] - a[i] * v[0]) / area);
    let unit = |x: [f64; 3]| {
        let l = x.iter().map(|q| q * q).sum::<f64>().sqrt();
        (l > 1e-9).then(|| x.map(|q| q / l))
    };
    let x = unit(across)?;
    let lean: f64 = (0..3).map(|i| along[i] * x[i]).sum();
    let y = unit([0, 1, 2].map(|i| along[i] - x[i] * lean))?;
    Some([x, y])
}

/// Reads a worn sheet at the points of a new mesh of the same panel. A point outside the old outline goes on flat from
/// the nearest edge, at its own distance on paper, so a longer hem hangs on and is not stretched.
pub(crate) fn resample(rest: &[V2], triangles: &[[u32; 3]], worn: &[V3], at: &[V2]) -> Option<Vec<V3>> {
    if worn.len() != rest.len() {
        return None;
    }
    let sheet = Sheet::new(rest, triangles)?;
    at.iter()
        .map(|p| {
            let (i, bary, far) = sheet.find(*p)?;
            let t = triangles[i];
            let c = sheet.corners(t)?;
            let w = [worn[t[0] as usize], worn[t[1] as usize], worn[t[2] as usize]];
            let mut out = [0, 1, 2].map(|k| (0..3).map(|j| f64::from(w[j][k]) * bary[j]).sum::<f64>());
            if far > 1e-12 {
                let q = [0, 1].map(|k| (0..3).map(|j| c[j][k] * bary[j]).sum::<f64>());
                let d = sub(*p, q);
                if let Some([x, y]) = tangents(c, w) {
                    for k in 0..3 {
                        out[k] += x[k] * d[0] + y[k] * d[1];
                    }
                }
            }
            out.iter().all(|x| x.is_finite()).then(|| out.map(|x| x as f32))
        })
        .collect()
}

fn pose_of(panel: &Panel) -> Option<&Vec<V3>> {
    panel.place3d.as_ref().and_then(|p| p.pose.as_ref())
}

fn dress(panel: &mut Panel, pose: Vec<V3>, built: &Built) {
    let Some(place) = panel.place3d.as_mut() else { return };
    let rest: Vec<[f32; 2]> = built.mesh.positions.iter().map(|p| [p[0] as f32, p[1] as f32]).collect();
    if let Some((origin, rotation)) = rigid_fit(&rest, &pose, &built.mesh.triangles) {
        place.origin = origin;
        place.rotation = rotation;
        place.bend = 0.0;
    }
    place.pose = Some(pose);
}

/// The saved shape of `before`, read at the mesh `after` gets. Answers false when nothing is known to read it from.
pub(crate) fn follow(s: &mut Session, before: &Panel, after: &mut Panel) -> bool {
    let Some(pose) = pose_of(before).cloned() else { return false };
    let Some(source) = s.sim.carry.posed.get(&before.id).filter(|x| x.place == placement_signature(before)).cloned() else { return false };
    let ensured = s.mesh.ensure(after, false);
    let Ok(built) = ensured.built else { return false };
    let old = &source.built.mesh;
    let Some(next) = resample(&old.positions, &old.triangles, &pose, &built.mesh.positions) else { return false };
    dress(after, next, &built);
    s.sim.carry.posed.insert(after.id, Source { key: ensured.key, place: placement_signature(after), built });
    s.sim.carry.moved.insert(after.id);
    true
}

/// Leaves the pieces of a cut panel where the whole panel is seen now. `moved` is how far a piece went on paper.
pub(crate) fn part(s: &mut Session, whole: &Panel, pieces: [(&mut Panel, V2); 2]) {
    let ensured = s.mesh.ensure(whole, false);
    let Ok(old) = ensured.built else { return };
    let shown = match seen(&s.sim, whole, ensured.key, old.mesh.positions.len()) {
        Some(points) => points,
        None if whole.place3d.is_some() => ffb_mesh::layout::positions_3d(&old.mesh, whole),
        None => return,
    };
    let (worn, _) = shown.as_chunks::<3>();
    for (piece, moved) in pieces {
        let ensured = s.mesh.ensure(piece, false);
        let Ok(built) = ensured.built else { continue };
        let at: Vec<V2> = built.mesh.positions.iter().map(|p| sub(*p, moved)).collect();
        let Some(pose) = resample(&old.mesh.positions, &old.mesh.triangles, worn, &at) else { continue };
        piece.place3d = Some(Place3D { origin: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], bend: 0.0, pose: None });
        dress(piece, pose, &built);
        s.sim.carry.posed.insert(piece.id, Source { key: ensured.key, place: placement_signature(piece), built });
        s.sim.carry.moved.insert(piece.id);
        if piece.id != whole.id {
            s.sim.carry.kin.push(Kin { piece: piece.id, whole: whole.id, moved, away: false });
        }
    }
}

/// How far off the cloth the two halves of a binding start, so that neither starts in it.
const WRAP_MM: f64 = 2.0;

/// Hangs a strip that was just sewn to `line`, an edge of worn panels, on that edge as it is seen now. Each part of the
/// line is a panel and its points on paper, and `seam` is the height on the strip that is sewn to it. What lies past
/// the seam goes on outward from the edge, or lies back on both sides of the cloth when the strip wraps it.
pub(crate) fn hang(s: &mut Session, strip: &mut Panel, line: &[(Panel, Vec<V2>)], seam: f64, wraps: bool) -> bool {
    let ensured = s.mesh.ensure(strip, false);
    let Ok(built) = ensured.built else { return false };
    let length = |l: &[V2]| l.windows(2).map(|w| dot(sub(w[1], w[0]), sub(w[1], w[0])).sqrt()).sum::<f64>();
    let whole: f64 = line.iter().map(|l| length(&l.1)).sum();
    let across = built.mesh.positions.iter().map(|p| p[0]).fold(0.0, f64::max).max(1e-6);
    let mut pose = vec![None; built.mesh.positions.len()];
    let mut start = 0.0;
    for (k, (panel, points)) in line.iter().enumerate() {
        let host = s.mesh.ensure(panel, false);
        let Ok(mesh) = host.built else { return false };
        let worn = match seen(&s.sim, panel, host.key, mesh.mesh.positions.len()) {
            Some(x) => x,
            None if panel.place3d.is_some() => ffb_mesh::layout::positions_3d(&mesh.mesh, panel),
            None => return false,
        };
        let own = length(points);
        let outline = ffb_pattern::path::flatten(&panel.outline, true, 0.1);
        let front = if ffb_mesh::layout::mirrored_flat(panel) { -1.0 } else { 1.0 };
        let (mut who, mut at) = (Vec::new(), Vec::new());
        for (i, p) in built.mesh.positions.iter().enumerate() {
            let arc = (1.0 - p[0] / across) * whole - start;
            if pose[i].is_some() || (arc > own + 1e-6 && k + 1 < line.len()) {
                continue;
            }
            let mut rest = arc.clamp(0.0, own);
            let mut foot = (points[0], [1.0, 0.0]);
            for w in points.windows(2) {
                let d = sub(w[1], w[0]);
                let l = dot(d, d).sqrt();
                if l > 1e-9 {
                    let t = (rest / l).min(1.0);
                    foot = ([w[0][0] + d[0] * t, w[0][1] + d[1] * t], [d[0] / l, d[1] / l]);
                    if rest <= l {
                        break;
                    }
                    rest -= l;
                }
            }
            let (q, d) = foot;
            let mut inward = [-d[1], d[0]];
            if !ffb_pattern::polygon::contains(&outline, [q[0] + inward[0], q[1] + inward[1]]) {
                inward = [d[1], -d[0]];
            }
            let past = p[1] - seam;
            let go = if wraps { past.abs() } else { -past.abs() };
            let to = [q[0] + inward[0] * go, q[1] + inward[1] * go];
            who.push((i, if wraps && past.abs() > 1e-6 { past.signum() * WRAP_MM } else { 0.0 }));
            at.extend([to, [q[0] + inward[0], q[1] + inward[1]], [q[0] + inward[0] + inward[1], q[1] + inward[1] - inward[0]], [q[0] + inward[0] * 3.0, q[1] + inward[1] * 3.0]]);
        }
        let Some(found) = resample(&mesh.mesh.positions, &mesh.mesh.triangles, worn.as_chunks::<3>().0, &at) else { return false };
        for ((i, lift), q) in who.iter().zip(found.as_chunks::<4>().0) {
            let v = |k: usize| glam::DVec3::from(q[k].map(f64::from));
            let inward = v(3) - v(1);
            let n = (v(2) - v(1)).cross(inward).normalize_or_zero() * front;
            pose[*i] = Some((v(0) + n * *lift).as_vec3().to_array());
        }
        start += own;
    }
    let Some(pose) = pose.into_iter().collect::<Option<Vec<V3>>>() else { return false };
    strip.place3d.get_or_insert(Place3D { origin: [0.0; 3], rotation: [0.0, 0.0, 0.0, 1.0], bend: 0.0, pose: None });
    dress(strip, pose, &built);
    true
}

fn shape_now(c: &Core, panel: u32) -> Option<Sheets> {
    match c.worn.get(&panel) {
        Some(w) => Some((w.built.mesh.positions.clone(), w.built.mesh.triangles.clone(), w.points.clone())),
        None => c.sheet(panel),
    }
}

/// The pieces of cuts that an undo has just joined again, as one sheet with the rest of their panel.
fn joined(s: &SimState, c: &Core, live: &HashSet<u32>) -> HashMap<u32, Sheets> {
    let mut out: HashMap<u32, Sheets> = HashMap::new();
    for k in s.carry.kin.iter().rev().filter(|k| !k.away && !live.contains(&k.piece)) {
        let own = out.remove(&k.piece).or_else(|| shape_now(c, k.piece));
        let (Some(piece), Some(mut all)) = (own, out.remove(&k.whole).or_else(|| shape_now(c, k.whole))) else { continue };
        let first = all.0.len() as u32;
        all.0.extend(piece.0.iter().map(|p| sub(*p, k.moved)));
        all.1.extend(piece.1.iter().map(|t| t.map(|v| v + first)));
        all.2.extend(piece.2);
        out.insert(k.whole, all);
    }
    out
}

fn keep_saved(s: &mut Session) {
    for index in 0..s.garment.panels.len() {
        let before = s.garment.panels[index].clone();
        if pose_of(&before).is_none() {
            continue;
        }
        let Some(source) = s.sim.carry.posed.get(&before.id) else { continue };
        if source.place != placement_signature(&before) || s.mesh.ensure(&before, false).key == source.key {
            continue;
        }
        let mut after = before.clone();
        if follow(s, &before, &mut after) {
            s.garment.panels[index] = after.clone();
            s.history.amend_last(Edit::Panel { label: "Drape Update".into(), index, before: Some(Box::new(before)), after: Some(Box::new(after)) });
        }
    }
}

fn keep_live(s: &mut Session, stepped_back: bool) {
    let core = s.sim.core.clone();
    let mut c = lock(&core);
    if c.stepper.is_none() {
        c.worn.clear();
        return;
    }
    let live: HashSet<u32> = s.garment.panels.iter().map(|p| p.id).collect();
    let joined = if stepped_back { joined(&s.sim, &c, &live) } else { HashMap::new() };
    c.worn.retain(|id, _| live.contains(id));
    for panel in &s.garment.panels {
        let from = match c.worn.get(&panel.id) {
            Some(w) => (w.key, w.place),
            None => match c.slices.iter().find(|x| x.id == panel.id) {
                Some(x) => (x.key, x.place),
                None => continue,
            },
        };
        let place = placement_signature(panel);
        let ensured = s.mesh.ensure(panel, false);
        let stays = from.1 == place || stepped_back || s.sim.carry.moved.contains(&panel.id);
        let home = c.slices.iter().any(|x| x.id == panel.id && x.key == ensured.key && x.place == place);
        let Ok(built) = ensured.built else { continue };
        if !stays || home {
            c.worn.remove(&panel.id);
            continue;
        }
        if from.0 == ensured.key {
            if let Some(w) = c.worn.get_mut(&panel.id) {
                w.place = place;
            }
            continue;
        }
        let now = joined.get(&panel.id).cloned().or_else(|| shape_now(&c, panel.id));
        let points = now.and_then(|(rest, triangles, x)| resample(&rest, &triangles, &x, &built.mesh.positions));
        match points {
            Some(points) => c.worn.insert(panel.id, Worn { key: ensured.key, place, points, built }),
            None => c.worn.remove(&panel.id),
        };
    }
}

fn remember(s: &mut Session, stepped_back: bool) {
    let mut kin = std::mem::take(&mut s.sim.carry.kin);
    let gone = |k: &Kin| !s.garment.panels.iter().any(|p| p.id == k.piece);
    if stepped_back {
        kin.iter_mut().for_each(|k| k.away = gone(k));
    } else {
        kin.retain(|k| !k.away && !gone(k));
    }
    let mut posed = HashMap::new();
    for panel in &s.garment.panels {
        let Some(pose) = pose_of(panel) else { continue };
        let ensured = s.mesh.ensure(panel, false);
        let Ok(built) = ensured.built else { continue };
        if built.mesh.positions.len() == pose.len() {
            posed.insert(panel.id, Source { key: ensured.key, place: placement_signature(panel), built });
        }
    }
    s.sim.carry = Carry { posed, moved: HashSet::new(), kin };
}

pub(crate) fn after_change(s: &mut Session, command: &str) {
    if cfg!(target_arch = "wasm32") {
        return;
    }
    let stepped_back = command.starts_with("history.");
    if matches!(command, "file.new" | "file.open" | "sample.load") {
        lock(&s.sim.core).worn.clear();
        s.sim.carry.kin.clear();
    } else {
        if !stepped_back {
            keep_saved(s);
        }
        keep_live(s, stepped_back);
    }
    remember(s, stepped_back);
}

/// Where a panel's mesh is seen now: carried over from the drape, in the drape, or in its saved shape.
pub(crate) fn seen(sim: &SimState, panel: &Panel, key: u64, count: usize) -> Option<Vec<f32>> {
    let place = placement_signature(panel);
    {
        let c = lock(&sim.core);
        if let Some(w) = c.worn.get(&panel.id).filter(|w| w.key == key && w.place == place) {
            return Some(w.points.iter().flatten().copied().collect());
        }
        if let (Some(st), Some(x)) = (c.stepper.as_ref(), c.slices.iter().find(|x| x.id == panel.id && x.key == key && x.place == place)) {
            if let Some(points) = st.positions().get(x.start..x.start + x.count) {
                return Some(points.iter().flatten().copied().collect());
            }
        }
    }
    pose_of(panel).filter(|p| p.len() == count).map(|p| p.iter().flatten().copied().collect())
}
