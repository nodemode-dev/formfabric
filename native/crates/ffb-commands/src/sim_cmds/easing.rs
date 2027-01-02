//! Lets a garment that was just laid on a body ease into place without weight: seams meet, stretched cloth comes
//! back to its own size and every triangle comes off the skin, arms and armpits included. It leaves the session's
//! simulation alone and hands back positions only.

use ffb_sim::{Method, Params};

use super::assemble::assemble;
use super::runtime::{Core, Snapshot};
use crate::Session;

const FRAMES: u32 = 4;
const AIR: f32 = 6.0;
const MOST_MM: f32 = 250.0;

pub(crate) fn ease(s: &mut Session) -> Option<Snapshot> {
    let assembled = assemble(&s.garment, &mut s.mesh, &s.bodies).ok()?;
    let mut core = Core::default();
    *core.shared.lock().ok()? = Params { gravity: [0.0; 3], air_damping: AIR, close_frames: FRAMES, substeps: 2, newton: 3, self_collision: true, collision_thickness: 1.0, ..Params::preset("light", Method::Implicit)? };
    core.install(assembled);
    let before = core.placed_snapshot();
    core.step_frames(FRAMES);
    let after = core.snapshot();
    let near = before.iter().zip(&after).all(|(a, b)| a.1.len() == b.1.len() && a.1.iter().zip(&b.1).all(|(p, q)| q.is_finite() && (p - q).abs() < MOST_MM));
    near.then_some(after)
}
