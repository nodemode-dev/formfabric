//! Hands that lie on something. A stance of fixed angles puts a hand on a knee, a chin or the other hand on one
//! build and beside it, or inside it, on the next. Here the stances whose hands touch are finished on the body
//! itself: the surface is measured where the hand goes, the hand is laid against it, and the arm follows with its
//! elbow where people hold it.

use std::collections::BTreeMap;

use ffb_body::contact;
use ffb_body::ik::{self, Limb};
use ffb_body::math::*;
use ffb_body::measure::Side;
use ffb_body::room::{Around, Arms};
use ffb_body::{skin, Body};

/// What a hand leaves between itself and what it lies on, in millimetres: the room `ffb_body::room` asks for and a
/// little.
const LAID_MM: f32 = ffb_body::room::LAID_MM + 1.0;
/// Between two hands.
const SKIN_MM: f32 = ffb_body::room::ARMS_MM + 1.0;
/// How far across a hand and along a limb the surface is measured.
const PATCH_MM: f32 = 32.0;
/// What is tried until an arm is clear of the body: how far the hand is lifted off, in millimetres, and how far the
/// elbow is opened outwards about the line from shoulder to wrist, in degrees.
const LIFTS: [f32; 6] = [0.0, 5.0, 10.0, 17.0, 26.0, 38.0];
const OPENS: [f32; 11] = [0.0, 10.0, -10.0, 20.0, -20.0, 32.0, 44.0, 56.0, 70.0, 84.0, -32.0];
const CLEAR_MM: f32 = 1.0;
/// Millimetres of lift that look as odd as a degree of an elbow held out.
const ODD: f32 = 0.5;
/// An arm no odder than this is taken at once; one that touches the body comes after every one that is clear.
const EVERYDAY: f32 = 12.0;
const NEVER: f32 = 1000.0;
/// How often the arm follows the hand that follows the arm.
const SETTLES: usize = 3;
/// How far people let an arm out to hold something: the elbow stays a little bent.
const EASY: f32 = 0.84;
const EASY_BEHIND: f32 = 0.94;
/// How much higher the hand on top lies in front, its thumb over the edge of the other, and how much lower behind the
/// back, under the thumb of the other.
const OVER_MM: f32 = 22.0;
/// How high an arm laid across the front goes, between the hips (0) and the shoulders (1).
const WAIST: f32 = 0.42;
/// The same for the lower and the upper of two crossed arms.
const CROSSED: [f32; 2] = [0.56, 0.66];
/// How far across a crossed arm reaches, as a share of the other shoulder's distance: less on a chest too broad for it.
const ACROSS: [f32; 4] = [0.28, 0.1, -0.1, -0.3];
/// How far a hand bends on its forearm, in degrees: toward the palm, toward the back, to the side of the thumb and to
/// the side of the little finger. Measured averages are 74, 67, 29 and 39; these are the tighter ones of the
/// Australian tables of average joint movement. The rigs' own ranges allow 80 to every side, which no wrist does.
pub const WRIST: [f32; 4] = [70.0, 60.0, 20.0, 30.0];
/// How much of that a hand at rest on something uses.
const AT_EASE: f32 = 0.7;
/// How far the palm may be off the surface it lies on, in degrees, before another elbow is tried.
const TILT: f32 = 25.0;
/// How much of the thumb's way may point out of a palm that lies on something.
const BESIDE: f32 = 0.15;
/// The same for a loose fist, whose thumb lies along the first finger.
const FIST: f32 = 0.35;
/// How much of the spread between the fingers, which a body is modelled with, closes when the hand rests, and how far
/// the thumb stands off them then, in degrees.
const CLOSED: f32 = 0.8;
const THUMB: f32 = 32.0;
/// How far a finger or the thumb moves for that at most, in degrees.
const ASIDE: f32 = 18.0;
/// How much of each length of a finger, from the knuckle on, may point out of a palm that lies on something: the
/// fingers lie down with it, a little curled.
const CURLED: [f32; 3] = [0.06, 0.16, 0.24];
/// How far the lengths of a finger bend at most over what a palm lies on, in degrees, and in how many steps.
const GRIP: [f32; 3] = [28.0, 30.0, 18.0];
const GRIPS: usize = 6;
/// How much nearer to the wrist than the middle finger's knuckle another one is at most.
const KNUCKLES: f32 = 0.7;
/// How far an elbow bends before the arm is squashed, in degrees: 25 less than the 150 it goes.
const FOLDED: f32 = 125.0;
/// How far at once, in degrees, and how often a knee is opened to clear the other leg.
const KNEE_STEP: f32 = 4.0;
const KNEE_STEPS: usize = 12;
const UP: V3 = [0.0, 1.0, 0.0];

type Pose = BTreeMap<String, Q>;

/// A joint's name and the rotation wanted of it, to the nearest one it can take.
pub type Hold<'a> = dyn Fn(&str, Q) -> Q + 'a;

/// A hand as it is bound: where the middle of its palm lies from the wrist, which way the palm and the fingers
/// face, and how thick it is there.
struct Hand {
    arm: Limb,
    /// 1 on the left, where x is positive.
    side: f32,
    fingers: V3,
    palm: V3,
    middle: f32,
    knuckle: V3,
    front: f32,
    back: f32,
    /// The thumb's first joint and its last.
    thumb: Option<(usize, usize)>,
    /// The joints of the other fingers from the knuckle on, the middle finger first.
    others: Vec<Vec<usize>>,
    /// The skin of the hand, and of the whole arm.
    skin: Vec<u32>,
    arm_skin: Vec<u32>,
}

/// The part of a hand that lies on something.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    Palm,
    Back,
    Knuckle,
}

/// How far a hand was lifted off where it was to lie, how much room its arm still lacks, in millimetres, and how odd
/// the arm looks for it.
#[derive(Debug, Clone, Copy, Default)]
struct Laid {
    lift: f32,
    lack: f32,
    odd: f32,
}

/// Where a hand ended up facing.
#[derive(Debug, Clone, Copy)]
struct Facing {
    fingers: V3,
    palm: V3,
}

impl Hand {
    /// The rotation from how the hand is bound to fingers and palm facing these ways.
    fn turned(&self, fingers: V3, palm: V3) -> Q {
        let to = |f: V3, p: V3| {
            let f = normalize(f);
            let p = flat(p, f);
            qfrom_columns(f, p, cross(f, p))
        };
        qmul(to(fingers, palm), qconj(to(self.fingers, self.palm)))
    }

    /// The way to the thumb of a hand that faces so.
    fn thumb(&self, f: &Facing) -> V3 {
        scale(cross(f.palm, f.fingers), self.side)
    }

    /// From the wrist to the part that touches.
    fn arm_to(&self, part: Part, f: &Facing) -> V3 {
        let middle = scale(f.fingers, self.middle);
        match part {
            Part::Palm => add(middle, scale(f.palm, self.front)),
            Part::Back => sub(middle, scale(f.palm, self.back)),
            Part::Knuckle => qrot(self.turned(f.fingers, f.palm), self.knuckle),
        }
    }
}

struct Figure<'a> {
    body: &'a Body,
    bind: skin::Frames,
    hands: Vec<Hand>,
    legs: Vec<Limb>,
    head: Option<usize>,
    trunk: Vec<u32>,
    skull: Vec<u32>,
    limb: Vec<Vec<u32>>,
    arms: Arms,
}

fn below(body: &Body, mut j: usize, root: usize) -> bool {
    for _ in 0..body.joints.len() {
        if j == root {
            return true;
        }
        match body.joints[j].parent.map(|p| p as usize).filter(|p| *p != j && *p < body.joints.len()) {
            Some(p) => j = p,
            None => return false,
        }
    }
    false
}

fn flat(v: V3, n: V3) -> V3 {
    normalize(sub(v, scale(n, dot(v, n))))
}

impl<'a> Figure<'a> {
    fn new(body: &'a Body) -> Option<Figure<'a>> {
        let bind = skin::bind_frames(body);
        let limbs = ik::limbs(body);
        let holds: Vec<usize> = body.weights.iter().map(|w| w.iter().max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |w| w.0 as usize)).collect();
        let pick = |f: &dyn Fn(usize) -> bool| -> Vec<u32> {
            let of: Vec<bool> = (0..body.joints.len()).map(f).collect();
            (0..holds.len()).filter(|v| of.get(holds[*v]).copied().unwrap_or(false)).map(|v| v as u32).collect()
        };
        let legs: Vec<Limb> = limbs.iter().filter(|l| l.leg).copied().collect();
        let head = ik::head_joint(&body.joints);
        let mut hands = Vec::new();
        for arm in limbs.iter().filter(|l| !l.leg) {
            let first = |words: &[&str]| {
                (0..body.joints.len())
                    .filter(|j| *j != arm.c && below(body, *j, arm.c) && words.iter().any(|w| body.joints[*j].name.to_lowercase().contains(w)))
                    .min_by(|a, b| length(sub(bind.pos[*a], bind.pos[arm.c])).total_cmp(&length(sub(bind.pos[*b], bind.pos[arm.c]))))
            };
            let (index, little) = (first(&["index"])?, first(&["pinky", "little"])?);
            let middle = first(&["middle"])?;
            let side = if arm.side == Side::Left { 1.0 } else { -1.0 };
            let thumb = first(&["thumb"]).and_then(|base| {
                let far = |j: &usize| length(sub(bind.pos[*j], bind.pos[base]));
                let tip = (0..body.joints.len()).filter(|j| *j != base && below(body, *j, base)).max_by(|a, b| far(a).total_cmp(&far(b)))?;
                Some((base, tip))
            });
            let wrist = bind.pos[arm.c];
            let finger = |words: &[&str], least: f32| {
                let mut chain: Vec<usize> = (0..body.joints.len())
                    .filter(|j| {
                        let name = body.joints[*j].name.to_lowercase();
                        below(body, *j, arm.c) && !name.contains("metacarpal") && words.iter().any(|w| name.contains(w)) && length(sub(bind.pos[*j], wrist)) >= least
                    })
                    .collect();
                chain.sort_by(|a, b| length(sub(bind.pos[*a], wrist)).total_cmp(&length(sub(bind.pos[*b], wrist))));
                chain
            };
            let long = finger(&["middle"], 1.0);
            let least = long.first().map_or(0.0, |j| KNUCKLES * length(sub(bind.pos[*j], wrist)));
            let others: Vec<Vec<usize>> = std::iter::once(long).chain([&["index"][..], &["ring"], &["pinky", "little"]].map(|w| finger(w, least))).filter(|c| c.len() > 1).collect();
            let along = sub(bind.pos[middle], wrist);
            let fingers = normalize(along);
            let palm = normalize(scale(cross(fingers, sub(bind.pos[index], bind.pos[little])), side));
            let middle = 0.62 * length(along);
            let centre = add(wrist, scale(fingers, middle));
            let (mut front, mut back) = (0.0f32, 0.0f32);
            let own = pick(&|j| below(body, j, arm.c));
            for v in &own {
                let d = sub(body.positions[*v as usize], centre);
                let out = dot(d, palm);
                if length(sub(d, scale(palm, out))) < PATCH_MM {
                    front = front.max(out);
                    back = back.max(-out);
                }
            }
            hands.push(Hand { arm: *arm, side, fingers, palm, middle, knuckle: sub(bind.pos[index], wrist), front, back, thumb, others, skin: own, arm_skin: pick(&|j| below(body, j, arm.a)) });
        }
        let arms: Vec<usize> = hands.iter().map(|h| h.arm.a).collect();
        let trunk = pick(&|j| !arms.iter().any(|a| below(body, j, *a)) && !head.is_some_and(|h| below(body, j, h)));
        let skull = pick(&|j| head.is_some_and(|h| below(body, j, h)));
        let limb = legs.iter().map(|l| pick(&|j| below(body, j, l.a) && !below(body, j, l.c))).collect();
        Some(Figure { body, bind, hands, legs, head, trunk, skull, limb, arms: Arms::new(body) })
    }

    fn hand(&self, side: f32) -> Option<&Hand> {
        self.hands.iter().find(|h| h.side == side)
    }

    fn at(&self, pose: &Pose) -> Vec<V3> {
        skin::frames(&self.body.joints, Some(pose)).pos
    }

    fn skin(&self, pose: &Pose, of: &[u32]) -> Vec<V3> {
        skin::posed_subset(self.body, pose, of)
    }

    /// How far the surface reaches from `c` the way `n` points, looking at the points close to that line.
    fn reach(&self, points: &[V3], c: V3, n: V3) -> Option<f32> {
        let near = points.iter().filter_map(|p| {
            let d = sub(*p, c);
            let out = dot(d, n);
            (length(sub(d, scale(n, out))) < PATCH_MM).then_some(out)
        });
        near.max_by(f32::total_cmp)
    }

    /// Turns a joint, as far as it goes.
    fn turn(&self, pose: &mut Pose, joint: usize, by: Q, hold: &Hold) {
        ik::turn_world(self.body, pose, joint, by);
        let name = &self.body.joints[joint].name;
        if let Some(q) = pose.get(name).copied() {
            pose.insert(name.clone(), hold(name, q));
        }
    }

    /// Turns a hand toward the facing wanted and returns the one it takes: the forearm turns the palm over as far as
    /// it goes, then the wrist bends within its range. Never more, whatever was wanted.
    fn face(&self, pose: &mut Pose, h: &Hand, want: &Facing, ease: f32, hold: &Hold) -> Facing {
        let wrist = h.arm.c;
        let roller = self.body.joints[wrist].parent.map_or(h.arm.b, |p| p as usize);
        pose.remove(&self.body.joints[wrist].name);
        let stands = |pose: &Pose| {
            let f = skin::frames(&self.body.joints, Some(pose));
            let turned = qmul(f.rot[wrist], qconj(self.bind.rot[wrist]));
            (f.rot[wrist], normalize(sub(f.pos[wrist], f.pos[h.arm.b])), qrot(turned, h.palm))
        };
        let (_, along, palm) = stands(pose);
        let toward = sub(want.palm, scale(along, dot(want.palm, along)));
        let toward = if length(toward) > 0.3 {
            normalize(toward)
        } else {
            scale(flat(want.fingers, along), if dot(want.palm, along) > 0.0 { -1.0 } else { 1.0 })
        };
        let from = flat(palm, along);
        let angle = dot(cross(from, toward), along).atan2(dot(from, toward));
        self.turn(pose, roller, qaxis(along, angle), hold);
        let (now, along, palm) = stands(pose);
        let straight = Facing { fingers: along, palm: flat(palm, along) };
        let side = h.thumb(&straight);
        let limit = [WRIST[0] * ease, WRIST[1] * ease, WRIST[2] * ease * ease * ease, WRIST[3] * ease * ease * ease].map(f32::to_radians);
        let bend = dot(want.fingers, straight.palm).atan2(dot(want.fingers, along)).clamp(-limit[1], limit[0]);
        let lean = dot(want.fingers, side).clamp(-1.0, 1.0).asin().clamp(-limit[3], limit[2]);
        let bent = add(scale(along, bend.cos()), scale(straight.palm, bend.sin()));
        let got = Facing {
            fingers: normalize(add(scale(bent, lean.cos()), scale(side, lean.sin()))),
            palm: normalize(sub(scale(straight.palm, bend.cos()), scale(along, bend.sin()))),
        };
        let turn = qmul(qmul(h.turned(got.fingers, got.palm), self.bind.rot[wrist]), qconj(now));
        ik::turn_world(self.body, pose, wrist, turn);
        got
    }

    /// Closes the fingers as they lie at rest. Spread, as a body is modelled, each would dent what it lies on alone,
    /// and a garment would slip between them.
    fn close(&self, pose: &mut Pose, h: &Hand, lies: bool) {
        let f = skin::frames(&self.body.joints, Some(pose));
        let palm = qrot(qmul(f.rot[h.arm.c], qconj(self.bind.rot[h.arm.c])), h.palm);
        let way = |base: usize, next: usize| flat(sub(f.pos[next], f.pos[base]), palm);
        let Some(middle) = h.others.first().map(|m| way(m[0], m[1])) else { return };
        let off = |w: V3| dot(cross(w, middle), palm).atan2(dot(w, middle));
        let most = ASIDE.to_radians();
        for finger in &h.others {
            let by = (CLOSED * off(way(finger[0], finger[1]))).clamp(-most, most);
            ik::turn_world(self.body, pose, finger[0], qaxis(palm, by));
            for (pair, curled) in finger.windows(2).zip(CURLED).filter(|_| lies) {
                let at = self.at(pose);
                let now = normalize(sub(at[pair[1]], at[pair[0]]));
                if dot(now, palm) > curled {
                    let laid = add(scale(flat(now, palm), (1.0 - curled * curled).sqrt()), scale(palm, curled));
                    ik::turn_world(self.body, pose, pair[0], qarc(now, laid));
                }
            }
        }
        if let Some((base, tip)) = h.thumb {
            let by = off(way(base, tip));
            let past = (by.abs() - THUMB.to_radians()).clamp(0.0, most);
            ik::turn_world(self.body, pose, base, qaxis(palm, past.copysign(by)));
        }
    }

    /// Lays the thumb beside the palm: as it hangs it points out of it, and would prop the hand up.
    fn tuck(&self, pose: &mut Pose, h: &Hand, most: f32) {
        if most < FIST {
            self.close(pose, h, most > 0.0);
        }
        let Some((base, tip)) = h.thumb else { return };
        let f = skin::frames(&self.body.joints, Some(pose));
        let palm = qrot(qmul(f.rot[h.arm.c], qconj(self.bind.rot[h.arm.c])), h.palm);
        let now = sub(f.pos[tip], f.pos[base]);
        let out = dot(normalize(now), palm);
        if out > most {
            let beside = normalize(add(scale(flat(now, palm), (1.0 - most * most).sqrt()), scale(palm, most)));
            ik::turn_world(self.body, pose, base, qarc(now, beside));
        }
    }

    /// Puts a part of the hand at `c`, the elbow the way given from the shoulder, and the hand facing as near to what
    /// is wanted as the forearm and the wrist let it.
    #[allow(clippy::too_many_arguments)]
    fn put(&self, pose: &mut Pose, h: &Hand, c: V3, part: Part, want: &Facing, elbow: V3, open: f32, hold: &Hold) -> Facing {
        let mut got = *want;
        for _ in 0..SETTLES {
            let wrist = sub(c, h.arm_to(part, &got));
            let way = self.opened(pose, h, wrist, elbow, open);
            let pole = add(self.at(pose)[h.arm.a], scale(way, 400.0));
            ik::two_bone(self.body, pose, &h.arm, wrist, Some(pole));
            got = self.face(pose, h, want, AT_EASE, hold);
        }
        got
    }

    /// How far the elbow is bent, in degrees.
    fn folded(&self, pose: &Pose, h: &Hand) -> f32 {
        let at = self.at(pose);
        let (upper, lower) = (sub(at[h.arm.b], at[h.arm.a]), sub(at[h.arm.c], at[h.arm.b]));
        dot(normalize(upper), normalize(lower)).clamp(-1.0, 1.0).acos().to_degrees()
    }

    /// Opens the knee of the leg in front until that leg is clear of the one behind it.
    fn uncross(&self, pose: &mut Pose, left: bool) -> Option<()> {
        let leg = self.legs.iter().find(|l| (l.side == Side::Left) == left)?;
        let parts = contact::parts(self.body, leg.b, leg.a);
        let scene = contact::Scene::new(self.body, pose, &parts);
        let at = self.at(pose);
        let hinge = normalize(cross(sub(at[leg.c], at[leg.b]), sub(at[leg.b], at[leg.a])));
        let start = pose.clone();
        for step in 0..=KNEE_STEPS {
            *pose = start.clone();
            ik::turn_world(self.body, pose, leg.b, qaxis(hinge, (step as f32 * KNEE_STEP).to_radians()));
            let most = scene.wants(pose, ffb_body::room::ARMS_MM).iter().map(|w| w.2).fold(0.0, f32::max);
            if most < CLEAR_MM {
                return Some(());
            }
        }
        *pose = start;
        None
    }

    /// An elbow's way from the shoulder, turned outwards about the line to where the wrist goes.
    fn opened(&self, pose: &Pose, h: &Hand, wrist: V3, elbow: V3, degrees: f32) -> V3 {
        let line = normalize(sub(wrist, self.at(pose)[h.arm.a]));
        let way = flat(elbow, line);
        let outwards = if cross(line, way)[0] * h.side >= 0.0 { 1.0 } else { -1.0 };
        qrot(qaxis(line, outwards * degrees.to_radians()), way)
    }

    /// Lays a part of the hand at `c`, on a surface that faces `n`, and lifts it off and opens the elbow as little as
    /// clears the arm of the body and, with `across`, of the other arm. Returns how that went.
    #[allow(clippy::too_many_arguments)]
    fn lay(&self, pose: &mut Pose, h: &Hand, c: V3, n: V3, part: Part, across: bool, want: &Facing, elbow: V3, hold: &Hold) -> Laid {
        let around = self.arms.around(self.body, pose, h.arm.c, across);
        self.tuck(pose, h, match part {
            Part::Palm => BESIDE,
            Part::Back => 0.0,
            Part::Knuckle => FIST,
        });
        let mut best: Option<(f32, Laid, Pose)> = None;
        let mut taken = 0.0;
        let odd = |(lift, open): &(f32, f32)| open.abs() * ODD + lift;
        let mut ways: Vec<(f32, f32)> = LIFTS.iter().flat_map(|lift| OPENS.iter().map(|open| (*lift, *open))).collect();
        ways.sort_by(|a, b| odd(a).total_cmp(&odd(b)));
        for (lift, open) in ways {
            let mut next = pose.clone();
            let got = self.put(&mut next, h, add(c, scale(n, lift)), part, want, elbow, open, hold);
            let (most, all) = around.lack(&next);
            let tilt = dot(got.palm, want.palm).clamp(-1.0, 1.0).acos().to_degrees();
            let folded = (self.folded(&next, h) - FOLDED).max(0.0);
            let worth = all + 8.0 * (tilt - TILT).max(0.0) + 20.0 * folded + odd(&(lift, open));
            if best.as_ref().is_none_or(|(w, _, _)| worth < *w) {
                best = Some((worth, Laid { lift, lack: most, odd: odd(&(lift, open)) }, next));
                taken = open;
            }
            if most < CLEAR_MM && tilt < TILT && folded <= 0.0 {
                break;
            }
        }
        let Some((_, mut laid, mut stands)) = best else { return Laid::default() };
        for _ in 0..SETTLES {
            let spare = around.spare(&stands, &h.skin);
            if part == Part::Knuckle || spare < CLEAR_MM {
                break;
            }
            let mut next = pose.clone();
            self.put(&mut next, h, add(c, scale(n, laid.lift - spare)), part, want, elbow, taken, hold);
            if around.lack(&next).0 >= laid.lack.max(CLEAR_MM) + 0.1 {
                break;
            }
            laid.lift -= spare;
            stands = next;
        }
        if part == Part::Palm {
            self.grip(&mut stands, h, &around);
        }
        *pose = stands;
        laid
    }

    /// Bends each finger over what the palm lies on until it touches, or as far as a hand at rest goes.
    fn grip(&self, pose: &mut Pose, h: &Hand, around: &Around) {
        let f = skin::frames(&self.body.joints, Some(pose));
        let palm = qrot(qmul(f.rot[h.arm.c], qconj(self.bind.rot[h.arm.c])), h.palm);
        for finger in &h.others {
            let of: Vec<u32> = h.skin.iter().copied().filter(|v| self.body.weights[*v as usize].iter().any(|(j, w)| *w > 0.5 && below(self.body, *j as usize, finger[0]))).collect();
            let axis = normalize(cross(sub(f.pos[finger[1]], f.pos[finger[0]]), palm));
            for _ in 0..GRIPS {
                let mut next = pose.clone();
                for (joint, most) in finger.iter().zip(GRIP) {
                    ik::turn_world(self.body, &mut next, *joint, qaxis(axis, (most / GRIPS as f32).to_radians()));
                }
                if around.spare(&next, &of) < 0.0 {
                    break;
                }
                *pose = next;
            }
        }
    }

    /// The hand flat on the thigh of its own side, `share` of the way to the knee.
    fn on_thigh(&self, pose: &mut Pose, side: f32, share: f32, hold: &Hold) -> Option<()> {
        let h = self.hand(side)?;
        let (leg, of) = self.legs.iter().zip(&self.limb).find(|(l, _)| (l.side == Side::Left) == (side > 0.0))?;
        let at = self.at(pose);
        let (hip, knee) = (at[leg.a], at[leg.b]);
        let along = normalize(sub(knee, hip));
        let n = flat(UP, along);
        let mut c = lerp(hip, knee, share);
        let (f, wrist) = (Facing { fingers: h.fingers, palm: h.palm }, self.bind.pos[h.arm.c]);
        let wide = h.skin.iter().map(|v| dot(sub(self.body.positions[*v as usize], wrist), h.thumb(&f))).fold(0.0, f32::max);
        c[0] = side * (c[0] * side).max(1.35 * wide + LAID_MM);
        let out = self.reach(&self.skin(pose, of), c, n)?;
        let want = Facing { fingers: flat(along, n), palm: scale(n, -1.0) };
        self.lay(pose, h, add(c, scale(n, out + LAID_MM)), n, Part::Palm, true, &want, [0.55 * side, -1.0, -0.45], hold);
        Some(())
    }

    /// Both hands propped on the floor behind the seat.
    fn on_floor(&self, pose: &mut Pose, side: f32, hold: &Hold) -> Option<()> {
        let h = self.hand(side)?;
        let at = self.at(pose);
        let floor = self.skin(pose, &self.trunk).iter().map(|p| p[1]).min_by(f32::total_cmp)?;
        let want = Facing { fingers: normalize([0.7 * side, 0.0, -0.7]), palm: [0.0, -1.0, 0.0] };
        let mut c = [at[h.arm.a][0] + 80.0 * side, floor, at[h.arm.a][2] - 190.0];
        let start = pose.clone();
        for _ in 0..SETTLES {
            *pose = start.clone();
            self.lay(pose, h, c, UP, Part::Palm, false, &want, [0.3 * side, -0.2, -1.0], hold);
            let low = self.skin(pose, &h.skin).iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
            c[1] += floor - low;
        }
        Some(())
    }

    /// One hand on the other at the middle of the body, `way` in front of it (1) or behind it (-1).
    fn together(&self, pose: &mut Pose, first: f32, way: f32, down: f32, hold: &Hold) -> Option<()> {
        let (under, over) = (self.hand(first)?, self.hand(-first)?);
        let at = self.at(pose);
        let hip = scale(add(at[self.legs.first()?.a], at[self.legs.get(1)?.a]), 0.5);
        let c = [hip[0], hip[1] + down, hip[2]];
        let n = [0.0, 0.0, way];
        let skin = self.skin(pose, &self.trunk);
        let out = [-60.0, 0.0, 60.0].iter().filter_map(|x| self.reach(&skin, add(c, [*x, 0.0, 0.0]), n)).max_by(f32::total_cmp)?;
        let back = way < 0.0;
        let (slope, elbow) = if back { (-0.9, [0.45, -0.6, -0.9]) } else { (-0.75, [0.9, -0.8, -0.1]) };
        let mut far = out + LAID_MM;
        let low = |h: &Hand| {
            let (s, e, w) = (at[h.arm.a], at[h.arm.b], at[h.arm.c]);
            let reach = if back { EASY_BEHIND } else { EASY } * (length(sub(e, s)) + length(sub(w, e)));
            let over = sub(add(c, scale(n, far + h.front + h.back)), s);
            s[1] - (reach * reach - over[2] * over[2] - s[0] * s[0] * 0.25).max(0.0).sqrt()
        };
        let c = [c[0], c[1].max(low(under).max(low(over)) - 0.5 * under.middle), c[2]];
        for h in [under, over] {
            let want = Facing { fingers: normalize([-h.side, slope, 0.0]), palm: if back { n } else { scale(n, -1.0) } };
            let part = if back { Part::Back } else { Part::Palm };
            let on = add(add(c, [12.0 * h.side, if h.side == first { 0.0 } else { OVER_MM * way }, 0.0]), scale(n, far));
            let lifted = self.lay(pose, h, on, n, part, h.side != first, &want, [elbow[0] * h.side, elbow[1], elbow[2]], hold);
            far += lifted.lift + h.front + h.back + SKIN_MM;
        }
        Some(())
    }

    /// One forearm laid across the chest and the other on top of it.
    fn crossed(&self, pose: &mut Pose, first: f32, hold: &Hold) -> Option<()> {
        let (under, over) = (self.hand(first)?, self.hand(-first)?);
        let at = self.at(pose);
        let hip = scale(add(at[self.legs.first()?.a], at[self.legs.get(1)?.a]), 0.5);
        for (h, level) in [(under, CROSSED[0]), (over, CROSSED[1])] {
            let mut skin = self.skin(pose, &self.trunk);
            if h.side != first {
                skin.extend(self.skin(pose, &under.arm_skin));
            }
            let start = pose.clone();
            let mut best: Option<(f32, Pose)> = None;
            for across in ACROSS {
                let c = [-across * at[h.arm.a][0], lerp(hip, at[h.arm.a], level)[1], hip[2]];
                let n = normalize([-across * h.side, 0.0, 1.0]);
                let out = self.reach(&skin, c, n)?;
                let want = Facing { fingers: flat([-h.side, 0.1, 0.0], n), palm: scale(n, -1.0) };
                let mut next = start.clone();
                let laid = self.lay(&mut next, h, add(c, scale(n, out + LAID_MM)), n, Part::Palm, h.side != first, &want, [1.0 * h.side, -0.8, 0.25], hold);
                let worth = if laid.lack < CLEAR_MM { laid.odd } else { NEVER + laid.lack };
                if best.as_ref().is_none_or(|(w, _)| worth < w - CLEAR_MM) {
                    best = Some((worth, next));
                }
                if worth <= EVERYDAY {
                    break;
                }
            }
            *pose = best?.1;
        }
        Some(())
    }

    /// A loose fist under the chin, the other arm laid across the waist below it.
    fn at_chin(&self, pose: &mut Pose, side: f32, hold: &Hold) -> Option<()> {
        let (h, other) = (self.hand(side)?, self.hand(-side)?);
        let head = self.at(pose)[self.head?];
        let chin = self.skin(pose, &self.skull).into_iter().filter(|p| (p[0] - head[0]).abs() < 15.0).max_by(|a, b| (0.9 * a[2] - a[1]).total_cmp(&(0.9 * b[2] - b[1])))?;
        let want = Facing { fingers: normalize([-0.5 * side, 0.8, 0.15]), palm: normalize([-0.5 * side, -0.1, -0.85]) };
        self.lay(pose, h, add(chin, [0.0, -24.0, 12.0]), normalize([0.0, -0.3, 1.0]), Part::Knuckle, false, &want, [-0.3 * side, -1.0, 0.35], hold);
        let at = self.at(pose);
        let hip = scale(add(at[self.legs.first()?.a], at[self.legs.get(1)?.a]), 0.5);
        let level = lerp(hip, at[other.arm.a], WAIST);
        let c = [0.1 * at[h.arm.a][0], level[1], hip[2]];
        let n = normalize([0.1 * side, 0.0, 1.0]);
        let out = self.reach(&self.skin(pose, &self.trunk), c, n)?;
        let want = Facing { fingers: flat([side, 0.12, 0.0], n), palm: scale(n, -1.0) };
        self.lay(pose, other, add(c, scale(n, out + LAID_MM)), n, Part::Palm, true, &want, [-side, -0.9, 0.1], hold);
        Some(())
    }
}

/// Finishes the hands of a stance on `body`, whose pose the stance already is. `only` says which arms are still as
/// the stance put them: one that a person moved stays where it is. Returns the sides whose hand was placed: those arms
/// are clear of the body, but for an upper arm that rests against a broad chest.
pub fn finish(body: &Body, pose: &mut Pose, stance: &str, mirrored: bool, only: &dyn Fn(Side) -> bool, hold: &Hold) -> Vec<Side> {
    if !["seated_chair", "seated_cross_legged", "seated_floor", "kneeling_one_knee", "hands_clasped_front", "hands_behind_back", "thinking", "arms_crossed"].contains(&stance) {
        return Vec::new();
    }
    let Some(f) = Figure::new(body) else { return Vec::new() };
    let m = if mirrored { -1.0 } else { 1.0 };
    let free = |s: f32| only(if s > 0.0 { Side::Left } else { Side::Right });
    let both = free(1.0) && free(-1.0);
    let of = |s: f32| if s > 0.0 { Side::Left } else { Side::Right };
    let side = |p: &mut Pose, go: &dyn Fn(&mut Pose, f32) -> Option<()>| [1.0, -1.0].into_iter().filter(|s| free(*s) && go(p, *s).is_some()).map(of).collect::<Vec<Side>>();
    let pair = |done: Option<()>| if done.is_some() { vec![Side::Left, Side::Right] } else { Vec::new() };
    match stance {
        "seated_chair" => side(pose, &|p, s| f.on_thigh(p, s, 0.62, hold)),
        "seated_cross_legged" => {
            f.uncross(pose, !mirrored);
            side(pose, &|p, s| f.on_thigh(p, s, 0.78, hold))
        }
        "seated_floor" => side(pose, &|p, s| f.on_floor(p, s, hold)),
        "kneeling_one_knee" if free(m) && f.on_thigh(pose, m, 0.75, hold).is_some() => vec![of(m)],
        "hands_clasped_front" if both => pair(f.together(pose, -m, 1.0, -30.0, hold)),
        "hands_behind_back" if both => pair(f.together(pose, -m, -1.0, 40.0, hold)),
        "thinking" if both => pair(f.at_chin(pose, -m, hold)),
        "arms_crossed" if both => pair(f.crossed(pose, -m, hold)),
        _ => Vec::new(),
    }
}

/// Brings back every hand that is bent further on its forearm than a wrist goes, whatever posed it.
pub fn keep_wrists(body: &Body, pose: &mut Pose, hold: &Hold) {
    let past = |b: &[f32; 2]| b[0] > WRIST[0] || b[0] < -WRIST[1] || b[1] > WRIST[2] || b[1] < -WRIST[3];
    let bent: Vec<Side> = bends(body, pose).into_iter().filter(|(_, b)| past(b)).map(|(s, _)| s).collect();
    if bent.is_empty() {
        return;
    }
    let Some(f) = Figure::new(body) else { return };
    for h in f.hands.iter().filter(|h| bent.contains(&h.arm.side)) {
        let turned = qmul(skin::frames(&body.joints, Some(pose)).rot[h.arm.c], qconj(f.bind.rot[h.arm.c]));
        let now = Facing { fingers: qrot(turned, h.fingers), palm: qrot(turned, h.palm) };
        f.face(pose, h, &now, 1.0, hold);
    }
}

/// How each hand of a posed body bends on its forearm, in degrees: toward the palm, and toward the thumb. Empty for
/// a rig whose fingers are not known.
pub fn bends(body: &Body, pose: &Pose) -> Vec<(Side, [f32; 2])> {
    let Some(f) = Figure::new(body) else { return Vec::new() };
    let now = skin::frames(&body.joints, Some(pose));
    f.hands
        .iter()
        .map(|h| {
            let turned = qmul(now.rot[h.arm.c], qconj(f.bind.rot[h.arm.c]));
            let hand = Facing { fingers: qrot(turned, h.fingers), palm: qrot(turned, h.palm) };
            let along = normalize(sub(now.pos[h.arm.c], now.pos[h.arm.b]));
            let bend = (-dot(along, hand.palm)).atan2(dot(along, hand.fingers));
            let lean = -dot(along, h.thumb(&hand)).clamp(-1.0, 1.0).asin();
            (h.arm.side, [bend.to_degrees(), lean.to_degrees()])
        })
        .collect()
}
