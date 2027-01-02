mod follow;

pub use follow::{adopt, axis_of, follow, inserted, Origins};

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::dart::validate_outline;
use crate::{path, Garment, Panel};

const TOL: f64 = 0.25;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GradeAxis {
    #[default]
    X,
    Y,
}

impl GradeAxis {
    pub fn index(self) -> usize {
        match self {
            GradeAxis::X => 0,
            GradeAxis::Y => 1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Unfit {
    Deleted,
    Cut,
    Unfolded,
    Turned,
    Redrawn,
}

impl Unfit {
    pub fn why(self) -> &'static str {
        match self {
            Unfit::Deleted => "its points were deleted",
            Unfit::Cut => "its panel was cut",
            Unfit::Unfolded => "its panel was unfolded, so it would move one half only",
            Unfit::Turned => "its panel was mirrored or scaled at an angle, so its direction is no longer across or lengthwise",
            Unfit::Redrawn => "its panel was drawn again with other points",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GradeRule {
    pub id: u32,
    pub panel: u32,
    pub points: Vec<u32>,
    pub measure: String,
    pub axis: GradeAxis,
    pub fraction: f64,
    pub base: f64,
    /// How many outline points the panel had when `points` was last right; 0 in projects that did not store it.
    pub outline: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unfit: Option<Unfit>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Grade {
    pub auto: bool,
    pub body: Option<u32>,
    pub rules: Vec<GradeRule>,
    /// The letter size the garment is cut to, and the chart it is read from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chart: Option<String>,
}

impl Grade {
    pub fn is_empty(&self) -> bool {
        !self.auto && self.body.is_none() && self.rules.is_empty() && self.size.is_none()
    }

    pub fn next_id(&self) -> u32 {
        self.rules.iter().map(|r| r.id).max().unwrap_or(0) + 1
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Moved {
    pub rule: u32,
    pub panel: u32,
    pub measure: String,
    pub change: f64,
    pub moved: f64,
}

pub fn check_rule(panel: &Panel, rule: &GradeRule) -> Result<(), String> {
    if rule.points.is_empty() {
        return Err("a grade rule needs at least one outline point".into());
    }
    if let Some(p) = rule.points.iter().find(|p| **p as usize >= panel.outline.len()) {
        return Err(format!("panel {} has no outline point {p}; it has {}", panel.id, panel.outline.len()));
    }
    if !rule.fraction.is_finite() || rule.fraction.abs() > 4.0 {
        return Err("fraction must be from -4 to 4".into());
    }
    Ok(())
}

fn shift(panel: &mut Panel, rule: &GradeRule, by: f64) {
    let k = rule.axis.index();
    for &i in &rule.points {
        if let Some(pt) = panel.outline.get_mut(i as usize) {
            pt.p[k] += by;
        }
    }
}

pub fn apply(g: &mut Garment, measures: &BTreeMap<String, f64>) -> Result<Vec<Moved>, String> {
    let mut out = Vec::new();
    let mut panels: BTreeMap<u32, Panel> = BTreeMap::new();
    for rule in g.grade.rules.iter().filter(|r| r.unfit.is_none()) {
        let Some(now) = measures.get(&rule.measure) else {
            return Err(format!("the body has no measurement {} for grade rule {}", rule.measure, rule.id));
        };
        let change = now - rule.base;
        let by = rule.fraction * change;
        if by.abs() < 1e-9 {
            continue;
        }
        let panel = match panels.get_mut(&rule.panel) {
            Some(p) => p,
            None => {
                let p = g.panels.iter().find(|p| p.id == rule.panel).ok_or_else(|| format!("grade rule {} names panel {}, which is gone", rule.id, rule.panel))?.clone();
                panels.entry(rule.panel).or_insert(p)
            }
        };
        check_rule(panel, rule)?;
        shift(panel, rule, by);
        out.push(Moved { rule: rule.id, panel: rule.panel, measure: rule.measure.clone(), change, moved: by });
    }
    for panel in panels.values() {
        validate_outline(&panel.outline).map_err(|e| format!("grading panel {} would break it: {e}", panel.id))?;
    }
    for (id, panel) in panels {
        if let Some(slot) = g.panels.iter_mut().find(|p| p.id == id) {
            *slot = panel;
        }
    }
    for rule in g.grade.rules.iter_mut().filter(|r| r.unfit.is_none()) {
        if let Some(now) = measures.get(&rule.measure) {
            rule.base = *now;
        }
    }
    Ok(out)
}

pub fn width_at(panel: &Panel, y: f64) -> Option<f64> {
    let pts = path::flatten(&panel.outline, true, TOL);
    let n = pts.len();
    let mut xs = Vec::new();
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        if (a[1] - y) * (b[1] - y) <= 0.0 && (a[1] - b[1]).abs() > 1e-12 {
            let t = (y - a[1]) / (b[1] - a[1]);
            xs.push(a[0] + (b[0] - a[0]) * t);
        }
    }
    let lo = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    (hi > lo).then_some(hi - lo)
}

pub fn centre_x(panel: &Panel) -> f64 {
    let pts = path::flatten(&panel.outline, true, TOL);
    let lo = pts.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
    let hi = pts.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
    (lo + hi) * 0.5
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Fitted {
    pub measure: String,
    pub body: f64,
    pub ease: f64,
    pub before: f64,
    pub after: f64,
    pub rules: Vec<u32>,
}

fn drawn<'a>(g: &'a Garment, panel: &'a Panel) -> &'a Panel {
    panel.link.as_ref().and_then(|l| g.panels.iter().find(|p| p.id == l.source)).unwrap_or(panel)
}

fn copies(g: &Garment, panel: &Panel) -> f64 {
    1.0 + crate::link::derived_of(g, drawn(g, panel).id).len() as f64
}

pub fn garment_girth(g: &Garment, rules: &[&GradeRule]) -> f64 {
    let mut seen: BTreeMap<u32, f64> = BTreeMap::new();
    for r in rules {
        let Some(panel) = g.panels.iter().find(|p| p.id == r.panel).map(|p| drawn(g, p)) else { continue };
        let ys: Vec<f64> = r.points.iter().filter_map(|i| panel.outline.get(*i as usize)).map(|p| p.p[1]).collect();
        if ys.is_empty() {
            continue;
        }
        let y = ys.iter().sum::<f64>() / ys.len() as f64;
        if let Some(w) = width_at(panel, y) {
            seen.entry(panel.id).or_insert(w * copies(g, panel));
        }
    }
    seen.values().sum()
}

pub fn fit(g: &mut Garment, measure: &str, body: f64, ease: f64) -> Result<Fitted, String> {
    let rules: Vec<GradeRule> = g.grade.rules.iter().filter(|r| r.measure == measure && r.axis == GradeAxis::X).cloned().collect();
    if rules.is_empty() {
        return Err(format!("no grade rule on the x axis follows {measure}; add rules with grade.rule_add"));
    }
    if let Some((r, why)) = rules.iter().find_map(|r| r.unfit.map(|u| (r, u.why()))) {
        return Err(format!("grade rule {} on panel {} no longer fits: {why}. Remove it and add it again on the right points, then fit", r.id, r.panel));
    }
    let copied: Vec<u32> = g.panels.iter().filter(|p| p.link.is_some()).map(|p| p.id).collect();
    let moving = rules.iter().filter(|r| !copied.contains(&r.panel)).count();
    if moving == 0 {
        return Err(format!("every grade rule for {measure} is on a linked copy, which is drawn from the panel it copies; add a rule on that panel"));
    }
    let refs: Vec<&GradeRule> = rules.iter().collect();
    let before = garment_girth(g, &refs);
    let need = body + ease - before;
    let n = moving as f64;
    let mut panels: BTreeMap<u32, Panel> = BTreeMap::new();
    let mut signs: BTreeMap<u32, f64> = BTreeMap::new();
    for r in &rules {
        let panel = match panels.get_mut(&r.panel) {
            Some(p) => p,
            None => {
                let p = g.panels.iter().find(|p| p.id == r.panel).ok_or_else(|| format!("grade rule {} names panel {}, which is gone", r.id, r.panel))?.clone();
                panels.entry(r.panel).or_insert(p)
            }
        };
        let c = centre_x(panel);
        let mean = r.points.iter().filter_map(|i| panel.outline.get(*i as usize)).map(|p| p.p[0]).sum::<f64>() / r.points.len().max(1) as f64;
        let sign = if mean >= c { 1.0 } else { -1.0 };
        let copies = copies(g, panel);
        signs.insert(r.id, sign / copies);
        if !copied.contains(&r.panel) {
            shift(panel, r, sign * need / (n * copies));
        }
    }
    for panel in panels.values() {
        validate_outline(&panel.outline).map_err(|e| format!("fitting panel {} would break it: {e}", panel.id))?;
    }
    for (id, panel) in panels {
        if let Some(slot) = g.panels.iter_mut().find(|p| p.id == id) {
            *slot = panel;
        }
    }
    for rule in g.grade.rules.iter_mut().filter(|r| r.measure == measure && r.axis == GradeAxis::X) {
        rule.fraction = signs.get(&rule.id).copied().unwrap_or(1.0) / n;
        rule.base = body;
    }
    let refs: Vec<GradeRule> = g.grade.rules.iter().filter(|r| r.measure == measure && r.axis == GradeAxis::X).cloned().collect();
    let after = garment_girth(g, &refs.iter().collect::<Vec<_>>());
    Ok(Fitted { measure: measure.into(), body, ease, before, after, rules: rules.iter().map(|r| r.id).collect() })
}
