use super::{GradeAxis, GradeRule, Unfit};
use crate::geom::{unit, V2};
use crate::sew::Op;
use crate::{Garment, Point};

/// Where each point of the new outline comes from: `[i, i]` is old point `i`, `[i, j]` a point set on the line between them.
pub type Origins = Vec<[usize; 2]>;

pub fn inserted(before: usize, segment: usize, count: usize) -> Origins {
    let mut out = Vec::with_capacity(before + count);
    for i in 0..before {
        out.push([i, i]);
        if i == segment {
            out.extend(std::iter::repeat_n([i, (i + 1) % before], count));
        }
    }
    out
}

fn reprojected(old: &[Point], new: &[Point]) -> Option<Origins> {
    let rounded = new.len() > old.len();
    let mut out = Vec::with_capacity(new.len());
    for (i, p) in old.iter().enumerate() {
        if new.get(out.len()).is_some_and(|q| q.p == p.p) {
            out.push([i, i]);
        } else if rounded {
            out.extend([[i, i], [i, i]]);
        }
    }
    (out.len() == new.len()).then_some(out)
}

pub fn axis_of(direction: V2) -> Option<(GradeAxis, f64)> {
    let v = unit(direction)?;
    if v[1].abs() < 1e-6 {
        Some((GradeAxis::X, v[0].signum()))
    } else if v[0].abs() < 1e-6 {
        Some((GradeAxis::Y, v[1].signum()))
    } else {
        None
    }
}

fn renumber(rule: &mut GradeRule, before: usize, origins: Option<Origins>) {
    let known = rule.outline == 0 || rule.outline == before;
    let Some(origins) = origins.filter(|_| known) else {
        rule.unfit = Some(Unfit::Redrawn);
        return;
    };
    let bound = |i: usize| rule.points.iter().any(|p| *p as usize == i);
    let points: Vec<u32> = origins.iter().enumerate().filter(|(_, [a, b])| bound(*a) && bound(*b)).map(|(k, _)| k as u32).collect();
    rule.outline = origins.len();
    if points.is_empty() {
        rule.unfit = Some(Unfit::Deleted);
    } else {
        rule.points = points;
    }
}

/// Gives the rules of a project that did not store the outline length the one their panel has as it is opened.
pub fn adopt(g: &mut Garment) {
    for rule in g.grade.rules.iter_mut().filter(|r| r.outline == 0) {
        let Some(panel) = g.panels.iter().find(|p| p.id == rule.panel) else { continue };
        rule.outline = panel.outline.len();
        if rule.points.iter().any(|i| *i as usize >= rule.outline) {
            rule.unfit = Some(Unfit::Deleted);
        }
    }
}

/// Moves the point numbers of every rule along with the edits made to its panel, and marks the rules that no longer fit.
pub fn follow(g: &mut Garment, ops: &[Op]) {
    let mut rules = std::mem::take(&mut g.grade.rules);
    for rule in rules.iter_mut() {
        let Some(panel) = g.panels.iter().find(|p| p.id == rule.panel) else { continue };
        let drawn_as = panel.link.as_ref().map_or(panel.id, |l| l.source);
        for op in ops {
            if rule.unfit.is_some() {
                break;
            }
            match op {
                Op::Split { panel, inner: None, segment, cuts, points } if *panel == drawn_as => {
                    let before = points.saturating_sub(cuts.len());
                    renumber(rule, before, Some(inserted(before, *segment, cuts.len())));
                }
                Op::Reproject { panel: id, old, .. } if *id == drawn_as => renumber(rule, old.len(), reprojected(old, &panel.outline)),
                Op::Reverse { panel, points } if *panel == drawn_as => renumber(rule, *points, Some((0..*points).rev().map(|i| [i, i]).collect())),
                Op::Points { panel, before, origins } if *panel == drawn_as => renumber(rule, *before, Some(origins.clone())),
                Op::Turn { panel, axes } if *panel == drawn_as => match axis_of(axes[rule.axis.index()]) {
                    Some((axis, sign)) => {
                        rule.axis = axis;
                        rule.fraction *= sign;
                    }
                    None => rule.unfit = Some(Unfit::Turned),
                },
                Op::Unfit { panel, keeps, why } if *panel == drawn_as && *keeps != Some(rule.axis) => rule.unfit = Some(*why),
                _ => {}
            }
        }
        if rule.unfit.is_none() && rule.outline != 0 && rule.outline != panel.outline.len() {
            rule.unfit = Some(Unfit::Redrawn);
        }
    }
    g.grade.rules = rules;
}
