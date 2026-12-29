use ffb_pattern::{Garment, Inner, InnerRole, Panel, Seam};
use serde_json::{json, Value};

use super::seams::{bends, rest_angle};
use crate::edit3d_cmds::{earlier_lines, mark_earlier};
use crate::{no_args, Command, CommandError, Edit, Group, Session, SET};

const TURNED_IN: [u32; 3] = [0, 68, 0];
const SAME_DEGREES: f64 = 0.5;
const PLEAT_DEGREES: f64 = 20.0;

fn older(saved_by: &str) -> bool {
    let mut parts = saved_by.split(['.', '-']).map(|x| x.parse::<u32>().unwrap_or(0));
    let have: [u32; 3] = std::array::from_fn(|_| parts.next().unwrap_or(0));
    have < TURNED_IN
}

fn moved(degrees: f64) -> bool {
    let gap = f64::from(rest_angle(degrees, false) - rest_angle(degrees, true)).to_degrees().rem_euclid(360.0);
    gap.min(360.0 - gap) > SAME_DEGREES
}

pub(crate) fn keep_part_folds(panels: &mut [Panel], seams: &mut [Seam], saved_by: &str) {
    if !older(saved_by) {
        return;
    }
    for line in panels.iter_mut().flat_map(|p| p.inner.iter_mut()) {
        line.earlier_fold = line.role == InnerRole::Fold && moved(line.fold_angle);
    }
    for seam in seams {
        seam.earlier_fold = bends(seam) && (seam.fold_angle - 180.0).abs() > SAME_DEGREES;
    }
}

pub(crate) fn keep_saved_folds(garment: &mut Garment, saved_by: &str) {
    if !older(saved_by) {
        return;
    }
    keep_part_folds(&mut garment.panels, &mut garment.seams, saved_by);
    mark_earlier(garment, |f| moved(f.fold_angle));
}

pub(crate) fn earlier_folds(garment: &Garment) -> usize {
    let lines = garment.panels.iter().flat_map(|p| &p.inner).filter(|i| i.earlier_fold && i.role == InnerRole::Fold).count();
    lines + garment.seams.iter().filter(|s| s.earlier_fold && bends(s)).count() + earlier_lines(garment)
}

fn pleat_crease(line: &Inner) -> bool {
    let closed = line.fold_angle <= PLEAT_DEGREES || line.fold_angle >= 360.0 - PLEAT_DEGREES;
    line.role == InnerRole::Fold && !line.earlier_fold && closed && (line.fold_strength > 0.0 || line.torsion > 0.0)
}

pub(crate) fn has_pleats(garment: &Garment) -> bool {
    garment.panels.iter().filter(|p| !p.state.disabled).any(|p| p.inner.iter().any(pleat_crease))
}

fn as_drawn(s: &mut Session, _a: &Value) -> Result<Value, CommandError> {
    let changed = earlier_folds(&s.garment);
    if changed > 0 {
        let before = s.garment.clone();
        for line in s.garment.panels.iter_mut().flat_map(|p| p.inner.iter_mut()) {
            line.earlier_fold = false;
        }
        for seam in &mut s.garment.seams {
            seam.earlier_fold = false;
        }
        mark_earlier(&mut s.garment, |_| false);
        let after = s.garment.clone();
        s.record(Edit::Garment { label: "Bend Folds as Drawn".into(), before: Box::new(before), after: Box::new(after) });
    }
    Ok(json!({"changed": changed}))
}

pub(crate) fn commands() -> Vec<Command> {
    vec![Command {
        id: "fold.as_drawn",
        mcp: "fold_as_drawn",
        group: Group::Sim,
        label: "Bend Folds as Drawn",
        description: "Let every fold of a project saved before version 0.68.0 bend by its angle: 180 flat, lower to the front, higher to the back, 0 and 360 closed. Until then such folds keep bending as they did when the project was saved (a line at 180 pulls shut, pleats stay open), so the garment drapes as before; giving one fold a new angle turns over that fold alone. sim_state counts them in earlier_folds. Drape again to see the change.",
        keys: &[],
        hints: SET,
        schema: no_args,
        run: as_drawn,
    }]
}
