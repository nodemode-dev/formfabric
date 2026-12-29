use std::f64::consts::{FRAC_PI_2, PI, TAU};

use serde::{Deserialize, Serialize};

use crate::{Inner, InnerKind, InnerRole, Point, PointKind};

pub const MAX_PARTICLES: f64 = 64_000.0;
const MAX_ARC_STEP: f64 = FRAC_PI_2 / 2.0;
const PLEAT_GAP: f64 = 3.0;
const STITCH_DROP: f64 = 6.0;
const COLUMNS_PER_PLEAT: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkirtKind {
    Straight,
    #[default]
    ALine,
    Circle,
    HalfCircle,
    QuarterCircle,
    Gored,
    Knife,
    Box,
    Dirndl,
}

impl SkirtKind {
    pub const NAMES: [&'static str; 9] = ["straight", "a_line", "circle", "half_circle", "quarter_circle", "gored", "knife", "box", "dirndl"];

    pub fn parse(name: &str) -> Option<SkirtKind> {
        Some(match name {
            "straight" => SkirtKind::Straight,
            "a_line" => SkirtKind::ALine,
            "circle" => SkirtKind::Circle,
            "half_circle" => SkirtKind::HalfCircle,
            "quarter_circle" => SkirtKind::QuarterCircle,
            "gored" => SkirtKind::Gored,
            "knife" => SkirtKind::Knife,
            "box" => SkirtKind::Box,
            "dirndl" => SkirtKind::Dirndl,
            _ => return None,
        })
    }

    fn label(self) -> &'static str {
        match self {
            SkirtKind::Straight => "Straight Skirt",
            SkirtKind::ALine => "A-Line Skirt",
            SkirtKind::Circle => "Circle Skirt",
            SkirtKind::HalfCircle => "Half Circle Skirt",
            SkirtKind::QuarterCircle => "Quarter Circle Skirt",
            SkirtKind::Gored => "Gored Skirt",
            SkirtKind::Knife => "Knife Pleated Skirt",
            SkirtKind::Box => "Box Pleated Skirt",
            SkirtKind::Dirndl => "Dirndl Skirt",
        }
    }

    pub fn banded(self) -> bool {
        matches!(self, SkirtKind::Knife | SkirtKind::Box | SkirtKind::Dirndl)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SkirtSpec {
    pub kind: SkirtKind,
    pub waist: f64,
    pub hip: f64,
    pub hip_depth: f64,
    pub length: f64,
    pub ease: f64,
    pub flare: f64,
    pub gores: u32,
    pub pleats: u32,
    pub depth: f64,
    pub ratio: f64,
    pub open: f64,
    pub band: f64,
    pub particle_distance: f64,
}

impl Default for SkirtSpec {
    fn default() -> Self {
        SkirtSpec { kind: SkirtKind::ALine, waist: 700.0, hip: 960.0, hip_depth: 200.0, length: 600.0, ease: 40.0, flare: 0.0, gores: 0, pleats: 0, depth: 0.0, ratio: 0.0, open: 0.6, band: 35.0, particle_distance: 0.0 }
    }
}

impl SkirtSpec {
    pub fn resolved(&self) -> SkirtSpec {
        let mut s = self.clone();
        let k = s.kind;
        if s.gores == 0 {
            s.gores = match k {
                SkirtKind::Gored => 6,
                _ => 2,
            };
        }
        if s.flare <= 0.0 && !matches!(k, SkirtKind::Straight) {
            s.flare = match k {
                SkirtKind::ALine => 8.0,
                SkirtKind::Gored => 10.0,
                _ => 0.0,
            };
        }
        if s.pleats == 0 {
            s.pleats = match k {
                SkirtKind::Knife => 16,
                SkirtKind::Box => 8,
                _ => 0,
            };
        }
        if s.depth <= 0.0 {
            s.depth = 25.0;
        }
        s.depth = s.depth.clamp(3.0, 45.0);
        if s.ratio <= 0.0 {
            s.ratio = 2.0;
        }
        if s.particle_distance <= 0.0 {
            s.particle_distance = match k {
                SkirtKind::Knife | SkirtKind::Box => (2.0 * s.depth / COLUMNS_PER_PLEAT).clamp(4.0, 22.0),
                _ => 15.0,
            };
        }
        s.hip_depth = s.hip_depth.clamp(50.0, (s.length * 0.85).max(50.0));
        s.open = s.open.clamp(0.0, 1.0);
        s
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Wrap {
    Profile { half: Vec<[f64; 2]> },
    Polar { radius: f64, theta: [f64; 2] },
    Pleated { width: f64, units: Vec<f64>, depth: f64, boxed: bool },
    Band { width: f64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct GenPanel {
    pub name: String,
    pub outline: Vec<Point>,
    pub inner: Vec<Inner>,
    pub wrap: Wrap,
    pub left: Vec<usize>,
    pub right: Vec<usize>,
    pub top: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GenSpan {
    pub panel: usize,
    pub segment: usize,
    pub t0: f64,
    pub t1: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GenSeam {
    pub a: Vec<GenSpan>,
    pub b: Vec<GenSpan>,
    pub reversed: bool,
    pub ratio: f64,
    pub gather: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GenSkirt {
    pub title: String,
    pub spec: SkirtSpec,
    pub panels: Vec<GenPanel>,
    pub ring: Vec<usize>,
    pub band: Option<usize>,
    pub seams: Vec<GenSeam>,
    pub stitches: Vec<(usize, [f64; 2], [f64; 2])>,
    pub warnings: Vec<String>,
    pub particles: f64,
}

fn corner(p: [f64; 2]) -> Point {
    Point { p, kind: PointKind::Corner, h_in: None, h_out: None }
}

fn arc(points: &mut Vec<Point>, radius: f64, from: f64, to: f64) -> usize {
    let steps = ((to - from).abs() / MAX_ARC_STEP).ceil().max(1.0) as usize;
    let d = (to - from) / steps as f64;
    let k = 4.0 / 3.0 * (d / 4.0).tan() * radius;
    let at = |a: f64| [radius * a.cos(), radius * a.sin()];
    let tangent = |a: f64| [-a.sin(), a.cos()];
    for i in 0..steps {
        let a = from + d * i as f64;
        let b = a + d;
        let ta = tangent(a);
        let tb = tangent(b);
        if i == 0 {
            points.push(Point { p: at(a), kind: PointKind::Corner, h_in: None, h_out: Some([ta[0] * k, ta[1] * k]) });
        } else if let Some(last) = points.last_mut() {
            last.h_out = Some([ta[0] * k, ta[1] * k]);
            last.kind = PointKind::Smooth;
        }
        points.push(Point { p: at(b), kind: PointKind::Corner, h_in: Some([-tb[0] * k, -tb[1] * k]), h_out: None });
    }
    steps
}

fn profile_panel(name: String, half: Vec<[f64; 2]>) -> GenPanel {
    let mut outline = Vec::new();
    let bottom = half[half.len() - 1];
    outline.push(corner([-bottom[1], -bottom[0]]));
    for q in half.iter().rev() {
        outline.push(corner([q[1], -q[0]]));
    }
    for q in half.iter().take(half.len() - 1) {
        outline.push(corner([-q[1], -q[0]]));
    }
    let n = half.len();
    let right: Vec<usize> = (1..n).collect();
    let top = vec![n];
    let left: Vec<usize> = (n + 1..2 * n).collect();
    GenPanel { name, outline, inner: Vec::new(), wrap: Wrap::Profile { half }, left, right, top }
}

fn sector_panel(name: String, radius: f64, length: f64, sweep: f64) -> GenPanel {
    let (a, b) = (-FRAC_PI_2 - sweep / 2.0, -FRAC_PI_2 + sweep / 2.0);
    let mut outline = Vec::new();
    let k = arc(&mut outline, radius + length, a, b);
    let mut inner_arc = Vec::new();
    arc(&mut inner_arc, radius, b, a);
    outline.extend(inner_arc);
    let right = vec![k];
    let top: Vec<usize> = (k + 1..2 * k + 1).collect();
    let left = vec![2 * k + 1];
    GenPanel { name, outline, inner: Vec::new(), wrap: Wrap::Polar { radius, theta: [a, b] }, left, right, top }
}

fn rect_panel(name: String, width: f64, length: f64, wrap: Wrap) -> GenPanel {
    let (w, l) = (width / 2.0, length);
    let outline = vec![corner([-w, -l]), corner([w, -l]), corner([w, 0.0]), corner([-w, 0.0])];
    GenPanel { name, outline, inner: Vec::new(), wrap, left: vec![3], right: vec![1], top: vec![2] }
}

fn fold_line(x: f64, length: f64, angle: f64, strength: f64, torsion: f64) -> Inner {
    Inner {
        id: 0,
        kind: InnerKind::Line,
        points: vec![corner([x, 0.0]), corner([x, -length])],
        closed: false,
        fold_angle: angle,
        fold_strength: strength,
        role: InnerRole::Fold,
        torsion,
        ..Inner::default()
    }
}

impl Wrap {
    pub fn width(&self, v: f64) -> f64 {
        match self {
            Wrap::Profile { half } => 2.0 * half_at(half, v),
            Wrap::Polar { radius, theta } => (theta[1] - theta[0]) * (radius + v.max(0.0)),
            Wrap::Pleated { width, .. } => *width,
            Wrap::Band { width } => *width,
        }
    }

    pub fn folded_width(&self, v: f64, open: f64) -> f64 {
        match self {
            Wrap::Pleated { width, units, depth, boxed } => width - units.len() as f64 * if *boxed { 4.0 } else { 2.0 } * depth * open,
            other => other.width(v),
        }
    }

    pub fn locate(&self, p: [f64; 2], open: f64) -> (f64, f64, f64) {
        match self {
            Wrap::Profile { half } => {
                let v = -p[1];
                (p[0] + half_at(half, v), v, 0.0)
            }
            Wrap::Polar { radius, theta } => {
                let r = (p[0] * p[0] + p[1] * p[1]).sqrt();
                let mut a = p[1].atan2(p[0]);
                if a > FRAC_PI_2 {
                    a -= TAU;
                }
                ((a - theta[0]) * r, r - radius, 0.0)
            }
            Wrap::Band { width } => (p[0] + width / 2.0, -p[1], 0.0),
            Wrap::Pleated { width, units, depth, boxed } => {
                let s = p[0] + width / 2.0;
                let d = *depth;
                let halves: Vec<f64> = if *boxed { units.iter().flat_map(|x| [*x, x + 2.0 * d]).collect() } else { units.clone() };
                let mut along = s;
                let mut off = 0.0;
                for x0 in halves {
                    if s <= x0 {
                        break;
                    }
                    let t = s - x0;
                    if t < d {
                        along -= 2.0 * open * t;
                        off = -open * PLEAT_GAP;
                        break;
                    } else if t < 2.0 * d {
                        along -= 2.0 * open * d;
                        off = -open * PLEAT_GAP * (1.0 - (t - d) / d);
                        break;
                    }
                    along -= 2.0 * open * d;
                }
                (along, -p[1], off)
            }
        }
    }
}

fn half_at(half: &[[f64; 2]], v: f64) -> f64 {
    let v = v.clamp(half[0][0], half[half.len() - 1][0]);
    for w in half.windows(2) {
        if v <= w[1][0] {
            let f = if w[1][0] > w[0][0] { (v - w[0][0]) / (w[1][0] - w[0][0]) } else { 0.0 };
            return w[0][1] + (w[1][1] - w[0][1]) * f;
        }
    }
    half[half.len() - 1][1]
}

fn side_seams(ring: &[usize], panels: &[GenPanel]) -> Vec<GenSeam> {
    let n = ring.len();
    (0..n)
        .map(|i| {
            let (p, q) = (ring[i], ring[(i + 1) % n]);
            let a = panels[p].right.iter().map(|s| GenSpan { panel: p, segment: *s, t0: 0.0, t1: 1.0 }).collect();
            let b = panels[q].left.iter().map(|s| GenSpan { panel: q, segment: *s, t0: 0.0, t1: 1.0 }).collect();
            GenSeam { a, b, reversed: true, ratio: 1.0, gather: false }
        })
        .collect()
}

fn area_particles(width: f64, length: f64, d: f64) -> f64 {
    width * length / (0.433 * d * d)
}

pub fn skirt(spec: &SkirtSpec) -> Result<GenSkirt, String> {
    let s = spec.resolved();
    for (name, value, lo, hi) in [("waist", s.waist, 300.0, 2500.0), ("hip", s.hip, 300.0, 3000.0), ("length", s.length, 100.0, 1800.0), ("ease", s.ease, 0.0, 400.0)] {
        if !value.is_finite() || value < lo || value > hi {
            return Err(format!("{name} must be from {lo} to {hi} mm"));
        }
    }
    let waist = s.waist + s.ease.min(15.0);
    let hip = s.hip.max(s.waist) + s.ease;
    let (l, hd) = (s.length, s.hip_depth);
    let title = s.kind.label().to_string();
    let mut warnings = Vec::new();
    let mut panels: Vec<GenPanel> = Vec::new();
    let mut stitches = Vec::new();
    let mut particles = 0.0;
    let d = s.particle_distance;
    match s.kind {
        SkirtKind::Straight | SkirtKind::ALine | SkirtKind::Gored => {
            let n = if s.kind == SkirtKind::Gored { s.gores.clamp(3, 24) } else { 2 };
            let flare = if s.kind == SkirtKind::Straight { 0.0 } else { s.flare.clamp(0.0, 40.0) };
            let (ww, hw) = (waist / (2.0 * n as f64), hip / (2.0 * n as f64));
            let hem = hw + (l - hd) * flare.to_radians().tan();
            for i in 0..n {
                let name = match (n, i) {
                    (2, 0) => "Skirt Front".to_string(),
                    (2, _) => "Skirt Back".to_string(),
                    _ => format!("Gore {}", i + 1),
                };
                panels.push(profile_panel(name, vec![[0.0, ww], [hd, hw], [l, hem]]));
                particles += area_particles(2.0 * hem.max(hw), l, d);
            }
        }
        SkirtKind::Circle | SkirtKind::HalfCircle | SkirtKind::QuarterCircle => {
            let fraction = match s.kind {
                SkirtKind::Circle => 1.0,
                SkirtKind::HalfCircle => 0.5,
                _ => 0.25,
            };
            let n = s.gores.clamp(2, 12);
            let radius = waist / (TAU * fraction);
            let sweep = TAU * fraction / n as f64;
            for i in 0..n {
                let name = match (n, i) {
                    (2, 0) => "Skirt Front".to_string(),
                    (2, _) => "Skirt Back".to_string(),
                    _ => format!("Section {}", i + 1),
                };
                panels.push(sector_panel(name, radius, l, sweep));
                particles += sweep * ((radius + l).powi(2) - radius * radius) / 2.0 / (0.433 * d * d);
            }
            if radius + l > 2.0 * l + radius * 0.5 && fraction >= 1.0 {
                warnings.push("a full circle starts as a flat disc at the waist and falls when draped".into());
            }
        }
        SkirtKind::Knife | SkirtKind::Box => {
            let boxed = s.kind == SkirtKind::Box;
            let per = (s.pleats.clamp(2, 64) / 2).max(1);
            let unit = if boxed { 4.0 } else { 2.0 } * s.depth;
            let finished = hip / 2.0;
            if finished / per as f64 <= unit / 2.0 + s.depth {
                return Err(format!("{} pleats of {} mm do not fit a finished width of {:.0} mm per panel; use fewer or shallower pleats", per * 2, s.depth, finished));
            }
            let width = finished + per as f64 * unit;
            for (i, name) in ["Skirt Front", "Skirt Back"].iter().enumerate() {
                let mut units = Vec::new();
                let mut inner = Vec::new();
                for k in 0..per {
                    let centre = (k as f64 + 0.5) * finished / per as f64 + k as f64 * unit;
                    let x0 = centre - (if boxed { 0.0 } else { s.depth / 2.0 });
                    units.push(x0);
                    let lines: Vec<(f64, f64, f64, f64)> = if boxed {
                        vec![(0.0, 360.0, 1.0, 1.0), (1.0, 0.0, 1.0, 1.0), (2.0, 180.0, 0.0, 0.0), (3.0, 0.0, 1.0, 1.0), (4.0, 360.0, 1.0, 1.0)]
                    } else {
                        vec![(0.0, 360.0, 1.0, 1.0), (1.0, 0.0, 1.0, 1.0), (2.0, 180.0, 0.0, 0.0)]
                    };
                    for (j, angle, strength, torsion) in lines {
                        inner.push(fold_line(x0 + j * s.depth - width / 2.0, l, angle, strength, torsion));
                    }
                    let pairs: Vec<(f64, f64)> = if boxed { vec![(0.0, 2.0), (4.0, 2.0)] } else { vec![(0.0, 2.0)] };
                    for (from, to) in pairs {
                        for y in [-STITCH_DROP, -hd] {
                            stitches.push((i, [x0 + from * s.depth - width / 2.0, y], [x0 + to * s.depth - width / 2.0, y]));
                        }
                    }
                }
                let mut panel = rect_panel(name.to_string(), width, l, Wrap::Pleated { width, units, depth: s.depth, boxed });
                panel.inner = inner;
                panels.push(panel);
                particles += area_particles(width, l, d);
            }
        }
        SkirtKind::Dirndl => {
            let ratio = s.ratio.clamp(1.1, 4.0);
            let width = waist * ratio / 2.0;
            for name in ["Skirt Front", "Skirt Back"] {
                panels.push(rect_panel(name.to_string(), width, l, Wrap::Band { width }));
                particles += area_particles(width, l, d);
            }
        }
    }
    let ring: Vec<usize> = (0..panels.len()).collect();
    let mut seams = side_seams(&ring, &panels);
    let mut band = None;
    if s.kind.banded() && s.band > 0.0 {
        let h = s.band.clamp(15.0, 120.0);
        let bi = panels.len();
        let outline = vec![corner([-waist / 2.0, 0.0]), corner([waist / 2.0, 0.0]), corner([waist / 2.0, h]), corner([-waist / 2.0, h])];
        panels.push(GenPanel { name: "Waistband".into(), outline, inner: Vec::new(), wrap: Wrap::Band { width: waist }, left: vec![3], right: vec![1], top: vec![2] });
        band = Some(bi);
        let (front, back) = (ring[0], ring[1]);
        let ratio = panels[front].wrap.width(0.0) * 2.0 / waist;
        let span = |panel, t0, t1| GenSpan { panel, segment: 2, t0, t1 };
        for (a0, a1, b) in [(0.0, 0.25, span(back, 0.5, 0.0)), (0.25, 0.75, span(front, 1.0, 0.0)), (0.75, 1.0, span(back, 1.0, 0.5))] {
            seams.push(GenSeam { a: vec![GenSpan { panel: bi, segment: 0, t0: a0, t1: a1 }], b: vec![b], reversed: false, ratio, gather: true });
        }
        seams.push(GenSeam { a: vec![GenSpan { panel: bi, segment: 3, t0: 0.0, t1: 1.0 }], b: vec![GenSpan { panel: bi, segment: 1, t0: 0.0, t1: 1.0 }], reversed: true, ratio: 1.0, gather: false });
        particles += area_particles(waist, h, d);
    } else if s.kind.banded() {
        warnings.push("without a waistband the gathered or pleated top is not drawn in to the waist".into());
    }
    if s.kind.banded() && ring.len() != 2 {
        return Err("a banded skirt needs a front and a back panel".into());
    }
    if particles > MAX_PARTICLES {
        warnings.push(format!("about {particles:.0} particles at a particle distance of {d:.1} mm, over the {MAX_PARTICLES:.0} the solver is sized for; raise particle_distance"));
    }
    Ok(GenSkirt { title, spec: s, panels, ring, band, seams, stitches, warnings, particles })
}

pub fn circumference(skirt: &GenSkirt, v: f64) -> f64 {
    skirt.ring.iter().map(|i| skirt.panels[*i].wrap.folded_width(v, skirt.spec.open)).sum()
}

pub fn wrap_point(skirt: &GenSkirt, panel: usize, p: [f64; 2]) -> (f64, f64, f64) {
    let open = skirt.spec.open;
    if Some(panel) == skirt.band {
        let w = skirt.panels[panel].wrap.width(0.0);
        let (along, v, _) = skirt.panels[panel].wrap.locate(p, open);
        return (PI + TAU * along / w, v, 0.0);
    }
    let (along, v, off) = skirt.panels[panel].wrap.locate(p, open);
    let total = circumference(skirt, v).max(1e-6);
    let mut start = 0.0;
    for i in &skirt.ring {
        if *i == panel {
            break;
        }
        start += skirt.panels[*i].wrap.folded_width(v, open);
    }
    let first = skirt.ring.first().map_or(0.0, |i| skirt.panels[*i].wrap.folded_width(v, open));
    (TAU * (start + along - first / 2.0) / total, v, off)
}
