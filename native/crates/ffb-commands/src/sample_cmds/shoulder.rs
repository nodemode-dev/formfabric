//! The shoulder line of a body, and how much cloth it takes to get there from the chest line: both read off the
//! skin itself, so a front and a back are cut to their own length and their shoulder seams to one.

use std::sync::Arc;

use super::info::{len, lerp, sub, Info, V};

const STEP: f64 = 4.0;
const BAND: f64 = 8.0;

/// The seam line on top of one shoulder, from the neck outwards, by its length.
pub struct Ridge {
    line: Vec<(f64, V)>,
}

impl Ridge {
    pub fn total(&self) -> f64 {
        self.line.last().map_or(0.0, |p| p.0)
    }

    pub fn at(&self, s: f64) -> V {
        let last = self.line.len() - 1;
        let i = self.line.iter().position(|p| p.0 >= s).unwrap_or(last).max(1).min(last);
        let (a, b) = (self.line[i.saturating_sub(1)], self.line[i]);
        lerp(a.1, b.1, ((s - a.0) / (b.0 - a.0).max(1e-9)).clamp(0.0, 1.0))
    }

    /// The length from the neck out to a distance from the body's middle.
    pub fn out_to(&self, x: f64) -> f64 {
        self.line.iter().find(|p| p.1[0].abs() >= x).map_or(self.total(), |p| p.0)
    }
}

/// The upper convex hull of points sorted by their first value: a tape pulled tight over them.
fn taut(points: &[[f64; 2]]) -> Vec<usize> {
    let mut h: Vec<usize> = Vec::new();
    for i in 0..points.len() {
        while h.len() >= 2 {
            let (o, a, b) = (points[h[h.len() - 2]], points[h[h.len() - 1]], points[i]);
            if (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]) < 0.0 {
                break;
            }
            h.pop();
        }
        h.push(i);
    }
    h
}

impl Info {
    /// Where the plane at a distance `x` from the middle meets the skin below the jaw, as height and depth. Kept: one
    /// armhole is tried at many depths over the same slices.
    fn cut(&self, x: f64, arms: bool) -> Vec<[f64; 2]> {
        let key = (x.to_bits(), arms);
        if let Some(hit) = self.cuts.lock().ok().and_then(|c| c.get(&key).cloned()) {
            return hit.to_vec();
        }
        let made = Arc::new(self.slice(x, arms));
        if let Ok(mut c) = self.cuts.lock() {
            c.insert(key, made.clone());
        }
        made.to_vec()
    }

    fn slice(&self, x: f64, arms: bool) -> Vec<[f64; 2]> {
        let mut out = Vec::new();
        for t in &self.triangles {
            let p = t.map(|i| self.points[i as usize]);
            if !arms && t.iter().any(|i| self.arm_points[*i as usize]) {
                continue;
            }
            for k in 0..3 {
                let (a, b) = (p[k], p[(k + 1) % 3]);
                if (a[0] - x) * (b[0] - x) > 0.0 || (a[0] - b[0]).abs() < 1e-9 {
                    continue;
                }
                let q = lerp(a, b, (x - a[0]) / (b[0] - a[0]));
                if q[1] <= self.y_cut {
                    out.push([q[1], q[2]]);
                }
            }
        }
        out
    }

    /// The shoulder line on the side `sign` from `x0` outwards, over the top of the arm when it is longer than
    /// the shoulder. Pulled tight, so it spans the dip beside the neck as a seam does.
    pub fn ridge(&self, sign: f64, x0: f64, length: f64) -> Option<Ridge> {
        let mut top: Vec<V> = Vec::new();
        let mut x = x0;
        while x < x0 + length + 2.0 * STEP {
            if let Some(q) = self.cut(sign * x, true).into_iter().max_by(|a, b| a[0].total_cmp(&b[0])) {
                top.push([x, q[0], q[1]]);
            }
            x += STEP;
        }
        if top.len() < 3 {
            return None;
        }
        let keep = taut(&top.iter().map(|p| [p[0], p[1]]).collect::<Vec<_>>());
        let mut line: Vec<(f64, V)> = Vec::new();
        for i in keep {
            let p = [sign * top[i][0], top[i][1], top[i][2]];
            let s = line.last().map_or(0.0, |l: &(f64, V)| l.0 + len(sub(p, l.1)));
            line.push((s, p));
        }
        (line.len() > 1).then_some(Ridge { line })
    }

    /// The length of a tape from the chest line at `y0` up the front or the back to the shoulder line, in the
    /// plane at `x`, lying `d` off the skin.
    pub fn over(&self, x: f64, y0: f64, back: bool, d: f64) -> f64 {
        let s = if back { -1.0 } else { 1.0 };
        let Some(top) = self.cut(x, true).into_iter().max_by(|a, b| a[0].total_cmp(&b[0])) else { return self.y_neck - y0 };
        let mut side: Vec<[f64; 2]> = self.cut(x, false).into_iter().filter(|q| q[0] > y0 - BAND && q[0] < top[0]).map(|q| [q[0].max(y0), s * q[1]]).collect();
        let middle = s * self.ring(y0).c[1];
        let first = side.iter().filter(|q| q[1] > middle).min_by(|a, b| a[0].total_cmp(&b[0])).map_or(s * top[1], |q| q[1]);
        side.push([top[0], s * top[1]]);
        side.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        side.retain(|q| q[0] > y0);
        side.insert(0, [y0, first]);
        let line: Vec<[f64; 2]> = taut(&side).into_iter().map(|i| side[i]).collect();
        let run = |a: [f64; 2], b: [f64; 2]| ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        let length: f64 = line.windows(2).map(|w| run(w[0], w[1])).sum();
        let lean = |a: [f64; 2], b: [f64; 2]| (b[1] - a[1]).atan2(b[0] - a[0]);
        let turn = match line.len() {
            0..=2 => 0.0,
            n => (lean(line[0], line[1]) - lean(line[n - 2], line[n - 1])).abs(),
        };
        length + d * turn
    }
}
