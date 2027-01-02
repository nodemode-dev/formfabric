use std::sync::atomic::Ordering;

use ffb_body::Body;

use super::adapter;
use super::build::ensure;
use super::refit::scene;
use super::runtime::{lock, publish};
use crate::{CommandError, Session};

const BODY_OBJECT_BASE: u32 = 1_000_000;

/// Stops a running simulation and builds it if needed, so frames can be stepped against a moving surface.
pub(crate) fn begin(s: &mut Session) -> Result<(), CommandError> {
    ensure(s)?;
    s.sim.running.store(false, Ordering::Release);
    s.sim.generation.fetch_add(1, Ordering::AcqRel);
    Ok(())
}

/// Steps the simulation until its seam-closing phase is over (at most `cap` frames), so a check starts from a
/// garment that is sewn and resting; returns the frames it took.
pub(crate) fn finish_closing(s: &Session, cap: u32) -> u32 {
    let mut c = lock(&s.sim.core);
    let mut n = 0;
    while !c.closing_over && n < cap && c.stepper.is_some() {
        c.step_frames(1);
        n += 1;
    }
    n
}

/// The simulation's time step, seconds.
pub(crate) fn time_step(s: &Session) -> f32 {
    lock(&s.sim.core).params.time_step
}

/// One cloth frame against `surface` as the body's collider (its own triangles), with the other bodies and the
/// floor as they are; publishes the cloth and the surface. Returns the deepest penetration after the frame (mm).
pub(crate) fn frame(s: &Session, body: &Body, surface: &[[f32; 3]]) -> f32 {
    let mut colliders = scene(s, &[body.id], adapter::mesh_collider(surface.to_vec(), &body.triangles));
    colliders.extend(crate::attach_cmds::worn(body, true).into_iter().map(|(_, (positions, triangles))| adapter::mesh_collider(positions, &triangles)));
    let (snapshot, depth) = {
        let mut c = lock(&s.sim.core);
        c.sink = s.sink.clone();
        if let Some(st) = c.stepper.as_mut() {
            st.move_colliders(colliders.clone());
        }
        c.colliders = colliders;
        c.step_frames(1);
        let depth = c.stepper.as_ref().map_or(0.0, |st| st.max_penetration());
        (c.snapshot(), depth)
    };
    publish(&s.sink, &snapshot);
    surface_only(s, body, surface);
    depth
}

/// The garment as the simulation has it now (mm), without the anchor particles, and its triangles.
pub(crate) fn cloth(s: &Session) -> Option<ffb_shape::attach::Mesh> {
    let c = lock(&s.sim.core);
    let st = c.stepper.as_ref()?;
    let x = st.positions();
    let n = c.base.positions.len().saturating_sub(c.extras.anchors.len()).min(x.len());
    let triangles = c.base.triangles.iter().filter(|t| t.iter().all(|i| (*i as usize) < n)).copied().collect();
    Some((x[..n].to_vec(), triangles))
}

/// How far the garment slides over the body: each cloth vertex bound to its nearest skin triangle (barycentric
/// point and offset in the triangle's frame, as drape bakes are) at the start, and measured later against where
/// that binding puts it on the moved body.
pub(crate) struct Slip(ffb_pattern::DrapeBake);

impl Slip {
    pub(crate) fn start(body: &[[f32; 3]], triangles: &[[u32; 3]], cloth: &[[f32; 3]]) -> Option<Slip> {
        let (t, b, o) = super::conform::bake_points(body, triangles, cloth)?;
        Some(Slip(ffb_pattern::DrapeBake { triangles: t, bary: b, offsets: o, ..Default::default() }))
    }

    /// Mean, 95th percentile and largest distance (mm) between the cloth and where it would be had it moved
    /// with the skin.
    pub(crate) fn measure(&self, body: &[[f32; 3]], triangles: &[[u32; 3]], cloth: &[[f32; 3]]) -> Option<[f32; 3]> {
        let carried = super::conform::rebuild_points(&self.0, body, triangles)?;
        let mut d: Vec<f32> = carried.iter().zip(cloth).map(|(a, b)| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()).collect();
        if d.is_empty() {
            return None;
        }
        let mean = d.iter().sum::<f32>() / d.len() as f32;
        d.sort_by(|a, b| a.total_cmp(b));
        Some([mean, d[(d.len() * 95) / 100], d[d.len() - 1]])
    }
}

/// Publishes the body's surface without stepping the cloth.
pub(crate) fn surface_only(s: &Session, body: &Body, surface: &[[f32; 3]]) {
    if let Some(sink) = &s.sink {
        let extra = crate::attach_cmds::extras(body).0;
        sink.positions(BODY_OBJECT_BASE + body.id, &surface.iter().chain(&extra).flat_map(|p| p.iter().copied()).collect::<Vec<f32>>());
    }
}
