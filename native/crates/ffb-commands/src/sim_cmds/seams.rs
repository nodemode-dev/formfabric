use std::collections::HashMap;

use ffb_mesh::PanelMesh;
use ffb_pattern::{Garment, InnerRole, Panel, Seam, SeamFold};
use ffb_sim::Fold;

const TORSION_LENGTH: f64 = 300.0;
const FLAT_DEGREES: f64 = 180.0;
const CLOSED_DEGREES: f64 = 165.0;

pub(crate) fn rest_angle(document_degrees: f64, earlier: bool) -> f32 {
    if earlier {
        return document_degrees.to_radians() as f32;
    }
    (FLAT_DEGREES - document_degrees).clamp(-CLOSED_DEGREES, CLOSED_DEGREES).to_radians() as f32
}

pub(crate) fn document_angle(rest_radians: f32) -> f64 {
    (FLAT_DEGREES - f64::from(rest_radians.to_degrees())).rem_euclid(360.0)
}

pub(crate) fn inner_folds(panel: &Panel, mesh: &PanelMesh, start: u32) -> Vec<Fold> {
    let wanted: Vec<_> = panel.inner.iter().filter(|i| i.role == InnerRole::Fold).collect();
    if wanted.is_empty() {
        return Vec::new();
    }
    let mut edges: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    for t in &mesh.triangles {
        for (a, b, o) in [(t[0], t[1], t[2]), (t[1], t[2], t[0]), (t[2], t[0], t[1])] {
            edges.entry((a.min(b), a.max(b))).or_default().push(o);
        }
    }
    let mut out = Vec::new();
    for inner in wanted {
        let torsion = if inner.torsion > 0.0 { inner.torsion * (ffb_pattern::path::length(&inner.points, inner.closed) / TORSION_LENGTH).clamp(0.25, 4.0) } else { 0.0 };
        for (id, chain) in &mesh.inner_edges {
            if *id != inner.id {
                continue;
            }
            for w in chain.windows(2) {
                if let Some(o) = edges.get(&(w[0].min(w[1]), w[0].max(w[1]))).filter(|o| o.len() == 2) {
                    out.push(Fold {
                        edge: [start + w[0], start + w[1]],
                        opposite: [start + o[0], start + o[1]],
                        angle: rest_angle(inner.fold_angle, inner.earlier_fold),
                        strength: inner.fold_strength as f32,
                        torsion: torsion as f32,
                    });
                }
            }
        }
    }
    out
}

pub(crate) fn bends(seam: &Seam) -> bool {
    seam.weld && seam.fold == SeamFold::Custom && seam.fold_strength > 0.0
}

pub(crate) fn seam_folds(garment: &Garment, triangles: &[[u32; 3]], joined: &[(u32, [u32; 2])]) -> Vec<Fold> {
    let bent: Vec<_> = garment.seams.iter().filter(|s| bends(s) && !s.earlier_fold).collect();
    if bent.is_empty() {
        return Vec::new();
    }
    let mut edges: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    for t in triangles {
        for (a, b, o) in [(t[0], t[1], t[2]), (t[1], t[2], t[0]), (t[2], t[0], t[1])] {
            edges.entry((a.min(b), a.max(b))).or_default().push(o);
        }
    }
    let mut out = Vec::new();
    for seam in bent {
        let twin: HashMap<u32, u32> = joined.iter().filter(|j| j.0 == seam.id).map(|j| (j.1[0], j.1[1])).collect();
        let mut found: Vec<Fold> = Vec::new();
        for ((a, b), own) in &edges {
            let (Some(x), Some(y)) = (twin.get(a), twin.get(b)) else { continue };
            if let ([o], Some([p])) = (own.as_slice(), edges.get(&(*x.min(y), *x.max(y))).map(Vec::as_slice)) {
                found.push(Fold { edge: [*a, *b], opposite: [*o, *p], angle: rest_angle(seam.fold_angle, false), strength: seam.fold_strength as f32, torsion: 0.0 });
            }
        }
        found.sort_by_key(|f| f.edge);
        out.extend(found);
    }
    out
}
