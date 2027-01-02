//! Skin that went through other skin, set back. A place counts only when an edge of the skin truly passes through
//! a face of it. Two parts of the body that meet there each give way by half until they only touch; a fold close
//! to a joint, where the skin runs into itself, is smoothed out until it lies flat.

use std::collections::HashSet;

use ffb_sim::par;

use crate::flesh::{normals, Flesh};
use crate::math::*;

const CELL: f32 = 24.0;
/// How deep a point can lie inside another part and still be set back.
const REACH: f32 = 45.0;
/// Skin nearer than this at rest is one place that folds, farther apart it is two parts that meet.
const APART: f32 = 60.0;
/// The same across a joint, such as from the upper arm to the forearm, where a deep bend folds more skin.
const APART_BESIDE: f32 = 110.0;
/// The same between two fingers or toes, or a finger and the palm.
const APART_FINE: f32 = 4.0;
/// The gap left between two parts, in millimetres.
const GAP: f32 = 1.0;
/// How much that gap grows with every look that still finds a crossing: two edges can cross with no point near.
const WIDER: f32 = 0.5;
const MOST_CELLS: i32 = 256;
const SHARE_OUT: usize = 512;
/// How squarely a point has to lie before or behind a face to count: past its rim lies skin that curves away.
const SQUARE: f32 = 0.7;
const LOOKS: usize = 14;
const ROUNDS: usize = 6;
const RINGS: usize = 2;
const MOST_INSIDE: usize = 3000;

pub(crate) struct Crossing {
    pub edge: (u32, u32),
    pub triangle: u32,
}

type Cell = [i32; 3];

/// The faces by the cells they touch.
struct Grid {
    lo: Cell,
    size: [usize; 3],
    start: Vec<u32>,
    list: Vec<u32>,
}

impl Grid {
    fn new(x: &[V3], triangles: &[[u32; 3]]) -> Grid {
        let (lo, hi) = cells(x);
        let size: [usize; 3] = std::array::from_fn(|c| (hi[c] - lo[c] + 1).clamp(1, MOST_CELLS) as usize);
        let mut grid = Grid { lo, size, start: vec![0; size[0] * size[1] * size[2] + 1], list: Vec::new() };
        let of = |t: &[u32; 3]| cells(&t.map(|i| x[i as usize]));
        for t in triangles {
            let (a, b) = of(t);
            each(a, b, |c| {
                if let Some(i) = grid.index(c) {
                    grid.start[i + 1] += 1;
                }
            });
        }
        for i in 1..grid.start.len() {
            grid.start[i] += grid.start[i - 1];
        }
        let mut at = grid.start.clone();
        let mut list = vec![0u32; at.last().copied().unwrap_or(0) as usize];
        for (k, t) in triangles.iter().enumerate() {
            let (a, b) = of(t);
            each(a, b, |c| {
                if let Some(i) = grid.index(c) {
                    list[at[i] as usize] = k as u32;
                    at[i] += 1;
                }
            });
        }
        grid.list = list;
        grid
    }

    fn index(&self, c: Cell) -> Option<usize> {
        let at: [i32; 3] = std::array::from_fn(|k| c[k] - self.lo[k]);
        (0..3).all(|k| (0..self.size[k] as i32).contains(&at[k])).then(|| (at[0] as usize * self.size[1] + at[1] as usize) * self.size[2] + at[2] as usize)
    }

    fn get(&self, c: Cell) -> &[u32] {
        self.index(c).map_or(&[], |i| &self.list[self.start[i] as usize..self.start[i + 1] as usize])
    }
}

fn cells(points: &[V3]) -> (Cell, Cell) {
    let at = |f: fn(f32, f32) -> f32, start: f32| std::array::from_fn(|c| (points.iter().map(|p| p[c]).fold(start, f) / CELL).floor() as i32);
    (at(f32::min, f32::MAX), at(f32::max, f32::MIN))
}

fn each(lo: Cell, hi: Cell, mut f: impl FnMut(Cell)) {
    for a in lo[0]..=hi[0] {
        for b in lo[1]..=hi[1] {
            for c in lo[2]..=hi[2] {
                f([a, b, c]);
            }
        }
    }
}

/// The point of a triangle nearest `p`, as weights of its corners.
fn nearest(p: V3, a: V3, b: V3, c: V3) -> V3 {
    let (ab, ac, ap) = (sub(b, a), sub(c, a), sub(p, a));
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let bp = sub(p, b);
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3).max(1e-12);
        return [1.0 - v, v, 0.0];
    }
    let cp = sub(p, c);
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6).max(1e-12);
        return [1.0 - w, 0.0, w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 >= d3 && d5 >= d6 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-12);
        return [0.0, 1.0 - w, w];
    }
    let k = 1.0 / (va + vb + vc).max(1e-12);
    [1.0 - (vb + vc) * k, vb * k, vc * k]
}

fn passes(a: V3, b: V3, t: [V3; 3]) -> bool {
    let (d, e1, e2) = (sub(b, a), sub(t[1], t[0]), sub(t[2], t[0]));
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-9 {
        return false;
    }
    let (inv, s) = (1.0 / det, sub(a, t[0]));
    let u = dot(s, p) * inv;
    let q = cross(s, e1);
    let v = dot(d, q) * inv;
    let w = dot(e2, q) * inv;
    u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=1.0).contains(&w)
}

/// Where a point stands to the nearest face of another part: the face, the nearest point on it as weights, the way
/// out and the distance along it, negative inside.
struct Stand {
    triangle: u32,
    weights: V3,
    way: V3,
    signed: f32,
}

impl Flesh {
    fn rest_gap(&self, v: u32, t: &[u32; 3]) -> f32 {
        t.iter().map(|i| length(sub(self.rest[v as usize], self.rest[*i as usize]))).fold(f32::MAX, f32::min)
    }

    /// Whether a point and a face are both on the head, where they stand to each other as they do at rest.
    fn one_piece(&self, v: u32, t: &[u32; 3]) -> bool {
        self.on_head(v) && t.iter().all(|i| self.on_head(*i))
    }

    /// Whether a point and a face belong to two parts of the body that can meet, and not to one stretch of skin.
    fn two_parts(&self, v: u32, t: &[u32; 3]) -> bool {
        let gap = self.rest_gap(v, t);
        gap > if self.strangers(v, t[0]) { APART } else { APART_BESIDE } || (gap > APART_FINE && self.fine(v) && self.fine(t[0]) && self.strangers(v, t[0]))
    }

    /// Every edge that passes through a face it shares no point with, but for those that do so at rest.
    pub(crate) fn crossings(&self, x: &[V3]) -> Vec<Crossing> {
        self.crossings_in(x, &Grid::new(x, &self.triangles))
    }

    fn crossings_in(&self, x: &[V3], grid: &Grid) -> Vec<Crossing> {
        let boxes: Vec<(V3, V3)> = self
            .triangles
            .iter()
            .map(|t| {
                let c = t.map(|i| x[i as usize]);
                (std::array::from_fn(|i| c[0][i].min(c[1][i]).min(c[2][i])), std::array::from_fn(|i| c[0][i].max(c[1][i]).max(c[2][i])))
            })
            .collect();
        let mut by_point: Vec<Vec<(u32, u32)>> = vec![Vec::new(); x.len()];
        par::row_chunks(&mut by_point, 1, SHARE_OUT, |first, rows| {
            for (i, row) in rows.iter_mut().enumerate() {
                let a = (first + i) as u32;
                for &b in self.around(a as usize).filter(|b| **b > a) {
                    let (p, q) = (x[a as usize], x[b as usize]);
                    let (lo, hi) = cells(&[p, q]);
                    each(lo, hi, |c| {
                        for &k in grid.get(c) {
                            let (l, h) = &boxes[k as usize];
                            if (0..3).any(|i| p[i].max(q[i]) < l[i] || p[i].min(q[i]) > h[i]) {
                                continue;
                            }
                            let t = self.triangles[k as usize];
                            if t.contains(&a) || t.contains(&b) || !passes(p, q, t.map(|i| x[i as usize])) {
                                continue;
                            }
                            if !self.one_piece(a, &t) && !self.crossed_at_rest.contains(&(a, b, k)) && !row.contains(&(b, k)) {
                                row.push((b, k));
                            }
                        }
                    });
                }
            }
        });
        by_point.iter().enumerate().flat_map(|(a, row)| row.iter().map(move |(b, k)| Crossing { edge: (a as u32, *b), triangle: *k })).collect()
    }

    /// The faces of other parts near a point.
    fn others(&self, v: u32, x: &[V3], grid: &Grid) -> Vec<u32> {
        let p = x[v as usize];
        let (lo, hi) = cells(&[add(p, [REACH; 3]), sub(p, [REACH; 3])]);
        let mut out = Vec::new();
        each(lo, hi, |c| out.extend_from_slice(grid.get(c)));
        out.sort_unstable();
        out.dedup();
        out.retain(|k| {
            let t = self.triangles[*k as usize];
            self.two_parts(v, &t) && !self.one_piece(v, &t)
        });
        out
    }

    fn stand(&self, v: u32, others: &[u32], x: &[V3], n: &[V3]) -> Option<Stand> {
        let p = x[v as usize];
        let mut best: Option<(f32, u32, V3, V3)> = None;
        for &k in others {
            let t = self.triangles[k as usize];
            let q = t.map(|i| x[i as usize]);
            let w = nearest(p, q[0], q[1], q[2]);
            let at = add(add(scale(q[0], w[0]), scale(q[1], w[1])), scale(q[2], w[2]));
            let d = length(sub(p, at));
            if best.as_ref().is_none_or(|b| d < b.0) {
                best = Some((d, k, w, at));
            }
        }
        let (d, triangle, weights, at) = best?;
        let t = self.triangles[triangle as usize];
        let way = normalize((0..3).fold([0.0; 3], |s, i| add(s, scale(n[t[i] as usize], weights[i]))));
        let along = dot(sub(p, at), way);
        (d < 0.5 || along.abs() > SQUARE * d).then(|| Stand { triangle, weights, way, signed: if along < 0.0 { -d } else { d } })
    }

    /// Sets crossed skin back until nothing crosses; returns how many crossings are left.
    pub(crate) fn part(&self, x: &mut [V3]) -> usize {
        let mut best: Option<(usize, Vec<V3>)> = None;
        for look in 0..=LOOKS {
            let grid = Grid::new(x, &self.triangles);
            let found = self.crossings_in(x, &grid);
            if best.as_ref().is_none_or(|b| found.len() < b.0) {
                best = Some((found.len(), x.to_vec()));
            }
            if found.is_empty() || look == LOOKS {
                break;
            }
            let fold = self.folded(&found, x.len(), RINGS + look / 2);
            let inside = self.enclosed(x, &found, &grid);
            for _ in 0..ROUNDS {
                self.push(x, &inside, GAP + WIDER * look as f32);
                self.relax(x, &fold);
            }
        }
        best.map_or(0, |(left, kept)| {
            x.copy_from_slice(&kept);
            left
        })
    }

    /// One step of setting points out of, and the faces they lie in back from, each other until `gap` is between.
    fn push(&self, x: &mut [V3], inside: &[(u32, Vec<u32>)], gap: f32) {
        let n = normals(x, &self.triangles);
        let mut moves = vec![[0.0f32; 3]; x.len()];
        let mut weight = vec![0.0f32; x.len()];
        for (v, others) in inside {
            let Some(s) = self.stand(*v, others, x, &n).filter(|s| s.signed < gap) else { continue };
            let step = scale(s.way, 0.5 * (gap - s.signed));
            moves[*v as usize] = add(moves[*v as usize], step);
            weight[*v as usize] += 1.0;
            for (i, k) in self.triangles[s.triangle as usize].iter().zip(s.weights) {
                moves[*i as usize] = sub(moves[*i as usize], scale(step, k));
                weight[*i as usize] += k;
            }
        }
        for (m, w) in moves.iter_mut().zip(&weight) {
            *m = scale(*m, 1.0 / w.max(1.0));
        }
        let raw = moves.clone();
        self.smooth(&mut moves, 3);
        for ((p, m), r) in x.iter_mut().zip(&moves).zip(&raw) {
            *p = add(*p, if length(*m) < length(*r) { *r } else { *m });
        }
    }

    fn relax(&self, x: &mut [V3], fold: &[(u32, f32)]) {
        let to: Vec<V3> = fold
            .iter()
            .map(|(v, k)| {
                let count = self.around(*v as usize).len().max(1) as f32;
                let mean = scale(self.around(*v as usize).fold([0.0; 3], |s, j| add(s, x[*j as usize])), 1.0 / count);
                lerp(x[*v as usize], mean, *k)
            })
            .collect();
        for ((v, _), p) in fold.iter().zip(to) {
            x[*v as usize] = p;
        }
    }

    /// The points round the crossings of skin with itself, as many `rings` out, and how freely each may move.
    fn folded(&self, found: &[Crossing], count: usize, rings: usize) -> Vec<(u32, f32)> {
        let mut share = vec![0.0f32; count];
        let mut list: Vec<u32> = Vec::new();
        for c in found {
            let t = self.triangles[c.triangle as usize];
            if self.two_parts(c.edge.0, &t) {
                continue;
            }
            for v in [c.edge.0, c.edge.1, t[0], t[1], t[2]] {
                if share[v as usize] == 0.0 {
                    share[v as usize] = 0.8;
                    list.push(v);
                }
            }
        }
        let mut from = 0;
        for ring in 0..rings {
            let to = list.len();
            for i in from..to {
                for &w in self.around(list[i] as usize) {
                    if share[w as usize] == 0.0 {
                        share[w as usize] = 0.8 * (1.0 - (ring + 1) as f32 / (rings + 1) as f32);
                        list.push(w);
                    }
                }
            }
            from = to;
        }
        list.into_iter().map(|v| (v, share[v as usize])).collect()
    }

    /// The points inside another part, each with that part's faces near it: from the crossed edges on, over the
    /// skin, as far as it lies inside.
    fn enclosed(&self, x: &[V3], found: &[Crossing], grid: &Grid) -> Vec<(u32, Vec<u32>)> {
        let n = normals(x, &self.triangles);
        let mut seen: HashSet<u32> = HashSet::new();
        let mut next: Vec<u32> = Vec::new();
        for c in found {
            let t = self.triangles[c.triangle as usize];
            if self.two_parts(c.edge.0, &t) {
                next.extend([c.edge.0, c.edge.1, t[0], t[1], t[2]].iter().filter(|v| seen.insert(**v)));
            }
        }
        let mut out = Vec::new();
        while let Some(v) = next.pop() {
            let others = self.others(v, x, grid);
            let inside = self.stand(v, &others, x, &n).is_some_and(|s| s.signed < 0.0);
            if !others.is_empty() {
                out.push((v, others));
            }
            if inside && out.len() < MOST_INSIDE {
                next.extend(self.around(v as usize).filter(|w| seen.insert(**w)));
            }
        }
        out
    }
}
