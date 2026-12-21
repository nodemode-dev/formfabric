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

/// The simulation's time step, seconds.
pub(crate) fn time_step(s: &Session) -> f32 {
    lock(&s.sim.core).params.time_step
}

/// One cloth frame against `surface` as the body's collider (its own triangles), with the other bodies and the
/// floor as they are; publishes the cloth and the surface. Returns the deepest penetration after the frame (mm).
pub(crate) fn frame(s: &Session, body: &Body, surface: &[[f32; 3]]) -> f32 {
    let colliders = scene(s, &[body.id], adapter::mesh_collider(surface.to_vec(), &body.triangles));
    let (snapshot, depth) = {
        let mut c = lock(&s.sim.core);
        c.sink = s.sink.clone();
        if let Some(st) = c.stepper.as_mut() {
            st.set_colliders(colliders.clone());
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

/// Publishes the body's surface without stepping the cloth.
pub(crate) fn surface_only(s: &Session, body: &Body, surface: &[[f32; 3]]) {
    if let Some(sink) = &s.sink {
        sink.positions(BODY_OBJECT_BASE + body.id, &surface.iter().flat_map(|p| p.iter().copied()).collect::<Vec<f32>>());
    }
}
