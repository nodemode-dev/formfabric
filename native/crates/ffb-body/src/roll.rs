//! How a limb turns about its own length. The flesh over a shoulder or a hip is anchored to the trunk and hardly
//! takes part when the arm or the thigh rolls; the turn grows along the bone and is whole at the elbow or the knee.
//! A forearm rolls the same way with the hand. One joint for a whole bone gives all of it to the cap of the
//! shoulder, which then swells like a pad. Rigs for games put twist joints along the bone for this; here every point
//! of the skin takes its own share, from where it lies along the bone. Twist joints a rig has are read as the bone
//! they lie on, so that they follow a hand or a knee however it was turned.

use crate::contact::under;
use crate::math::*;
use crate::skin::Frames;
use crate::{ik, measure, Joint};

/// How far a joint on a bone may lean from it and still be one of its twist joints, in radians.
const LEAN: f32 = 0.05;

/// The turn the points along a bone take, from where it starts to where it ends.
#[derive(Debug, Clone, Copy)]
struct Roll {
    /// The joint that carries the bone.
    bone: usize,
    at: V3,
    axis: V3,
    length: f32,
    first: f32,
    last: f32,
}

/// For each joint, the turn the points it carries share out between them.
pub(crate) struct Rolls(Vec<Option<Roll>>);

impl Rolls {
    /// `moved` is each joint's rotation from where it was bound to where the pose has it.
    pub(crate) fn new(joints: &[Joint], bind: &Frames, moved: &[Q]) -> Rolls {
        let mut out = vec![None; joints.len()];
        let arms = measure::arm_chains(joints, &bind.pos).into_iter().map(|a| (a.shoulder, a.elbow, a.wrist));
        let legs = ik::leg_chains(joints, &bind.pos).into_iter().map(|l| (l.a, l.b, l.c));
        let between = |from: usize, to: usize| qmul(qconj(moved[from]), moved[to]);
        for (a, b, c) in arms.chain(legs) {
            let parent = joints[a].parent.map(|p| p as usize).filter(|p| *p < joints.len() && *p != a);
            let held = parent.map_or(moved[a], |p| between(p, a));
            for (bone, end, into, on) in [(a, b, held, IDENTITY), (b, c, between(a, b), between(b, c))] {
                let along = sub(bind.pos[end], bind.pos[bone]);
                if length(along) < 1e-3 {
                    continue;
                }
                let axis = normalize(along);
                let roll = Roll { bone, at: bind.pos[bone], axis, length: length(along), first: -qtwist(into, axis), last: qtwist(on, axis) };
                for (j, slot) in out.iter_mut().enumerate() {
                    if under(joints, j, bone) && !under(joints, j, end) && length(sub(qrot(between(bone, j), axis), axis)) < LEAN {
                        *slot = Some(roll);
                    }
                }
            }
        }
        Rolls(out)
    }

    /// For a point carried by a joint: the joint that carries its bone, and the turn the point takes before that joint
    /// moves it, as a rotation and half a translation.
    pub(crate) fn of(&self, joint: usize, p: V3) -> Option<(usize, Q, Q)> {
        let r = self.0.get(joint)?.as_ref()?;
        let share = smoothstep(dot(sub(p, r.at), r.axis) / r.length);
        let q = qaxis(r.axis, r.first + (r.last - r.first) * share);
        let t = sub(r.at, qrot(q, r.at));
        let d = qmul([t[0], t[1], t[2], 0.0], q);
        Some((r.bone, q, d.map(|x| x * 0.5)))
    }
}
