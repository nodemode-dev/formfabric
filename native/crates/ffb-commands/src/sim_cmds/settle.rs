use serde_json::{json, Value};

use super::build::ensure;
use super::ops::{state_json, Clock};
use super::runtime::{lock, publish};
use crate::{Command, CommandError, Group, Session, WRITE};

const MAX_VERTICES: usize = 60_000;
const BUDGET_SECONDS: f32 = 60.0;
const MAX_FRAMES: f64 = 2000.0;
const QUIET_WINDOWS: u32 = 3;
const RUNAWAY_MM: f32 = 20_000.0;
const DEFAULT_RELAXATION: f64 = 60.0;

fn bad(message: impl Into<String>) -> CommandError {
    CommandError::new("bad_args", message)
}

fn arg(a: &Value, key: &str, default: f64, lo: f64, hi: f64) -> Result<f64, CommandError> {
    let v = a.get(key).and_then(Value::as_f64).unwrap_or(default);
    if !(lo..=hi).contains(&v) {
        return Err(bad(format!("{key} must be from {lo} to {hi}")));
    }
    Ok(v)
}

fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "max_seconds": {"type": "number", "minimum": 0.1, "maximum": 30.0, "default": 2.0, "unit": "s", "description": "Simulated time after which the settle stops even if the cloth still moves."},
            "quiet_mm": {"type": "number", "minimum": 0.01, "maximum": 100.0, "default": 3.0, "unit": "mm", "description": "The cloth is quiet in a window when 95 percent of its vertices moved less than this over the window."},
            "window_ms": {"type": "number", "minimum": 10.0, "maximum": 2000.0, "default": 100.0, "unit": "ms", "description": "Length of one measuring window in simulated time, rounded to whole frames."},
            "after_ms": {"type": "number", "minimum": 0.0, "maximum": 30000.0, "default": 500.0, "unit": "ms", "description": "Quiet windows count only after this much simulated time, so a garment that starts still is not taken as settled."},
            "relaxation": {"type": "number", "minimum": 0.0, "maximum": 500.0, "default": DEFAULT_RELAXATION, "unit": "1/s", "description": "Extra velocity damping during the settle only, velocities scaled by exp(-relaxation dt) each substep; it is taken off again afterwards. 0 settles with the normal damping."}
        },
        "required": [],
        "additionalProperties": false
    })
}

fn percentile95(mut v: Vec<f32>) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    let k = ((v.len() as f64 * 0.95).ceil() as usize).clamp(1, v.len()) - 1;
    let (_, at, _) = v.select_nth_unstable_by(k, f32::total_cmp);
    *at
}

pub(crate) fn settle(s: &mut Session, a: &Value) -> Result<Value, CommandError> {
    let max_seconds = arg(a, "max_seconds", 2.0, 0.1, 30.0)?;
    let quiet_mm = arg(a, "quiet_mm", 3.0, 0.01, 100.0)? as f32;
    let window_ms = arg(a, "window_ms", 100.0, 10.0, 2000.0)?;
    let after_ms = arg(a, "after_ms", 500.0, 0.0, 30_000.0)?;
    let relaxation = arg(a, "relaxation", DEFAULT_RELAXATION, 0.0, 500.0)? as f32;
    ensure(s)?;
    let shared = s.sim.params.clone();
    let kept = {
        let mut p = shared.lock().unwrap_or_else(|e| e.into_inner());
        let kept = p.relaxation;
        p.relaxation = relaxation;
        kept
    };
    let outcome = run(s, max_seconds, quiet_mm, window_ms, after_ms);
    shared.lock().unwrap_or_else(|e| e.into_inner()).relaxation = kept;
    lock(&s.sim.core).sync_params();
    let report = outcome?;
    let (snapshot, sink) = {
        let c = lock(&s.sim.core);
        (c.snapshot(), c.sink.clone())
    };
    publish(&sink, &snapshot);
    let mut out = state_json(s);
    if let Some(map) = out.as_object_mut() {
        map.insert("settle".into(), report);
    }
    Ok(out)
}

fn run(s: &mut Session, max_seconds: f64, quiet_mm: f32, window_ms: f64, after_ms: f64) -> Result<Value, CommandError> {
    let core = s.sim.core.clone();
    let mut c = lock(&core);
    c.sink = s.sink.clone();
    if c.solid > MAX_VERTICES {
        return Err(bad(format!("sim.settle refuses {} vertices (limit {MAX_VERTICES}); use sim.start for large garments", c.solid)));
    }
    c.sync_params();
    let dt = f64::from(c.params.time_step.max(1.0e-4));
    let window = ((window_ms / 1000.0 / dt).round() as u64).max(1);
    let after = (after_ms / 1000.0 / dt).round() as u64;
    let total = (max_seconds / dt).round().clamp(1.0, MAX_FRAMES) as u64;
    let solid = c.solid;
    let current = |c: &super::runtime::Core| -> Vec<[f32; 3]> { c.stepper.as_ref().map_or(Vec::new(), |st| st.positions()[..solid.min(st.positions().len())].to_vec()) };
    let mut mark = current(&c);
    let mut best: Option<(f32, u64, Vec<[f32; 3]>)> = None;
    let mut history: Vec<f32> = Vec::new();
    let (mut quiet, mut frames, mut settled) = (0u32, 0u64, false);
    let clock = Clock::start();
    while frames < total && !clock.over(BUDGET_SECONDS) {
        c.step_frames(1);
        frames += 1;
        if frames % window != 0 {
            continue;
        }
        let now = current(&c);
        if now.iter().flatten().any(|v| !v.is_finite() || v.abs() > RUNAWAY_MM) {
            return Err(CommandError::new("unstable", format!("the cloth ran away at frame {frames} (a position is not finite or beyond {RUNAWAY_MM} mm); reset and settle again with more substeps")));
        }
        let moved: Vec<f32> = now.iter().zip(&mark).map(|(p, q)| ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()).collect();
        let p95 = percentile95(moved);
        history.push(p95);
        mark = now;
        if frames < after {
            continue;
        }
        if best.as_ref().is_none_or(|b| p95 < b.0) {
            best = Some((p95, frames, mark.clone()));
        }
        quiet = if p95 < quiet_mm { quiet + 1 } else { 0 };
        if quiet >= QUIET_WINDOWS {
            settled = true;
            break;
        }
    }
    let mut restored = None;
    if !settled {
        if let Some((_, at, positions)) = best.as_ref() {
            if let Some(st) = c.stepper.as_mut() {
                let mut full = st.positions().to_vec();
                full[..positions.len()].copy_from_slice(positions);
                st.set_positions(&full);
                restored = Some(*at);
            }
        }
    }
    let round = |x: f32| (f64::from(x) * 1000.0).round() / 1000.0;
    Ok(json!({
        "settled": settled,
        "frames": frames,
        "seconds": round((frames as f64 * dt) as f32),
        "window_frames": window,
        "quiet_windows": quiet,
        "motion_mm": history.last().copied().map(round),
        "history_mm": history.iter().map(|x| round(*x)).collect::<Vec<_>>(),
        "restored_frame": restored,
        "budget_reached": frames < total && !settled,
    }))
}

pub(crate) fn commands() -> Vec<Command> {
    vec![Command {
        id: "sim.settle",
        mcp: "sim_settle",
        group: Group::Sim,
        label: "Settle",
        description: "Step the simulation until the cloth is still: every window (default 100 ms of simulated time, rounded to frames) the 95th percentile of how far each vertex moved over the window is measured, and once past after_ms (default 500 ms) three quiet windows in a row (under quiet_mm, default 3 mm) end the settle. If max_seconds (default 2) runs out first, the quietest measured state after after_ms is put back. Extra relaxation damping applies during the settle only. Stops with the code unstable if a position goes non-finite or beyond 20 m. The count is in frames, so the same garment settles the same way every time.",
        keys: &[],
        hints: WRITE,
        schema,
        run: settle,
    }]
}
