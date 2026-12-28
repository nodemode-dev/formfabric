use std::collections::BTreeMap;

use ffb_mesh::resample::{arc_length, natural_count};
use ffb_mesh::PanelMesh;
use ffb_pattern::sew::{self, Binding, MeshView};
use ffb_pattern::{path, Garment};

use crate::{Edit, Session};

fn segment_length(garment: &Garment, panel: u32, segment: usize) -> Option<f64> {
    let p = garment.panels.iter().find(|p| p.id == panel)?;
    if segment >= path::seg_count(p.outline.len(), true) || !p.particle_distance.is_finite() || p.particle_distance <= 0.0 {
        return None;
    }
    Some(arc_length(&path::seg(&p.outline, segment), ffb_mesh::resample::flatten_tolerance(p.particle_distance)))
}

type SideCounts = Vec<Vec<(u32, usize, usize)>>;

pub(crate) fn stitch_count(garment: &Garment, seam: &ffb_pattern::Seam) -> Option<(usize, SideCounts)> {
    let spacing = seam.stitch_rule.as_ref()?.spacing;
    if !spacing.is_finite() || spacing <= 0.0 {
        return None;
    }
    let mut sides = Vec::new();
    let mut n = 1usize;
    for side in [&seam.a, &seam.b] {
        if side.is_empty() || !side.iter().all(sew::is_full) {
            return None;
        }
        let lengths: Vec<f64> = side.iter().map(|e| segment_length(garment, e.panel, e.segment)).collect::<Option<_>>()?;
        let total: f64 = lengths.iter().sum();
        n = n.max((total / spacing).round() as usize).max(side.len());
        sides.push((side, lengths, total));
    }
    let mut out = Vec::new();
    for (side, lengths, total) in sides {
        let share: Vec<f64> = lengths.iter().map(|l| if total > 0.0 { l / total * n as f64 } else { n as f64 / lengths.len() as f64 }).collect();
        let mut counts: Vec<usize> = share.iter().map(|x| (x.floor() as usize).max(1)).collect();
        let mut order: Vec<usize> = (0..counts.len()).collect();
        order.sort_by(|a, b| (share[*b] - share[*b].floor()).total_cmp(&(share[*a] - share[*a].floor())));
        let mut k = 0;
        while counts.iter().sum::<usize>() < n && !order.is_empty() {
            counts[order[k % order.len()]] += 1;
            k += 1;
        }
        out.push(side.iter().zip(counts).map(|(e, c)| (e.panel, e.segment, c)).collect());
    }
    Some((n, out))
}

fn forced_counts(garment: &Garment) -> BTreeMap<u32, BTreeMap<usize, usize>> {
    let mut out: BTreeMap<u32, BTreeMap<usize, usize>> = BTreeMap::new();
    for seam in &garment.seams {
        if let Some((_, sides)) = stitch_count(garment, seam) {
            for (panel, segment, n) in sides.into_iter().flatten() {
                let slot = out.entry(panel).or_default().entry(segment).or_insert(n);
                *slot = (*slot).max(n);
            }
            continue;
        }
        if (seam.ratio - 1.0).abs() > 1e-9 || seam.a.len() != 1 || seam.b.len() != 1 {
            continue;
        }
        let (ea, eb) = (&seam.a[0], &seam.b[0]);
        if !sew::is_full(ea) || !sew::is_full(eb) {
            continue;
        }
        let natural = |panel: u32, segment: usize| -> Option<usize> {
            let p = garment.panels.iter().find(|p| p.id == panel)?;
            if segment >= path::seg_count(p.outline.len(), true) || !p.particle_distance.is_finite() || p.particle_distance <= 0.0 {
                return None;
            }
            let tol = ffb_mesh::resample::flatten_tolerance(p.particle_distance);
            Some(natural_count(arc_length(&path::seg(&p.outline, segment), tol), p.particle_distance))
        };
        let (Some(na), Some(nb)) = (natural(ea.panel, ea.segment), natural(eb.panel, eb.segment)) else { continue };
        let n = na.max(nb);
        for (panel, segment) in [(ea.panel, ea.segment), (eb.panel, eb.segment)] {
            let slot = out.entry(panel).or_default().entry(segment).or_insert(n);
            *slot = (*slot).max(n);
        }
    }
    out
}

fn sync_counts(s: &mut Session) {
    let mut wanted = forced_counts(&s.garment);
    let known: Vec<u32> = s.mesh.forced.keys().copied().collect();
    for panel in known {
        wanted.entry(panel).or_default();
    }
    for (panel, counts) in wanted {
        if s.mesh.forced.get(&panel).cloned().unwrap_or_default() != counts {
            s.mesh.set_segment_counts(panel, counts);
        }
    }
}

fn repair(s: &mut Session, ops: Vec<sew::Op>) {
    if s.garment.seams.is_empty() && s.garment.tacks.is_empty() && s.garment.pleat_stitches.is_empty() && s.garment.edge_attach.is_empty() {
        return;
    }
    let (seams, tacks, stitches, attach) = (s.garment.seams.clone(), s.garment.tacks.clone(), s.garment.pleat_stitches.clone(), s.garment.edge_attach.clone());
    sew::apply_pending(&mut s.garment, ops);
    sew::prune(&mut s.garment);
    if s.garment.seams == seams && s.garment.tacks == tacks && s.garment.pleat_stitches == stitches && s.garment.edge_attach == attach {
        return;
    }
    let after = s.garment.clone();
    let mut before = after.clone();
    before.seams = seams;
    before.tacks = tacks;
    before.pleat_stitches = stitches;
    before.edge_attach = attach;
    s.history.amend_last(Edit::Garment { label: "Seam Update".into(), before: Box::new(before), after: Box::new(after) });
}

pub(crate) fn after_change(s: &mut Session, command: &str) {
    let ops = sew::take_pending();
    if !command.starts_with("history.") && !command.starts_with("file.") {
        let for_trims = ops.clone();
        repair(s, ops);
        crate::trim_cmds::follow(s, &for_trims);
        crate::grade_cmds::follow(s, &for_trims);
    }
    sync_counts(s);
}

pub fn seam_bindings(garment: &Garment, meshes: &BTreeMap<u32, PanelMesh>) -> Vec<Binding> {
    let views: BTreeMap<u32, MeshView> = meshes
        .iter()
        .map(|(id, m)| (*id, MeshView { positions: &m.positions, boundary: &m.boundary, boundary_param: &m.boundary_param, inner_edges: &m.inner_edges }))
        .collect();
    sew::seam_bindings(garment, &views)
}

pub fn session_bindings(s: &mut Session) -> Vec<Binding> {
    let Session { garment, mesh, .. } = s;
    let mut views: BTreeMap<u32, PanelMesh> = BTreeMap::new();
    for panel in &garment.panels {
        if let Ok(built) = mesh.ensure(panel, false).built {
            views.insert(panel.id, built.mesh.clone());
        }
    }
    seam_bindings(garment, &views)
}
