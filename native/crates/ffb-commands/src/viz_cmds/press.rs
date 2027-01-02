//! What the garment does to the skin under it: the pressure of the pressure map, as forces on the body's points.

use glam::DVec3;

use super::maps::{self, Component, Kind};
use super::scene;
use crate::sim_cmds::{bake_points, mesh_collider};
use crate::Session;

const PASCALS: f64 = 1000.0;
const SQUARE_METRES: f64 = 1e-6;
/// The most a garment presses with, above the firmest compression stocking: a sharp crease reads higher, by the
/// bend of one triangle, and would jab the skin.
const MOST_KPA: f32 = 8.0;
/// Times a load spreads to the points around it, each keeping half: a garment rests on an area, not on a point.
const SPREAD: usize = 2;

fn spread(load: Vec<DVec3>, triangles: &[[u32; 3]]) -> Vec<DVec3> {
    let mut beside = vec![0.0f64; load.len()];
    for i in triangles.iter().flatten() {
        beside[*i as usize] += 2.0;
    }
    (0..SPREAD).fold(load, |load, _| {
        let share: Vec<DVec3> = load.iter().zip(&beside).map(|(f, n)| *f * (0.5 / n.max(1.0))).collect();
        let mut next: Vec<DVec3> = load.iter().zip(&beside).map(|(f, n)| if *n > 0.0 { *f * 0.5 } else { *f }).collect();
        for t in triangles {
            for k in 0..3 {
                let from = share[t[k] as usize];
                next[t[(k + 1) % 3] as usize] += from;
                next[t[(k + 2) % 3] as usize] += from;
            }
        }
        next
    })
}

fn v3(p: [f32; 3]) -> DVec3 {
    DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
}

/// The force of the garment, as the simulation has it now, on each point of a body whose skin stands at `surface`
/// (millimetres): newtons, straight into the skin. Empty where nothing presses.
pub(crate) fn push(s: &mut Session, surface: &[[f32; 3]], triangles: &[[u32; 3]]) -> Vec<(u32, [f64; 3])> {
    let Ok(scene) = scene::build(s, 0) else { return Vec::new() };
    let scene = scene.against(mesh_collider(surface.to_vec(), triangles));
    let positions: Vec<Vec<[f32; 3]>> = scene.panels.iter().map(|p| p.positions.clone()).collect();
    let pressure = maps::compute(&scene, &positions, Kind::Pressure, Component::Max);
    let (mut at, mut force) = (Vec::new(), Vec::new());
    for ((panel, x), kpa) in scene.panels.iter().zip(&positions).zip(&pressure) {
        let mut area = vec![0.0f64; x.len()];
        for t in &panel.triangles {
            let [a, b, c] = t.map(|i| x.get(i as usize).map_or(DVec3::ZERO, |p| v3(*p)));
            let third = (b - a).cross(c - a).length() / 6.0;
            t.iter().filter_map(|i| area.get_mut(*i as usize).map(|w| *w += third)).count();
        }
        for ((p, k), w) in x.iter().zip(kpa).zip(&area) {
            if k.is_finite() && *k > 0.0 {
                at.push(*p);
                force.push(f64::from(k.min(MOST_KPA)) * PASCALS * w * SQUARE_METRES);
            }
        }
    }
    let Some((on, bary, _)) = bake_points(surface, triangles, &at) else { return Vec::new() };
    let mut sum = vec![DVec3::ZERO; surface.len()];
    for ((t, b), f) in on.iter().zip(&bary).zip(&force) {
        let corners = triangles[*t as usize];
        let [p, q, r] = corners.map(|i| v3(surface[i as usize]));
        let inward = -(q - p).cross(r - p).normalize_or_zero() * *f;
        for (i, k) in corners.iter().zip([b[0], b[1], 1.0 - b[0] - b[1]]) {
            sum[*i as usize] += inward * f64::from(k);
        }
    }
    spread(sum, triangles).iter().enumerate().filter(|(_, f)| f.length_squared() > 0.0).map(|(i, f)| (i as u32, f.to_array())).collect()
}
