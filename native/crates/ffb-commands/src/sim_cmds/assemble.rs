use std::collections::{BTreeMap, HashMap};

use ffb_fabric::Physical;
use ffb_mesh::hash::Fnv;
use ffb_mesh::layout;
use ffb_mesh::PanelMesh;
use ffb_pattern::sew::{self, Binding, MeshView};
use ffb_pattern::Garment;
use ffb_sim::{Cloth, Collider, PinPoint, SeamBind, SeamPair};

use super::adapter;
use super::drape::placement_signature;
use super::gather;
use super::seams;
use super::states::{Anchor, Extras};
use crate::mesh_cmds::MeshState;

const GRAVITY_MM: f32 = 9810.0;
const PRESSURE_WEIGHTS: f32 = 8.0;
const WELD_EDGE: f64 = 0.2;
const PLEAT_STITCH_CAP: f32 = 1.0;
const PLEAT_STITCH_REST: f32 = 0.5;

#[derive(Debug, Clone)]
pub(crate) struct Slice {
    pub id: u32,
    pub start: usize,
    pub count: usize,
    pub sig: u64,
    pub key: u64,
    pub place: u64,
    pub flip: bool,
}

pub(crate) struct Assembled {
    pub cloth: Cloth,
    pub slices: Vec<Slice>,
    pub colliders: Vec<Collider>,
    pub extras: Extras,
    pub welds: Vec<[u32; 2]>,
}

#[derive(Default)]
struct Derived {
    list: Vec<(u16, u32, u16)>,
}

impl Derived {
    fn scaled(&mut self, cloth: &mut Cloth, base: u16, factor: f32) -> u16 {
        let bits = factor.to_bits();
        if let Some((_, _, made)) = self.list.iter().find(|(b, f, _)| *b == base && *f == bits) {
            return *made;
        }
        let made = if factor < 1.0 { adapter::skived(&cloth.materials[base as usize], factor) } else { adapter::stiffened(&cloth.materials[base as usize], factor) };
        cloth.materials.push(made);
        let index = (cloth.materials.len() - 1) as u16;
        self.list.push((base, bits, index));
        index
    }
}

fn physical_for(garment: &Garment, fabric: Option<u32>) -> (u32, Physical) {
    let wanted = fabric.or(garment.default_fabric);
    let found = wanted.and_then(|id| garment.fabrics.iter().find(|f| f.id == id)).or_else(|| garment.fabrics.first());
    match found {
        Some(f) => (f.id, f.physical.clone()),
        None => (0, Physical::default()),
    }
}

pub(crate) fn assemble(garment: &Garment, mesh: &mut MeshState, bodies: &[ffb_body::Body]) -> Result<Assembled, String> {
    let mut cloth = Cloth::default();
    let mut slices: Vec<Slice> = Vec::new();
    let mut meshes: BTreeMap<u32, PanelMesh> = BTreeMap::new();
    let mut materials: Vec<(u32, [u32; 4])> = Vec::new();
    let mut folds = Vec::new();
    let mut extras = Extras::default();
    let mut tri_ranges: HashMap<u32, (usize, usize)> = HashMap::new();
    let fit_sig = adapter::fit_signature(garment);
    for panel in &garment.panels {
        if panel.state.disabled {
            continue;
        }
        let ensured = mesh.ensure(panel, false);
        let Ok(built) = ensured.built else { continue };
        let m = &built.mesh;
        if m.positions.is_empty() || m.triangles.is_empty() {
            continue;
        }
        let flip = layout::mirrored_flat(panel);
        let start = cloth.positions.len();
        let place_sig = placement_signature(panel);
        let mut h = Fnv::default();
        h.u64(ensured.key);
        h.u64(place_sig);
        h.u64(fit_sig);
        let positions: Vec<[f32; 3]> = match panel.place3d.as_ref().and_then(|p| p.pose.as_ref()).filter(|pose| pose.len() == m.positions.len()) {
            Some(pose) => pose.clone(),
            None => {
                let mut flat = layout::positions_3d(m, panel).as_chunks::<3>().0.to_vec();
                if gather::preopen(garment, panel, m, &mut flat) > 0 {
                    for seam in garment.seams.iter().filter(|s| s.gather.is_some() && s.b.iter().any(|e| e.panel == panel.id)) {
                        h.u64(u64::from(seam.id));
                        h.f64(seam.ratio);
                        h.f64(seam.gather.as_ref().map_or(0.0, |g| g.open + if g.profile == ffb_pattern::GatherKind::Pleat { 2.0 } else { 0.0 }));
                    }
                }
                flat
            }
        };
        let (fabric_id, physical) = physical_for(garment, panel.fabric);
        let pressure = if panel.pressure.is_finite() { panel.pressure as f32 } else { 0.0 };
        h.u64(u64::from(pressure.to_bits()));
        let state = &panel.state;
        let key = [pressure.to_bits(), (state.stiffen as f32).to_bits(), (state.shrink_weft as f32).to_bits(), (state.shrink_warp as f32).to_bits()];
        let material = match materials.iter().position(|(id, k)| *id == fabric_id && *k == key) {
            Some(i) => i,
            None => {
                let mut made = adapter::stiffened(&adapter::material(&physical), state.stiffen as f32);
                let limit = made.density * GRAVITY_MM * PRESSURE_WEIGHTS;
                made.pressure = pressure.clamp(-limit, limit);
                made.shrink_weft = state.shrink_weft as f32;
                made.shrink_warp = state.shrink_warp as f32;
                cloth.materials.push(made);
                materials.push((fabric_id, key));
                materials.len() - 1
            }
        };
        let grain = if flip { 180.0 - panel.grain } else { panel.grain };
        cloth.positions.extend(positions);
        cloth.rest.extend(m.positions.iter().map(|p| [if flip { -p[0] as f32 } else { p[0] as f32 }, p[1] as f32]));
        let base = start as u32;
        let tri_start = cloth.triangles.len();
        cloth.triangles.extend(layout::indices(m, flip).as_chunks::<3>().0.iter().map(|t| [base + t[0], base + t[1], base + t[2]]));
        tri_ranges.insert(panel.id, (tri_start, cloth.triangles.len() - tri_start));
        cloth.triangle_material.resize(cloth.triangles.len(), material as u16);
        cloth.triangle_grain.resize(cloth.triangles.len(), grain.to_radians() as f32);
        cloth.vertex_panel.resize(cloth.positions.len(), panel.id);
        cloth.vertex_layer.resize(cloth.positions.len(), panel.layer);
        folds.extend(seams::inner_folds(panel, m, base));
        slices.push(Slice { id: panel.id, start, count: m.positions.len(), sig: h.finish(), key: ensured.key, place: place_sig, flip });
        if state.frozen {
            extras.frozen.push((start, m.positions.len()));
        } else if state.hold_shape {
            extras.hold.push((start, m.positions.len()));
        }
        meshes.insert(panel.id, m.clone());
    }
    if slices.is_empty() {
        return Err("no panel has a mesh to simulate".into());
    }
    let start_of = |id: u32| slices.iter().find(|s| s.id == id).map(|s| s.start);
    let views: BTreeMap<u32, MeshView> = meshes
        .iter()
        .map(|(id, m)| (*id, MeshView { positions: &m.positions, boundary: &m.boundary, boundary_param: &m.boundary_param, inner_edges: &m.inner_edges }))
        .collect();
    let sewn = sew::seam_bindings(garment, &views).into_iter().filter(|b| {
        let (Binding::Pair { seam, .. } | Binding::Edge { seam, .. }) = b;
        !garment.ripped.contains(seam)
    });
    let seam_k = cloth.materials.iter().map(|m| m.stretch_weft.max(m.stretch_warp)).fold(0.0, f32::max).max(1.0);
    let pull = |seam: u32, tension: f64| if seam == 0 { tension as f32 } else { (tension as f32 * seam_k).max(1.0e-6) };
    let welded: Vec<u32> = garment.seams.iter().filter(|s| s.weld).map(|s| s.id).collect();
    let mut welds: Vec<[u32; 2]> = Vec::new();
    let mut joined: Vec<(u32, [u32; 2])> = Vec::new();
    for binding in sewn.chain(adapter::trim_bindings(garment, &meshes)) {
        match binding {
            Binding::Pair { seam, a, b, rest_length, stiffness } => {
                if let (Some(sa), Some(sb)) = (start_of(a.panel), start_of(b.panel)) {
                    let (va, vb) = ((sa + a.vertex as usize) as u32, (sb + b.vertex as usize) as u32);
                    if seam != 0 && rest_length <= 0.0 && welded.contains(&seam) {
                        welds.push([va, vb]);
                        joined.push((seam, [va, vb]));
                    }
                    cloth.seams.push(SeamPair { a: va, b: vb, rest_length: rest_length as f32, stiffness: pull(seam, stiffness) });
                }
            }
            Binding::Edge { seam, a, b0, b1, w, rest_length, stiffness } => {
                if let (Some(sa), Some(s0), Some(s1)) = (start_of(a.panel), start_of(b0.panel), start_of(b1.panel)) {
                    if seam != 0 && rest_length <= 0.0 && welded.contains(&seam) && !(WELD_EDGE..=1.0 - WELD_EDGE).contains(&w) {
                        let near = if w < 0.5 { s0 + b0.vertex as usize } else { s1 + b1.vertex as usize };
                        welds.push([(sa + a.vertex as usize) as u32, near as u32]);
                    }
                    cloth.binds.push(SeamBind {
                        a: (sa + a.vertex as usize) as u32,
                        b: [(s0 + b0.vertex as usize) as u32, (s1 + b1.vertex as usize) as u32],
                        w: w as f32,
                        stiffness: pull(seam, stiffness),
                        rest_length: rest_length as f32,
                    });
                }
            }
        }
    }
    folds.extend(seams::seam_folds(garment, &cloth.triangles, &joined));
    let mut derived = Derived::default();
    for (id, factors) in adapter::stiffen_bands(garment, &meshes) {
        let Some(&(from, count)) = tri_ranges.get(&id) else { continue };
        for (k, factor) in factors.iter().enumerate().take(count) {
            if (*factor - 1.0).abs() > 1.0e-4 {
                let base = cloth.triangle_material[from + k];
                cloth.triangle_material[from + k] = derived.scaled(&mut cloth, base, *factor);
            }
        }
    }
    let mut hems: Vec<(u16, u32, u16)> = Vec::new();
    for (id, layers) in crate::trim_cmds::hem_bands(garment, &meshes) {
        let Some(&(from, count)) = tri_ranges.get(&id) else { continue };
        for (k, plies) in layers.iter().enumerate().take(count).filter(|(_, l)| **l > 0) {
            let base = cloth.triangle_material[from + k];
            let made = match hems.iter().find(|(b, l, _)| *b == base && l == plies) {
                Some((_, _, m)) => *m,
                None => {
                    cloth.materials.push(adapter::hemmed(&cloth.materials[base as usize], *plies));
                    let m = (cloth.materials.len() - 1) as u16;
                    hems.push((base, *plies, m));
                    m
                }
            };
            cloth.triangle_material[from + k] = made;
        }
    }
    let mut bands: Vec<(u16, u32, u16)> = Vec::new();
    for (id, marks, softening) in crate::tight_cmds::band_triangles(garment, &meshes) {
        let Some(&(from, count)) = tri_ranges.get(&id) else { continue };
        for (k, _) in marks.iter().enumerate().take(count).filter(|(_, m)| **m) {
            let base = cloth.triangle_material[from + k];
            let made = match bands.iter().find(|(b, g, _)| *b == base && *g == softening.to_bits()) {
                Some((_, _, m)) => *m,
                None => {
                    cloth.materials.push(adapter::banded(&cloth.materials[base as usize], softening));
                    let m = (cloth.materials.len() - 1) as u16;
                    bands.push((base, softening.to_bits(), m));
                    m
                }
            };
            cloth.triangle_material[from + k] = made;
        }
    }
    let vertex_at =|end: &ffb_pattern::TackEnd| -> Option<usize> {
        let id = end.panel?;
        let local = nearest_vertex(meshes.get(&id)?, end.point)?;
        Some(start_of(id)? + local)
    };
    let link_k = cloth.materials.iter().map(|m| m.stretch_weft.max(m.stretch_warp)).fold(0.0, f32::max).max(1.0);
    for tack in &garment.tacks {
        match (vertex_at(&tack.a), vertex_at(&tack.b), tack.a.body_point.or(tack.b.body_point)) {
            (Some(a), Some(b), _) if a != b => cloth.seams.push(SeamPair { a: a as u32, b: b as u32, rest_length: tack.length as f32, stiffness: link_k }),
            (Some(v), None, Some(p)) | (None, Some(v), Some(p)) => {
                extras.anchors.push(Anchor { vertex: v as u32, point: [p[0] as f32, p[1] as f32, p[2] as f32], length: tack.length as f32, stiffness: link_k });
            }
            _ => {}
        }
    }
    for stitch in &garment.pleat_stitches {
        let (Some(m), Some(start)) = (meshes.get(&stitch.panel), start_of(stitch.panel)) else { continue };
        let (Some(a), Some(b)) = (nearest_vertex(m, stitch.at), nearest_vertex(m, stitch.to)) else { continue };
        if a != b {
            let k = link_k * (stitch.stiffness as f32).clamp(0.0, PLEAT_STITCH_CAP);
            cloth.seams.push(SeamPair { a: (start + a) as u32, b: (start + b) as u32, rest_length: PLEAT_STITCH_REST, stiffness: k.max(1.0e-6) });
        }
    }
    for pin in &garment.pins {
        let (Some(m), Some(start)) = (meshes.get(&pin.panel), start_of(pin.panel)) else { continue };
        let Some(local) = nearest_vertex(m, pin.point) else { continue };
        let vertex = start + local;
        let held = cloth.positions[vertex];
        cloth.pins.push(PinPoint { vertex: vertex as u32, target: pin.target.map_or(held, |t| [t[0] as f32, t[1] as f32, t[2] as f32]) });
    }
    let bound = super::anchors::bind_all(garment, bodies, &meshes, &start_of, &mut cloth);
    extras.skin = bound.skin;
    extras.reanchored = bound.reanchored;
    cloth.folds = folds;
    let starts: BTreeMap<u32, u32> = slices.iter().map(|s| (s.id, s.start as u32)).collect();
    cloth.folds.extend(adapter::style_folds(garment, &meshes, &starts));
    let mut colliders = adapter::body_colliders(garment, bodies);
    colliders.push(adapter::floor());
    Ok(Assembled { cloth, slices, colliders, extras, welds })
}

pub(crate) fn nearest_vertex(mesh: &PanelMesh, point: [f64; 2]) -> Option<usize> {
    mesh.positions
        .iter()
        .enumerate()
        .map(|(i, p)| (i, (p[0] - point[0]).powi(2) + (p[1] - point[1]).powi(2)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}
