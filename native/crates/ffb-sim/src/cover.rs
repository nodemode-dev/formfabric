use std::collections::HashMap;

use glam::{DVec2, DVec3};

use crate::energy::LinkElem;
use crate::{Cloth, WELDED};

/// How far the two outlines of a piece sewn flat may differ on average. A piece gathered or stretched onto its line
/// has no one place under each of its points, so contact alone keeps it outside.
const FLAT: f64 = 6.0;

/// A point of a piece sewn on top of another, or of the cloth below it, and where it lies on the other when both are
/// flat. `side` is 1 for a point on top and -1 for one below.
#[derive(Debug, Clone, Copy)]
pub struct Cover {
    pub v: u32,
    pub on: [u32; 3],
    pub w: [f64; 3],
    pub side: f64,
}

/// Turns and moves a flat piece without stretching it.
struct Rigid {
    turn: DVec2,
    from: DVec2,
    to: DVec2,
}

impl Rigid {
    fn fit(pairs: &[(DVec2, DVec2)]) -> Option<Rigid> {
        if pairs.len() < 3 {
            return None;
        }
        let n = pairs.len() as f64;
        let (from, to) = (pairs.iter().map(|p| p.0).sum::<DVec2>() / n, pairs.iter().map(|p| p.1).sum::<DVec2>() / n);
        let turn = pairs.iter().map(|(a, b)| DVec2::new((*a - from).dot(*b - to), (*a - from).perp_dot(*b - to))).sum::<DVec2>().normalize_or_zero();
        let fit = Rigid { turn, from, to };
        let off = pairs.iter().map(|(a, b)| fit.there(*a).distance(*b)).sum::<f64>() / n;
        (turn != DVec2::ZERO && off < FLAT).then_some(fit)
    }

    fn there(&self, p: DVec2) -> DVec2 {
        self.to + self.turn.rotate(p - self.from)
    }

    fn back(&self, p: DVec2) -> DVec2 {
        self.from + DVec2::new(self.turn.x, -self.turn.y).rotate(p - self.to)
    }
}

fn inside(p: DVec2, a: DVec2, b: DVec2, c: DVec2) -> Option<[f64; 3]> {
    let whole = (b - a).perp_dot(c - a);
    if whole.abs() < 1.0e-9 {
        return None;
    }
    let w = [(b - p).perp_dot(c - p) / whole, (c - p).perp_dot(a - p) / whole, (a - p).perp_dot(b - p) / whole];
    w.iter().all(|k| *k >= -1.0e-6).then_some(w)
}

/// Finds which points lie over which triangle, for every piece whose stitches hold it flat on a lower layer.
pub fn covers(cloth: &Cloth, links: &[LinkElem]) -> Vec<Cover> {
    let rest = |i: u32| cloth.rest.get(i as usize).map_or(DVec2::ZERO, |p| DVec2::new(p[0] as f64, p[1] as f64));
    let panel = |i: u32| cloth.vertex_panel.get(i as usize).copied().unwrap_or(WELDED);
    let layer = |i: u32| cloth.vertex_layer.get(i as usize).copied().unwrap_or(0);
    let mut sewn: HashMap<(u32, u32), Vec<(DVec2, DVec2)>> = HashMap::new();
    let mut stitched = vec![false; cloth.positions.len()];
    for l in links {
        l.v[..l.n].iter().for_each(|&v| stitched[v as usize] = true);
        let (a, b) = (l.v[0], l.v[1]);
        if panel(a) == WELDED || panel(b) == WELDED || layer(a) == layer(b) {
            continue;
        }
        let other: DVec2 = (1..l.n).map(|k| rest(l.v[k]) * -l.c[k]).sum();
        if layer(a) > layer(b) {
            sewn.entry((panel(a), panel(b))).or_default().push((rest(a), other));
        } else {
            sewn.entry((panel(b), panel(a))).or_default().push((other, rest(a)));
        }
    }
    let mut keys: Vec<(u32, u32)> = sewn.keys().copied().collect();
    keys.sort_unstable();
    let mut out = Vec::new();
    for key in keys {
        let Some(fit) = Rigid::fit(&sewn[&key]) else { continue };
        let of = |id: u32| cloth.triangles.iter().filter(move |t| t.iter().all(|i| panel(*i) == id));
        let (top, under): (Vec<_>, Vec<_>) = (of(key.0).collect(), of(key.1).collect());
        for v in 0..cloth.positions.len() as u32 {
            let (on, p, side) = match panel(v) {
                id if id == key.0 => (&under, fit.there(rest(v)), 1.0),
                id if id == key.1 => (&top, fit.back(rest(v)), -1.0),
                _ => continue,
            };
            if stitched[v as usize] {
                continue;
            }
            if let Some((t, w)) = on.iter().find_map(|t| inside(p, rest(t[0]), rest(t[1]), rest(t[2])).map(|w| (t, w))) {
                out.push(Cover { v, on: **t, w, side });
            }
        }
    }
    out
}

/// Lifts every covered pair apart to `gap`, on the side each belongs on, however deep one got behind the other.
pub fn lift(x: &mut [DVec3], covers: &[Cover], inv_mass: &[f64], gap: impl Fn(&Cover) -> f64, most: f64) {
    for c in covers {
        let [a, b, d] = c.on.map(|i| x[i as usize]);
        let n = (b - a).cross(d - a).normalize_or_zero() * c.side;
        let deep = gap(c) - (x[c.v as usize] - (a * c.w[0] + b * c.w[1] + d * c.w[2])).dot(n);
        if n == DVec3::ZERO || deep <= 0.0 {
            continue;
        }
        let whole = inv_mass[c.v as usize] + (0..3).map(|k| c.w[k] * c.w[k] * inv_mass[c.on[k] as usize]).sum::<f64>();
        if whole < 1.0e-18 {
            continue;
        }
        let push = n * (deep.min(most) / whole);
        x[c.v as usize] += push * inv_mass[c.v as usize];
        for k in 0..3 {
            x[c.on[k] as usize] -= push * (inv_mass[c.on[k] as usize] * c.w[k]);
        }
    }
}
