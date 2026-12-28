use std::cell::RefCell;

use crate::geom::V2;
use crate::grade::{GradeAxis, Origins, Unfit};
use crate::{Panel, Point};

#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    Split { panel: u32, inner: Option<u32>, segment: usize, cuts: Vec<f64>, points: usize },
    Reproject { panel: u32, old: Vec<Point>, points: usize },
    Reverse { panel: u32, points: usize },
    Points { panel: u32, before: usize, origins: Origins },
    Turn { panel: u32, axes: [V2; 2] },
    Unfit { panel: u32, keeps: Option<GradeAxis>, why: Unfit },
}

thread_local! {
    static QUEUE: RefCell<Vec<Op>> = const { RefCell::new(Vec::new()) };
}

fn push(op: Op) {
    QUEUE.with(|q| q.borrow_mut().push(op));
}

pub fn note_split(panel: &Panel, inner: Option<u32>, segment: usize, cuts: &[f64]) {
    let points = panel.path(inner).map_or(0, |(p, _)| p.len());
    push(Op::Split { panel: panel.id, inner, segment, cuts: cuts.to_vec(), points });
}

pub fn note_reproject(panel: &Panel, old: &[Point]) {
    push(Op::Reproject { panel: panel.id, old: old.to_vec(), points: panel.outline.len() });
}

pub fn note_reverse(panel: &Panel) {
    push(Op::Reverse { panel: panel.id, points: panel.outline.len() });
}

pub fn note_points(panel: u32, before: usize, origins: Origins) {
    push(Op::Points { panel, before, origins });
}

pub fn note_turn(panel: u32, axes: [V2; 2]) {
    push(Op::Turn { panel, axes });
}

pub fn note_unfit(panel: u32, keeps: Option<GradeAxis>, why: Unfit) {
    push(Op::Unfit { panel, keeps, why });
}

pub fn take_pending() -> Vec<Op> {
    QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()))
}
