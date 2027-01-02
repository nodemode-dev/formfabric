//! Room for clothes: a pose that lays a hand or a forearm on the body, or into it, leaves no place for the cloth
//! between the two. The arm is turned at the shoulder, the elbow and the wrist, as little as it takes and within
//! the range of each joint, until everything below the middle of the upper arm is clear of the body and of the
//! other arm.

use std::collections::{BTreeMap, HashSet};

use crate::contact::{self, Parts, Scene};
use crate::ik;
use crate::math::*;
use crate::measure::{arm_chains, ArmChain, Side};
use crate::{skin, Body};

/// The gap a pose leaves between an arm and the body, in millimetres: two skin offsets and the cloth.
pub const ROOM_MM: f32 = 10.0;
/// The gap between the two hands and forearms, which may rest on each other.
pub const ARMS_MM: f32 = 3.0;
/// The gap under a hand or an arm that lies on the body: the skin offset of both and one layer of cloth. With less
/// the cloth between them is crushed.
pub const LAID_MM: f32 = 9.0;
/// What a point of an arm's bone inside the body counts for, in millimetres: more than any skin that touches.
const DEEP_MM: f32 = 400.0;
/// How many points of each bone are looked at.
const BONE: usize = 5;
/// One point of the arm in this many is looked at: the skin is finer than the room asked for.
const EVERY: usize = 3;
/// How straight down an arm points that hangs, as the cosine.
const HANGS: f32 = 0.8;
/// How far it is swung out at once, in degrees, and how often.
const SWING: f32 = 1.5;
const SWINGS: usize = 24;
const PASSES: usize = 4;
const ROUNDS: usize = 12;
const CLOSE_MM: f32 = 1.0;
const EXTRA_MM: f32 = 0.5;
const MOST_TURN: f32 = 0.12;
const MOST_TOTAL: f32 = 0.8;
/// How much harder the elbow and the wrist are to turn than the shoulder.
const HARDNESS: [f32; 3] = [1.0, 2.0, 3.0];
const DAMPING: f32 = 400.0;

/// A joint's name and the rotation wanted of it, to the nearest one it can take.
pub type Hold<'a> = dyn Fn(&str, Q) -> Q + 'a;

fn solve9(mut a: [[f32; 10]; 9]) -> Option<[f32; 9]> {
    for c in 0..9 {
        let p = (c..9).max_by(|x, y| a[*x][c].abs().total_cmp(&a[*y][c].abs()))?;
        if a[p][c].abs() < 1e-9 {
            return None;
        }
        a.swap(c, p);
        let row = a[c];
        for (r, other) in a.iter_mut().enumerate() {
            if r != c {
                let k = other[c] / row[c];
                other.iter_mut().zip(&row).for_each(|(x, y)| *x -= k * y);
            }
        }
    }
    let mut out = [0.0; 9];
    for (i, o) in out.iter_mut().enumerate() {
        *o = a[i][9] / a[i][i];
    }
    Some(out)
}

/// A body's arms, each with the points below the middle of its upper arm and what they must stay clear of: the rest
/// of the body, and the other arm.
pub struct Arms(Vec<(ArmChain, Parts, Parts)>);

impl Arms {
    pub fn new(body: &Body) -> Arms {
        let bind = skin::bind_frames(body);
        let arms = arm_chains(&body.joints, &bind.pos);
        let split = arms.iter().map(|arm| {
            let mut trunk = contact::parts(body, arm.shoulder, arm.shoulder);
            let (from, to) = (bind.pos[arm.shoulder], bind.pos[arm.elbow]);
            let along = normalize(sub(to, from));
            let half = 0.5 * length(sub(to, from));
            trunk.moving.retain(|v| dot(sub(body.positions[*v as usize], from), along) > half);
            let below: HashSet<u32> = arms.iter().filter(|o| o.wrist != arm.wrist).flat_map(|o| contact::parts(body, o.elbow, o.shoulder).moving).collect();
            let (theirs, rest): (Vec<u32>, Vec<u32>) = trunk.triangles.iter().partition(|t| body.triangles[**t as usize].iter().any(|v| below.contains(v)));
            trunk.triangles = rest;
            trunk.moving = trunk.moving.into_iter().step_by(EVERY).collect();
            let other = Parts { moving: trunk.moving.clone(), obstacle: Vec::new(), triangles: theirs };
            (*arm, trunk, other)
        });
        Arms(split.collect())
    }

    /// Swings an arm that hangs out from the shoulder until it is clear, as it hangs beside a broad body: the elbow and
    /// the wrist stay as they are.
    fn hang(&self, body: &Body, pose: &mut BTreeMap<String, Q>, room: f32, hold: &Hold) {
        for (arm, trunk, _) in &self.0 {
            let at = skin::frames(&body.joints, Some(pose)).pos;
            let down = normalize(sub(at[arm.wrist], at[arm.shoulder]));
            if -down[1] < HANGS {
                continue;
            }
            let scene = Scene::new(body, pose, trunk);
            let out = if arm.side == Side::Left { 1.0 } else { -1.0 };
            let start = pose.clone();
            let mut best: Option<(f32, BTreeMap<String, Q>)> = None;
            for step in 0..=SWINGS {
                let mut next = start.clone();
                ik::turn_world(body, &mut next, arm.shoulder, qaxis([0.0, 0.0, 1.0], (out * SWING * step as f32).to_radians()));
                let name = &body.joints[arm.shoulder].name;
                if let Some(q) = next.get(name).copied() {
                    next.insert(name.clone(), hold(name, q));
                }
                let lack = scene.wants(&next, room).iter().map(|w| w.2).fold(0.0, f32::max);
                if best.as_ref().is_none_or(|(l, _)| lack < l - CLOSE_MM) {
                    best = Some((lack, next));
                }
                if lack < CLOSE_MM {
                    break;
                }
            }
            if let Some((_, next)) = best {
                *pose = next;
            }
        }
    }

    /// What the arm of a wrist must stay clear of as it stands in a pose, for trying that arm out. `across` counts the
    /// other arm too.
    pub fn around<'a>(&'a self, body: &'a Body, pose: &BTreeMap<String, Q>, wrist: usize, across: bool) -> Around<'a> {
        let arm = self.0.iter().find(|(a, _, _)| a.wrist == wrist);
        let scenes = arm.into_iter().flat_map(|(_, trunk, other)| {
            let other = across.then(|| (Scene::new(body, pose, other), ARMS_MM));
            std::iter::once((Scene::new(body, pose, trunk), LAID_MM)).chain(other)
        });
        Around { body, arm: arm.map(|(a, _, _)| *a), scenes: scenes.collect() }
    }
}

/// An arm and what it must stay clear of.
pub struct Around<'a> {
    body: &'a Body,
    arm: Option<ArmChain>,
    scenes: Vec<(Scene<'a>, f32)>,
}

impl Around<'_> {
    /// How much further than it has to the nearest of the points `of` stays off, in millimetres.
    pub fn spare(&self, pose: &BTreeMap<String, Q>, of: &[u32]) -> f32 {
        self.scenes.iter().map(|(scene, room)| scene.gap(pose, of) - room).fold(f32::INFINITY, f32::min)
    }

    /// What the arm lacks of the room it is given, in millimetres: the most at one point, and all points together.
    pub fn lack(&self, pose: &BTreeMap<String, Q>) -> (f32, f32) {
        let (most, all) = self.scenes.iter().flat_map(|(scene, room)| scene.wants(pose, *room)).fold((0.0f32, 0.0), |(most, all), w| (w.2.max(most), all + w.2));
        let (Some(arm), Some((trunk, _))) = (self.arm, self.scenes.first()) else { return (most, all) };
        let at = skin::frames(&self.body.joints, Some(pose)).pos;
        let bone = |a: usize, b: usize| (1..=BONE).map(move |k| (a, b, k as f32 / BONE as f32));
        let deep = bone(arm.shoulder, arm.elbow).chain(bone(arm.elbow, arm.wrist)).filter(|(a, _, k)| *k > 0.5 || *a == arm.elbow).filter(|(a, b, k)| trunk.holds(add(lerp(at[*a], at[*b], *k), self.body.pose_offset))).count() as f32;
        (if deep > 0.0 { most.max(DEEP_MM) } else { most }, all + deep * DEEP_MM)
    }
}

/// Turns the arms of `body` in `pose` until they keep `room` millimetres from the body. Returns the largest lack
/// of room before and after; the pose is left alone where the arms had room, and so are the arms in `placed`.
pub fn make(body: &Body, pose: &mut BTreeMap<String, Q>, room: f32, hold: &Hold, placed: &[Side]) -> (f32, f32) {
    let mut arms = Arms::new(body);
    arms.0.retain(|(a, _, _)| !placed.contains(&a.side));
    arms.hang(body, pose, room, hold);
    let (mut before, mut after) = (0.0f32, 0.0f32);
    for pass in 0..PASSES {
        after = 0.0;
        for (arm, trunk, other) in &arms.0 {
            let chain = [arm.shoulder, arm.elbow, arm.wrist];
            let (scene, across) = (Scene::new(body, pose, trunk), Scene::new(body, pose, other));
            let mut best: Option<(f32, BTreeMap<String, Q>)> = None;
            let mut turned = [0.0f32; 3];
            for round in 0..=ROUNDS {
                let mut wants = scene.wants(pose, room);
                wants.extend(across.wants(pose, ARMS_MM));
                let lack = wants.iter().map(|w| w.2).fold(0.0, f32::max);
                if pass == 0 && round == 0 {
                    before = before.max(lack);
                }
                if best.as_ref().is_none_or(|(d, _)| lack < *d) {
                    best = Some((lack, pose.clone()));
                }
                if lack < CLOSE_MM || round == ROUNDS {
                    break;
                }
                let f = skin::frames(&body.joints, Some(pose));
                let mut a = [[0.0f32; 10]; 9];
                let share = 1.0 / wants.iter().map(|w| w.2).sum::<f32>().max(1e-6);
                for (p, n, d) in &wants {
                    let mut j = [0.0f32; 9];
                    for (k, joint) in chain.iter().enumerate() {
                        let arm = sub(sub(*p, body.pose_offset), f.pos[*joint]);
                        j[3 * k..3 * k + 3].copy_from_slice(&cross(arm, *n));
                    }
                    let w = d * share;
                    for r in 0..9 {
                        for c in 0..9 {
                            a[r][c] += w * j[r] * j[c];
                        }
                        a[r][9] += w * j[r] * (d + EXTRA_MM);
                    }
                }
                for (r, row) in a.iter_mut().enumerate() {
                    row[r] += DAMPING * HARDNESS[r / 3] * HARDNESS[r / 3];
                }
                let Some(turn) = solve9(a) else { break };
                for (k, joint) in chain.iter().enumerate() {
                    let w = [turn[3 * k], turn[3 * k + 1], turn[3 * k + 2]];
                    let angle = length(w).min(MOST_TURN).min(MOST_TOTAL - turned[k]).max(0.0);
                    if angle > 1e-5 {
                        turned[k] += angle;
                        ik::turn_world(body, pose, *joint, qaxis(normalize(w), angle));
                        let name = &body.joints[*joint].name;
                        if let Some(q) = pose.get(name).copied() {
                            pose.insert(name.clone(), hold(name, q));
                        }
                    }
                }
            }
            if let Some((lack, kept)) = best {
                *pose = kept;
                after = after.max(lack);
            }
        }
        if before < CLOSE_MM || (pass > 0 && after < CLOSE_MM) {
            break;
        }
    }
    (before, after)
}
