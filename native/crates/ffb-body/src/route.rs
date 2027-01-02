//! The way from one pose to another that keeps the arms out of the body. Blending two poses joint by joint can
//! carry a hand straight through the hip it is going to rest on; here an arm swings out on the way, as little as
//! it takes, and comes in to where it was going.

use std::collections::BTreeMap;

use crate::contact::{self, Scene};
use crate::ik;
use crate::math::*;
use crate::measure::arm_chains;
use crate::room::ROOM_MM;
use crate::{skin, Body};

const SAMPLES: usize = 10;
const EVERY: usize = 5;
/// Room wanted halfway, on top of what a pose leaves: a garment stands off the body, and a hand comes onto it
/// from outside.
const WIDER_MM: f32 = 80.0;
const ANGLES: [f32; 5] = [0.25, 0.45, 0.65, 0.9, 1.15];
const TOWARDS: [V3; 4] = [[1.0, 0.0, 0.0], [0.8, 0.0, 0.6], [0.8, 0.0, -0.6], [0.3, 0.0, 1.0]];
const GOOD_MM: f32 = 3.0;

struct Swing {
    shoulder: usize,
    wrist: usize,
    towards: V3,
    angle: f32,
}

pub struct Route {
    from: BTreeMap<String, Q>,
    to: BTreeMap<String, Q>,
    swings: Vec<Swing>,
}

fn blend(a: Q, b: Q, u: f32) -> Q {
    let k = if a.iter().zip(&b).map(|(x, y)| x * y).sum::<f32>() < 0.0 { -1.0 } else { 1.0 };
    qnorm(std::array::from_fn(|c| a[c] * (1.0 - u) + b[c] * k * u))
}

fn straight(from: &BTreeMap<String, Q>, to: &BTreeMap<String, Q>, u: f32) -> BTreeMap<String, Q> {
    let of = |p: &BTreeMap<String, Q>, n: &String| p.get(n).copied().unwrap_or(IDENTITY);
    let names: std::collections::BTreeSet<&String> = from.keys().chain(to.keys()).collect();
    names.into_iter().map(|n| (n.clone(), blend(of(from, n), of(to, n), u))).collect()
}

fn swing(body: &Body, pose: &mut BTreeMap<String, Q>, s: &Swing, u: f32) {
    let angle = s.angle * (std::f32::consts::PI * u).sin();
    if angle < 1e-4 {
        return;
    }
    let f = skin::frames(&body.joints, Some(pose));
    let arm = normalize(sub(f.pos[s.wrist], f.pos[s.shoulder]));
    let axis = cross(arm, s.towards);
    let reach = length(axis).atan2(dot(arm, s.towards));
    if length(axis) > 1e-3 {
        ik::turn_world(body, pose, s.shoulder, qaxis(normalize(axis), angle.min(reach)));
    }
}

impl Route {
    pub fn plan(body: &Body, from: &BTreeMap<String, Q>, to: &BTreeMap<String, Q>) -> Route {
        let mut out = Route { from: from.clone(), to: to.clone(), swings: Vec::new() };
        if from == to {
            return out;
        }
        let bind = skin::bind_frames(body);
        let steps: Vec<(f32, BTreeMap<String, Q>)> = (1..SAMPLES).map(|k| k as f32 / SAMPLES as f32).map(|u| (u, straight(from, to, u))).collect();
        for arm in arm_chains(&body.joints, &bind.pos) {
            let mut parts = contact::parts(body, arm.elbow, arm.shoulder);
            parts.moving = parts.moving.into_iter().step_by(EVERY).collect();
            let scenes: Vec<Scene> = steps.iter().map(|(_, p)| Scene::new(body, p, &parts)).collect();
            let side = if bind.pos[arm.wrist][0] < bind.pos[arm.shoulder][0] { -1.0 } else { 1.0 };
            let worst = |towards: V3, angle: f32, stop: f32| {
                let s = Swing { shoulder: arm.shoulder, wrist: arm.wrist, towards, angle };
                let mut worst = 0.0f32;
                for ((u, p), scene) in steps.iter().zip(&scenes) {
                    let mut p = p.clone();
                    swing(body, &mut p, &s, *u);
                    let room = ROOM_MM + WIDER_MM * (std::f32::consts::PI * u).sin();
                    worst = scene.wants(&p, room).iter().map(|w| w.2).fold(worst, f32::max);
                    if worst >= stop {
                        break;
                    }
                }
                worst
            };
            let mut best = (worst([0.0; 3], 0.0, f32::INFINITY), None);
            'search: for angle in ANGLES {
                for t in TOWARDS {
                    if best.0 < GOOD_MM {
                        break 'search;
                    }
                    let t = normalize([t[0] * side, t[1], t[2]]);
                    let lack = worst(t, angle, best.0);
                    if lack < best.0 {
                        best = (lack, Some((t, angle)));
                    }
                }
            }
            if let (_, Some((towards, angle))) = best {
                out.swings.push(Swing { shoulder: arm.shoulder, wrist: arm.wrist, towards, angle });
            }
        }
        out
    }

    /// The pose at `u`, 0 at the start and 1 at the end.
    pub fn at(&self, body: &Body, u: f32) -> BTreeMap<String, Q> {
        let mut pose = straight(&self.from, &self.to, u.clamp(0.0, 1.0));
        for s in &self.swings {
            swing(body, &mut pose, s, u.clamp(0.0, 1.0));
        }
        pose
    }
}
