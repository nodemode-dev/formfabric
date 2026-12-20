use ffb_mesh::PanelMesh;
use ffb_pattern::geom::{closest_on_segment, dist, V2};
use ffb_pattern::sew::{end_length, side_length};
use ffb_pattern::{GatherKind, Garment, Panel, SeamEnd};
use glam::Vec3;

const MIN_PITCH: f64 = 12.0;
const PITCH_PER_PARTICLE: f64 = 2.5;
const PLEAT_HOOK: f64 = 1.6;

struct Chain {
    rest: Vec<V2>,
    s: Vec<f64>,
    verts: Vec<u32>,
}

fn span_chain(panel: &Panel, mesh: &PanelMesh, end: &SeamEnd, offset: f64) -> Option<Chain> {
    if end.inner.is_some() || end.panel != panel.id {
        return None;
    }
    let (lo, hi) = if end.t0 <= end.t1 { (end.t0, end.t1) } else { (end.t1, end.t0) };
    let mut picked: Vec<(f64, u32)> = mesh
        .boundary
        .iter()
        .zip(&mesh.boundary_param)
        .filter(|(_, (seg, t))| *seg == end.segment && *t >= lo - 1e-9 && *t <= hi + 1e-9)
        .map(|(v, (_, t))| (*t, *v))
        .collect();
    let nseg = ffb_pattern::path::seg_count(panel.outline.len(), true);
    if hi > 1.0 - 1e-9 && nseg > 0 {
        let next = (end.segment + 1) % nseg;
        if let Some((v, _)) = mesh.boundary.iter().zip(&mesh.boundary_param).find(|(_, (seg, t))| *seg == next && *t < 1e-9) {
            picked.push((1.0, *v));
        }
    }
    picked.sort_by(|a, b| a.0.total_cmp(&b.0));
    if end.t0 > end.t1 {
        picked.reverse();
    }
    if picked.len() < 2 {
        return None;
    }
    let rest: Vec<V2> = picked.iter().map(|(_, v)| mesh.positions[*v as usize]).collect();
    let mut s = vec![offset];
    for w in rest.windows(2) {
        s.push(s.last().copied().unwrap_or(offset) + dist(w[0], w[1]));
    }
    Some(Chain { rest, s, verts: picked.into_iter().map(|(_, v)| v).collect() })
}

fn normals(mesh: &PanelMesh, x: &[[f32; 3]]) -> Vec<Vec3> {
    let mut n = vec![Vec3::ZERO; x.len()];
    for t in &mesh.triangles {
        let p = t.map(|i| Vec3::from(x[i as usize]));
        let f = (p[1] - p[0]).cross(p[2] - p[0]);
        for &i in t {
            n[i as usize] += f;
        }
    }
    n.into_iter().map(|v| v.normalize_or_zero()).collect()
}

pub(crate) fn preopen(garment: &Garment, panel: &Panel, mesh: &PanelMesh, x: &mut [[f32; 3]]) -> usize {
    let mut moved = 0;
    for seam in garment.seams.iter().filter(|s| s.ratio > 1.0 + 1e-6) {
        let Some(profile) = seam.gather.as_ref().filter(|g| g.open > 0.0) else { continue };
        if !seam.b.iter().any(|e| e.panel == panel.id) {
            continue;
        }
        let (Some(la), Some(lb)) = (side_length(garment, &seam.a), side_length(garment, &seam.b)) else { continue };
        if la <= 1e-6 || lb <= la {
            continue;
        }
        let ratio = lb / la;
        let pitch = (PITCH_PER_PARTICLE * panel.particle_distance).max(MIN_PITCH);
        let folds = (lb / pitch).round().max(1.0);
        let lambda = lb / folds;
        let open = profile.open.clamp(0.0, 1.0);
        let amp = (lambda / (std::f64::consts::PI * ratio) * (ratio - 1.0).sqrt()).min(0.5 * lambda) * open;
        let mut offset = 0.0;
        let mut chains = Vec::new();
        for end in &seam.b {
            if let Some(c) = span_chain(panel, mesh, end, offset) {
                chains.push(c);
            }
            offset += end_length(garment, end).unwrap_or(0.0);
        }
        let n3 = normals(mesh, x);
        let reach = lambda.max(2.0 * panel.particle_distance);
        let base: Vec<[f32; 3]> = x.to_vec();
        for chain in &chains {
            let tangent = |k: usize| -> Vec3 {
                let (i, j) = (k.saturating_sub(1), (k + 1).min(chain.verts.len() - 1));
                (Vec3::from(base[chain.verts[j] as usize]) - Vec3::from(base[chain.verts[i] as usize])).normalize_or_zero()
            };
            for (v, p) in mesh.positions.iter().enumerate() {
                let mut best = (f64::MAX, 0.0, 0usize);
                for k in 0..chain.rest.len() - 1 {
                    let (f, q) = closest_on_segment(*p, chain.rest[k], chain.rest[k + 1]);
                    let d = dist(*p, q);
                    if d < best.0 {
                        best = (d, chain.s[k] + f * (chain.s[k + 1] - chain.s[k]), if f < 0.5 { k } else { k + 1 });
                    }
                }
                let (d, s, k) = best;
                if d >= reach {
                    continue;
                }
                let fall = (1.0 - d / reach).powi(2);
                let phase = std::f64::consts::TAU * s / lambda;
                let lift = match profile.profile {
                    GatherKind::Soft => phase.sin(),
                    GatherKind::Pleat => phase.sin().abs() * 2.0 - 1.0,
                };
                let hook = match profile.profile {
                    GatherKind::Soft => 0.0,
                    GatherKind::Pleat => PLEAT_HOOK * lambda / std::f64::consts::TAU * phase.sin(),
                };
                let slide = -open * hook;
                let shift = n3[v] * (amp * lift * fall) as f32 + tangent(k) * (slide * fall) as f32;
                if shift.length_squared() > 0.0 {
                    let q = Vec3::from(base[v]) + shift;
                    x[v] = q.to_array();
                    moved += 1;
                }
            }
        }
    }
    moved
}
