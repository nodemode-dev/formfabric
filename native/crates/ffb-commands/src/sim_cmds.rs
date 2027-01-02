mod adapter;
mod anchors;
mod apply;
mod assemble;
mod build;
pub(crate) mod carry;
mod conform;
mod drape;
mod drapetest;
mod easing;
mod foldrule;
mod gather;
mod ops;
mod packet;
mod pinch;
mod pins;
mod refit;
mod runtime;
mod seams;
mod settle;
mod states;
pub(crate) mod surface;
mod weld;
mod wind;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use crate::{Command, Session};

pub(crate) use adapter::{mesh_collider, self_hits};
pub(crate) use build::keyed_rebuilder;
pub(crate) use build::ensure as ensure_built;
pub(crate) use anchors::follow as follow_skin;
pub(crate) use conform::{bake_points, conform_to, reconstruct, write_poses};
pub(crate) use pinch::current_positions;
pub(crate) use drape::rigid_fit;
pub(crate) use easing::ease;
pub(crate) use foldrule::{earlier_folds, keep_part_folds, keep_saved_folds};
pub(crate) use pins::{keyed_vertices as keyed_pin_vertices, MAX_PINS};
pub(crate) use seams::rest_angle;

pub struct SimState {
    pub(crate) core: Arc<Mutex<runtime::Core>>,
    pub(crate) running: Arc<AtomicBool>,
    pub(crate) generation: Arc<AtomicU64>,
    pub(crate) seen: HashMap<u32, u64>,
    pub(crate) carry: carry::Carry,
    pub(crate) conformed: HashMap<u64, conform::Poses>,
    pub(crate) tissue: HashMap<u32, ffb_shape::tissue::Live>,
    pub(crate) preset: String,
    pub(crate) base_preset: String,
    pub(crate) device: String,
    pub(crate) auto_method: bool,
    pub(crate) params: Arc<Mutex<ffb_sim::Params>>,
    pub(crate) live: Mutex<serde_json::Value>,
    pub(crate) pulse: Arc<runtime::Pulse>,
}

impl Default for SimState {
    fn default() -> Self {
        let core = runtime::Core::default();
        SimState {
            pulse: core.pulse.clone(),
            params: core.shared.clone(),
            live: Mutex::new(serde_json::Value::Null),
            core: Arc::new(Mutex::new(core)),
            running: Arc::new(AtomicBool::new(false)),
            generation: Arc::new(AtomicU64::new(0)),
            seen: HashMap::new(),
            carry: carry::Carry::default(),
            conformed: HashMap::new(),
            tissue: HashMap::new(),
            preset: "light".into(),
            base_preset: "light".into(),
            device: "cpu".into(),
            auto_method: true,
        }
    }
}

impl Drop for SimState {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Release);
        self.generation.fetch_add(1, Ordering::AcqRel);
    }
}

fn overlay(session: &mut Session) {
    let Session { garment, mesh, sim, sink, .. } = session;
    let Some(sink) = sink.clone() else {
        sim.seen.clear();
        return;
    };
    for panel in &garment.panels {
        let sig = drape::placement_signature(panel);
        let previous = sim.seen.insert(panel.id, sig);
        if previous == Some(sig) {
            continue;
        }
        let ensured = mesh.ensure(panel, false);
        let Ok(built) = ensured.built else { continue };
        match carry::seen(sim, panel, ensured.key, built.mesh.positions.len()) {
            Some(points) => sink.positions(panel.id, &points),
            None if previous.is_some() => sink.positions(panel.id, &ffb_mesh::layout::positions_3d(&built.mesh, panel)),
            None => {}
        }
    }
}

pub(crate) fn after_change(session: &mut Session, command: &str) {
    if command.starts_with("file.") || command == "sample.load" {
        session.sim.seen.clear();
    }
    if matches!(command, "file.new" | "file.open" | "sample.load") {
        session.sim.running.store(false, Ordering::Release);
        session.sim.generation.fetch_add(1, Ordering::AcqRel);
        let mut c = runtime::lock(&session.sim.core);
        c.stepper = None;
        c.solid = 0;
        c.stats = Default::default();
    }
    overlay(session);
    let core = session.sim.core.clone();
    let built = {
        let mut c = runtime::lock(&core);
        c.sink = session.sink.clone();
        c.wind = session.garment.wind.clone();
        if c.stepper.is_some() {
            c.stale = true;
        }
        c.stepper.is_some()
    };
    if built && session.sim.running.load(Ordering::Acquire) && build::ensure(session).is_err() {
        session.sim.running.store(false, Ordering::Release);
        session.sim.generation.fetch_add(1, Ordering::AcqRel);
        runtime::lock(&core).stepper = None;
    }
}

pub(crate) fn commands() -> Vec<Command> {
    let mut all = ops::commands();
    all.extend(pins::commands());
    all.extend(apply::commands());
    all.extend(pinch::commands());
    all.extend(refit::commands());
    all.extend(drapetest::commands());
    all.extend(settle::commands());
    all.extend(anchors::commands());
    all.extend(packet::commands());
    all.extend(conform::commands());
    all.extend(foldrule::commands());
    all
}
