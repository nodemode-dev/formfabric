//! Rings of skin around a body region, for tight garments: a leg, an arm or the torso sliced across its own
//! axis, each slice's skin taken as the convex ring a tape would follow, offset outward by the fabric's
//! clearance, and that offset bounded where another body surface is near (inner thighs, an arm against the
//! torso), so a tube cut from one region never reaches into its neighbour.

use crate::math::*;
use crate::measure::{self, centroid, hull_points, polygon_area, Side, Slicer};
use crate::{ik, skin, Body};

pub const REGIONS: [&str; 5] = ["leg_left", "leg_right", "arm_left", "arm_right", "torso"];

/// Within this gap to another body surface (beyond twice the clearance) a ring point counts as in contact and
/// its offset is bounded to half the gap.
const CONTACT_GAP: f32 = 2.0;
/// A limb bent more than this at the knee or elbow is refused: the ring planes would cross inside it.
const MAX_BEND_DEG: f32 = 60.0;
/// Half the length over which the slicing direction turns from one bone to the next at a joint.
const BLEND: f32 = 50.0;
const SEARCH_STEP: f32 = 6.0;

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub drop: f32,
    pub length: Option<f32>,
    pub clearance: f32,
    /// Extra offset for the placed points only (the solver's collision offset), so a cut starts outside it;
    /// girths are measured on the shell at the clearance.
    pub standoff: f32,
    pub spacing: f32,
    pub columns: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options { drop: 20.0, length: None, clearance: 0.3, standoff: 0.0, spacing: 20.0, columns: 48 }
    }
}

/// The region's axis: a path through its joints (hip, knee, ankle; shoulder, elbow, wrist; or a vertical
/// line for the torso), the world direction of the seam, and the tube's extent along the path.
#[derive(Debug, Clone)]
pub struct Axis {
    pub path: Vec<V3>,
    pub seam: V3,
    pub from: f32,
    pub to: f32,
}

impl Axis {
    fn new(path: Vec<V3>, seam: V3) -> Axis {
        Axis { path, seam, from: 0.0, to: 0.0 }
    }

    pub fn length(&self) -> f32 {
        self.path.windows(2).map(|w| length(sub(w[1], w[0]))).sum()
    }

    fn first_direction(&self) -> V3 {
        normalize(sub(self.path[1], self.path[0]))
    }

    /// The slicing frame `t` along the path: on the path, facing along it, turning smoothly from one bone's
    /// direction to the next within `BLEND` of each inner joint. Beyond the ends the path continues straight.
    pub fn frame(&self, t: f32) -> Frame {
        let dirs: Vec<V3> = self.path.windows(2).map(|w| normalize(sub(w[1], w[0]))).collect();
        let lens: Vec<f32> = self.path.windows(2).map(|w| length(sub(w[1], w[0]))).collect();
        let mut at = 0.0;
        let mut i = 0;
        while i + 1 < lens.len() && t > at + lens[i] {
            at += lens[i];
            i += 1;
        }
        let point = add(self.path[i], scale(dirs[i], t - at));
        let mut dir = dirs[i];
        if i + 1 < dirs.len() && t > at + lens[i] - BLEND {
            let w = smoothstep(((t - (at + lens[i] - BLEND)) / (2.0 * BLEND)).clamp(0.0, 1.0));
            dir = normalize(lerp(dirs[i], dirs[i + 1], w));
        } else if i > 0 && t < at + BLEND {
            let w = smoothstep(((t - (at - BLEND)) / (2.0 * BLEND)).clamp(0.0, 1.0));
            dir = normalize(lerp(dirs[i - 1], dirs[i], w));
        }
        Frame::new(point, dir, self.seam)
    }
}

/// A slicing frame: `a` on the axis, `u` along it, `e2` toward the seam, `e1` completing it.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub a: V3,
    pub u: V3,
    pub e1: V3,
    pub e2: V3,
}

impl Frame {
    fn new(a: V3, u: V3, seam: V3) -> Frame {
        let u = normalize(u);
        let mut e2 = sub(seam, scale(u, dot(seam, u)));
        if length(e2) < 1.0e-3 {
            e2 = if u[2].abs() < 0.9 { [0.0, 0.0, -1.0] } else { [0.0, -1.0, 0.0] };
            e2 = sub(e2, scale(u, dot(e2, u)));
        }
        let e2 = normalize(e2);
        let e1 = cross(u, e2);
        Frame { a, u, e1, e2 }
    }

    fn local(&self, p: V3) -> V3 {
        let d = sub(p, self.a);
        [dot(d, self.e1), dot(d, self.u), dot(d, self.e2)]
    }

    fn world(&self, x: f32, t: f32, z: f32) -> V3 {
        add(add(add(self.a, scale(self.e1, x)), scale(self.u, t)), scale(self.e2, z))
    }
}

/// One ring: its place along the axis, the skin and the (bounded) shell at `columns` points from the seam
/// around, the girths, and how many points were bounded by a nearby surface.
#[derive(Debug, Clone)]
pub struct Ring {
    pub at: f32,
    pub skin: Vec<V3>,
    pub shell: Vec<V3>,
    pub placed: Vec<V3>,
    pub skin_girth: f32,
    pub shell_girth: f32,
    pub bounded_girth: f32,
    pub bounded_length: f32,
    pub contact: u32,
}

#[derive(Debug, Clone)]
pub struct Tube {
    pub region: String,
    pub axis: Axis,
    pub rings: Vec<Ring>,
}

fn inside(poly: &[[f32; 2]], p: [f32; 2]) -> bool {
    let mut odd = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + n - 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            odd = !odd;
        }
    }
    odd
}

fn seg_dist(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dz * dz;
    let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0) } else { 0.0 };
    ((p[0] - a[0] - t * dx).powi(2) + (p[1] - a[1] - t * dz).powi(2)).sqrt()
}

fn perimeter(pts: &[[f32; 2]]) -> f32 {
    (0..pts.len()).map(|i| {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
    }).sum()
}

/// A slice's own loop, the other loops of the slice, and the own loop's area against the slice's largest.
type Picked = (Vec<[f32; 2]>, Vec<Vec<[f32; 2]>>, f32);

/// The slice's loop around `track` (the smallest loop holding it, else the nearest within reach) and the
/// other loops of the slice.
fn pick(slicer: &Slicer, t: f32, track: [f32; 2], reach: f32) -> Option<Picked> {
    let loops = slicer.loops(t);
    let largest = loops.iter().map(|l| l.area).fold(0.0f32, f32::max);
    let held = loops.iter().enumerate().filter(|(_, l)| inside(&l.pts, track)).min_by(|a, b| a.1.area.total_cmp(&b.1.area)).map(|(i, _)| i);
    let chosen = held.or_else(|| {
        loops
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let c = centroid(&l.pts);
                (i, ((c[0] - track[0]).powi(2) + (c[1] - track[1]).powi(2)).sqrt())
            })
            .filter(|(_, d)| *d < reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    })?;
    let share = if largest > 0.0 { loops[chosen].area / largest } else { 1.0 };
    let mut rest = loops;
    let own = rest.remove(chosen).pts;
    Some((own, rest.into_iter().map(|l| l.pts).collect(), share))
}

/// `columns` points around a convex counter-clockwise ring, by arc length, starting where the ray from its
/// centroid toward +z (the seam side) leaves it.
fn resample(hull: &[[f32; 2]], columns: usize) -> Vec<[f32; 2]> {
    let n = hull.len();
    let c = centroid(hull);
    let mut start = (0usize, 0.0f32);
    let mut best = f32::MIN;
    for i in 0..n {
        let (a, b) = (hull[i], hull[(i + 1) % n]);
        let (da, db) = (a[0] - c[0], b[0] - c[0]);
        if (da <= 0.0 && db >= 0.0) || (da >= 0.0 && db <= 0.0) {
            let s = if (db - da).abs() > 1.0e-9 { -da / (db - da) } else { 0.0 };
            let z = a[1] + (b[1] - a[1]) * s;
            if z - c[1] > best {
                best = z - c[1];
                start = (i, s);
            }
        }
    }
    let mut pts = Vec::with_capacity(n + 1);
    let (i0, s0) = start;
    let (a, b) = (hull[i0], hull[(i0 + 1) % n]);
    pts.push([a[0] + (b[0] - a[0]) * s0, a[1] + (b[1] - a[1]) * s0]);
    for k in 1..=n {
        pts.push(hull[(i0 + k) % n]);
    }
    pts.push(pts[0]);
    let mut cum = vec![0.0f32; pts.len()];
    for k in 1..pts.len() {
        cum[k] = cum[k - 1] + ((pts[k][0] - pts[k - 1][0]).powi(2) + (pts[k][1] - pts[k - 1][1]).powi(2)).sqrt();
    }
    let total = *cum.last().unwrap_or(&0.0);
    let mut out = Vec::with_capacity(columns);
    let mut k = 1;
    for j in 0..columns {
        let target = total * j as f32 / columns as f32;
        while k < pts.len() - 1 && cum[k] < target {
            k += 1;
        }
        let span = (cum[k] - cum[k - 1]).max(1.0e-9);
        let w = ((target - cum[k - 1]) / span).clamp(0.0, 1.0);
        out.push([pts[k - 1][0] + (pts[k][0] - pts[k - 1][0]) * w, pts[k - 1][1] + (pts[k][1] - pts[k - 1][1]) * w]);
    }
    out
}

fn ring(frame: &Frame, at: f32, own: &[[f32; 2]], others: &[Vec<[f32; 2]>], o: &Options) -> Option<Ring> {
    let mut hull = hull_points(own);
    if hull.len() < 3 {
        return None;
    }
    if polygon_area(&hull) < 0.0 {
        hull.reverse();
    }
    let m = o.columns.max(8);
    let pts = resample(&hull, m);
    let mut shell = Vec::with_capacity(m);
    let mut placed = Vec::with_capacity(m);
    let mut free = Vec::with_capacity(m);
    let mut contact = 0u32;
    let mut bounded_length = 0.0f32;
    let step = perimeter(&hull) / m as f32;
    for j in 0..m {
        let (prev, next) = (pts[(j + m - 1) % m], pts[(j + 1) % m]);
        let tan = [next[0] - prev[0], next[1] - prev[1]];
        let len = (tan[0] * tan[0] + tan[1] * tan[1]).sqrt().max(1.0e-9);
        let n = [tan[1] / len, -tan[0] / len];
        let gap = others.iter().flat_map(|l| (0..l.len()).map(move |i| (l[i], l[(i + 1) % l.len()]))).map(|(a, b)| seg_dist(pts[j], a, b)).fold(f32::MAX, f32::min);
        let mut off = o.clearance;
        let mut out = o.clearance + o.standoff;
        if gap < 2.0 * o.clearance + CONTACT_GAP {
            off = off.min(0.5 * gap).max(0.0);
            contact += 1;
            bounded_length += step;
        }
        if gap < 2.0 * out {
            out = (0.5 * gap).max(off);
        }
        shell.push([pts[j][0] + n[0] * off, pts[j][1] + n[1] * off]);
        placed.push([pts[j][0] + n[0] * out, pts[j][1] + n[1] * out]);
        free.push([pts[j][0] + n[0] * o.clearance, pts[j][1] + n[1] * o.clearance]);
    }
    let to3 = |p: &[f32; 2]| frame.world(p[0], 0.0, p[1]);
    Some(Ring {
        at,
        skin: pts.iter().map(to3).collect(),
        shell: shell.iter().map(to3).collect(),
        placed: placed.iter().map(to3).collect(),
        skin_girth: perimeter(&pts),
        shell_girth: perimeter(&free),
        bounded_girth: perimeter(&shell),
        bounded_length,
        contact,
    })
}

fn joint_positions(body: &Body) -> Vec<V3> {
    skin::frames(&body.joints, Some(&body.pose)).pos.into_iter().map(|p| add(p, body.pose_offset)).collect()
}

fn bend_deg(a: V3, b: V3, c: V3) -> f32 {
    let (x, y) = (normalize(sub(b, a)), normalize(sub(c, b)));
    dot(x, y).clamp(-1.0, 1.0).acos().to_degrees()
}

/// The slice of the body in the frame's plane: its own loop around the axis, the others, and the share.
fn slice(frame: &Frame, pos: &[V3], triangles: &[[u32; 3]], reach: f32) -> Option<Picked> {
    let local: Vec<V3> = pos.iter().map(|p| frame.local(*p)).collect();
    let slicer = Slicer::new(&local, triangles);
    pick(&slicer, 0.0, [0.0, 0.0], reach)
}

/// The axis of a region on the body as posed, with the tube's extent along it.
pub fn axis_for(body: &Body, region: &str, o: &Options) -> Result<Axis, String> {
    if body.joints.is_empty() {
        return Err(format!("{} has no skeleton to find the {region} on", body.name));
    }
    let pos = skin::posed_positions(body);
    let jp = joint_positions(body);
    let world = Slicer::new(&pos, &body.triangles);
    let (floor, top) = world.range();
    let h = top - floor;
    let side = |s: &str| if s.ends_with("left") { Side::Left } else { Side::Right };
    match region {
        "leg_left" | "leg_right" => {
            let legs = ik::leg_chains(&body.joints, &jp);
            let l = legs.iter().find(|l| l.side == side(region)).ok_or("this body has no leg chain on that side")?;
            let (hip, knee, ankle) = (jp[l.a], jp[l.b], jp[l.c]);
            let bend = bend_deg(hip, knee, ankle);
            if bend > MAX_BEND_DEG {
                return Err(format!("the knee is bent {bend:.0} degrees; cut tight panels on a standing body (body.pose a or body.stance a_pose)"));
            }
            let mut axis = Axis::new(vec![hip, knee, ankle], [0.0, 0.0, -1.0]);
            let down = axis.first_direction();
            if down[1] > -0.6 {
                return Err("the thigh is not upright; cut tight panels on a standing body".into());
            }
            let crotch = measure::crotch_height(&world, measure::hip_height(&body.joints, &jp));
            let t_crotch = (crotch - hip[1]) / down[1];
            let end = axis.length();
            axis.from = (t_crotch + o.drop).max(0.0);
            axis.to = o.length.map_or(end, |l| (axis.from + l).min(end + 0.04 * h));
            Ok(axis)
        }
        "arm_left" | "arm_right" => {
            let arms = measure::arm_chains(&body.joints, &jp);
            let c = arms.iter().find(|c| c.side == side(region)).ok_or("this body has no arm chain on that side")?;
            let (shoulder, elbow, wrist) = (jp[c.shoulder], jp[c.elbow], jp[c.wrist]);
            let bend = bend_deg(shoulder, elbow, wrist);
            if bend > MAX_BEND_DEG {
                return Err(format!("the elbow is bent {bend:.0} degrees; cut tight panels with the arms straight (body.pose a)"));
            }
            let mut axis = Axis::new(vec![shoulder, elbow, wrist], [0.0, -1.0, 0.0]);
            let upper = length(sub(elbow, shoulder));
            let mut t = 0.0;
            let mut free = None;
            while t < upper {
                if let Some((_, _, share)) = slice(&axis.frame(t), &pos, &body.triangles, 0.1 * h) {
                    if share < 0.35 {
                        free = Some(t);
                        break;
                    }
                }
                t += SEARCH_STEP;
            }
            let start = free.ok_or("the arm does not part from the torso above the elbow; raise the arms (body.pose a)")?;
            let end = axis.length();
            axis.from = start + o.drop;
            axis.to = o.length.map_or(end, |l| (axis.from + l).min(end));
            Ok(axis)
        }
        "torso" => {
            let lm = measure::landmarks(&world, measure::shoulder_height(&body.joints, &jp), measure::hip_height(&body.joints, &jp));
            let mut y = lm.shoulder;
            let mut armpit = None;
            while y > lm.chest - 0.05 * h {
                let big = world.loops(y).iter().filter(|l| l.area > 0.0008 * h * h).count();
                if big >= 3 {
                    armpit = Some(y);
                    break;
                }
                y -= 3.0;
            }
            let armpit = armpit.ok_or("the arms do not part from the torso below the shoulders; raise the arms (body.pose a)")?;
            let a = [lm.center[0], armpit, lm.center[1]];
            let mut axis = Axis::new(vec![a, [a[0], lm.floor, a[2]]], [0.0, 0.0, -1.0]);
            let end = armpit - (lm.crotch + 0.02 * h);
            axis.from = o.drop;
            axis.to = o.length.map_or(end, |l| (axis.from + l).min(end));
            Ok(axis)
        }
        _ => Err(format!("region must be one of {}", REGIONS.join(", "))),
    }
}

/// Slices the region into rings from its top to its open end.
pub fn tube(body: &Body, region: &str, o: &Options) -> Result<Tube, String> {
    let axis = axis_for(body, region, o)?;
    if axis.to - axis.from < 2.0 * o.spacing {
        return Err(format!("the {region} is only {:.0} mm long between its top and end", (axis.to - axis.from).max(0.0)));
    }
    let pos = skin::posed_positions(body);
    let (lo, hi) = pos.iter().fold((f32::MAX, f32::MIN), |(l, h), p| (l.min(p[1]), h.max(p[1])));
    let reach = 0.08 * (hi - lo);
    let n = ((axis.to - axis.from) / o.spacing).ceil().max(2.0) as usize;
    let mut rings = Vec::with_capacity(n + 1);
    for k in 0..=n {
        let t = axis.from + (axis.to - axis.from) * k as f32 / n as f32;
        let frame = axis.frame(t);
        let (own, others, _) = slice(&frame, &pos, &body.triangles, reach).ok_or_else(|| format!("no skin around the {region} axis {:.0} mm from its top", t - axis.from))?;
        let r = ring(&frame, t - axis.from, &own, &others, o).ok_or_else(|| format!("the {region} slice {:.0} mm from its top is too small", t - axis.from))?;
        rings.push(r);
    }
    Ok(Tube { region: region.to_string(), axis, rings })
}
