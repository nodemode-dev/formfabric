//! What a figure needs besides its skin to read as a person: eyes for bodies whose eyeballs are parts of their own,
//! and hair, brows and lashes from the form3d hair pack. A drawing only: it is no part of the skin, of any
//! measurement or of what cloth collides with, and it can be hidden while a garment is fitted.

use std::sync::{Arc, Mutex, OnceLock};

use ffb_body::{skin, Body, Look};
use frg_body::Pose;
use frg_groom::{fibres_on, replay, scalp_shade, Context, FibreOptions, Fibres, GroomFile, Head, Pigment};
use glam::{Mat4, Quat, Vec3};
use serde_json::{json, Value};

use crate::attach::Mesh;
use crate::store;

const SAMPLES: usize = 10;
const MAX_STRANDS: f32 = 9000.0;
const KEPT: usize = 4;
const RINGS: usize = 16;
const TURNS: usize = 24;
const IRIS: f32 = 0.48;
const PUPIL: f32 = 0.19;

/// The skin of a body without colours of its own.
pub const SKIN: [u8; 3] = [222, 179, 153];

pub const KINDS: [(&str, &str); 3] = [("hair", "hair"), ("brows", "brow"), ("lashes", "lash")];

struct Grown {
    points: Vec<Vec3>,
    weights: Vec<[(u16, f32); 3]>,
    triangles: Vec<[u32; 3]>,
    colors: Vec<[u8; 3]>,
    /// The points and triangles before the hair, which stay when the hair is hidden.
    face: (usize, usize),
    shade: Vec<[f32; 3]>,
}

pub(crate) fn srgb(c: f32) -> u8 {
    let c = c.clamp(0.0, 1.0);
    let v = if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (v * 255.0).round() as u8
}

fn linear(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// The style lists of the hair pack, by kind.
pub fn styles() -> Result<Value, String> {
    let raw: Value = serde_json::from_slice(&store::read("groom", "library.json")?).map_err(|e| format!("the hair pack's list does not read: {e}"))?;
    let of = |kind: &str| -> Vec<Value> {
        raw["styles"].as_array().into_iter().flatten().filter(|s| s["kind"].as_str() == Some(kind)).map(|s| json!({"id": s["id"], "name": s["name"], "description": s["description"], "length": s["length_class"]})).collect()
    };
    Ok(json!({"hair": of("hair"), "brows": of("brow"), "lashes": of("lash")}))
}

/// Checks a style id against the pack's list; empty means none.
pub fn known(kind: usize, id: &str) -> Result<(), String> {
    if id.is_empty() {
        return Ok(());
    }
    let (key, _) = KINDS[kind];
    let list = styles()?;
    if list[key].as_array().is_some_and(|l| l.iter().any(|s| s["id"].as_str() == Some(id))) {
        return Ok(());
    }
    Err(format!("the hair pack has no {key} style {id}; body.looks lists them"))
}

/// The hair a library body starts with.
pub fn default_for(name: &str) -> Look {
    let female = name.to_lowercase().contains("female");
    Look {
        hair: if female { "bob_blunt" } else { "side_part_taper" }.into(),
        brows: if female { "soft_arch" } else { "natural" }.into(),
        lashes: "natural".into(),
        ..Look::default()
    }
}

fn file(folder: &str, id: &str) -> Result<GroomFile, String> {
    if !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("{id} is not a style name"));
    }
    GroomFile::from_bytes(&store::read("groom", &format!("{folder}/{id}.fgroom"))?)
}

/// The head hair grows on, in the body's rest frame on the floor, metres.
fn head_of(body: &Body) -> Result<Head, String> {
    let shape = body.shape.as_ref().ok_or_else(|| format!("{} is not made from a library body", body.name))?;
    let points: Vec<Vec3> = body.positions.iter().map(|p| Vec3::from(*p) / 1000.0).collect();
    if crate::blender::is(&shape.model) {
        let based = crate::blender::based(&shape.model)?;
        let neck = joint(body, "neck")?;
        let origin = Vec3::from(skin::frames(&body.joints, None).pos[joint(body, "head")?]) / 1000.0;
        let under: Vec<bool> = (0..body.joints.len()).map(|j| hangs(body, j, neck)).collect();
        let share: Vec<f32> = body.weights.iter().map(|w| w.iter().filter(|x| under[x.0 as usize]).map(|x| x.1).sum()).collect();
        return crate::marks::head(&points, &body.triangles, &share, origin, &based.marks);
    }
    let s = crate::make::shaped(shape)?;
    let rest = crate::make::evaluate(&s, &Pose::default())?;
    let low = rest.positions.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
    let mut head = Head::from_body(&s.model, &rest)?;
    head.origin.y -= low;
    Ok(head)
}

fn joint(body: &Body, role: &str) -> Result<usize, String> {
    let name = crate::attach::role_joint(body, role, false)?;
    body.joints.iter().position(|j| j.name == name).ok_or_else(|| format!("the body has no joint {name}"))
}

fn hangs(body: &Body, mut j: usize, top: usize) -> bool {
    for _ in 0..body.joints.len() {
        if j == top {
            return true;
        }
        match body.joints[j].parent.map(usize::from) {
            Some(p) if p != j => j = p,
            _ => return false,
        }
    }
    false
}

/// Which joints carry a hair point at a height: the head, then the neck, then the chest it rests on.
struct Ride {
    joints: [u16; 3],
    neck_y: f32,
    chest_y: f32,
}

impl Ride {
    fn new(body: &Body) -> Result<Ride, String> {
        let bind = skin::frames(&body.joints, None);
        let (head, neck) = (joint(body, "head")?, joint(body, "neck")?);
        let chest = body.joints[neck].parent.map_or(neck, usize::from);
        let y = |j: usize| bind.pos[j][1] / 1000.0;
        let shoulder = ffb_body::measure::shoulder_height(&body.joints, &bind.pos).map_or(y(neck), |h| h / 1000.0);
        Ok(Ride { joints: [head as u16, neck as u16, chest as u16], neck_y: 0.5 * (y(head) + y(neck)), chest_y: shoulder - 0.02 })
    }

    fn at(&self, y: f32) -> [(u16, f32); 3] {
        let smooth = |a: f32, b: f32| {
            let t = ((a - y) / (a - b).max(1e-4)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let low = smooth(self.neck_y + 0.03, self.neck_y - 0.03);
        let chest = smooth(self.neck_y - 0.02, self.chest_y);
        [(self.joints[0], 1.0 - low), (self.joints[1], low * (1.0 - chest)), (self.joints[2], low * chest)]
    }
}

impl Grown {
    fn strands(&mut self, f: &Fibres, origin: Vec3, centre: Vec3, ride: Option<&Ride>, head: u16) {
        for i in (0..f.count()).filter(|i| !f.is_guide[*i]) {
            let r = i * f.samples..(i + 1) * f.samples;
            let p: Vec<Vec3> = f.points[r.clone()].iter().map(|q| Vec3::from(*q)).collect();
            let base = self.points.len() as u32;
            for (k, q) in p.iter().enumerate() {
                let along = p[(k + 1).min(p.len() - 1)] - p[k.saturating_sub(1)];
                let side = along.cross(*q - centre).normalize_or(Vec3::X) * f.radius[r.start + k];
                let at = *q + origin;
                let w = ride.map_or([(head, 1.0), (head, 0.0), (head, 0.0)], |r| r.at(at.y));
                let c = f.colour[r.start + k].map(srgb);
                for s in [at - side, at + side] {
                    self.points.push(s);
                    self.weights.push(w);
                    self.colors.push(c);
                }
            }
            for k in 0..p.len() as u32 - 1 {
                let [a, b, c, d] = [0, 1, 3, 2].map(|x| base + 2 * k + x);
                self.triangles.extend([[a, b, c], [a, c, d], [a, c, b], [a, d, c]]);
            }
        }
    }

    fn eye(&mut self, centre: Vec3, radius: f32, head: u16) {
        let base = self.points.len() as u32;
        for i in 0..=RINGS {
            let off = std::f32::consts::PI * (i as f32 / RINGS as f32).powf(1.6);
            for k in 0..TURNS {
                let turn = std::f32::consts::TAU * k as f32 / TURNS as f32;
                let n = Vec3::new(off.sin() * turn.cos(), off.sin() * turn.sin(), off.cos());
                self.points.push(centre + n * radius);
                self.weights.push([(head, 1.0), (head, 0.0), (head, 0.0)]);
                self.colors.push(if off < PUPIL { [12, 10, 10] } else if off < IRIS { [92, 66, 44] } else { [226, 221, 214] });
            }
        }
        for i in 0..RINGS as u32 {
            for k in 0..TURNS as u32 {
                let next = (k + 1) % TURNS as u32;
                let [a, b, c, d] = [[i, k], [i + 1, k], [i + 1, next], [i, next]].map(|x| base + x[0] * TURNS as u32 + x[1]);
                self.triangles.extend([[a, b, c], [a, c, d]]);
            }
        }
    }
}

fn grow(body: &Body, look: &Look) -> Result<Grown, String> {
    let mut out = Grown { points: Vec::new(), weights: Vec::new(), triangles: Vec::new(), colors: Vec::new(), face: (0, 0), shade: Vec::new() };
    let head_joint = joint(body, "head")? as u16;
    let model = body.shape.as_ref().map_or("", |s| s.model.as_str());
    if crate::blender::is(model) {
        for e in &crate::blender::based(model)?.eyes {
            out.eye(e.centre, e.radius, head_joint);
        }
    }
    let wanted = [&look.hair, &look.brows, &look.lashes].iter().any(|s| !s.is_empty());
    if !wanted || !store::installed("groom") {
        out.face = (out.points.len(), out.triangles.len());
        return Ok(out);
    }
    let head = head_of(body)?;
    let centre = frg_groom::chart_centre(&head.anchors);
    let pigment = Pigment::new(look.depth.clamp(0.0, 1.0), look.red.clamp(0.0, 1.0));
    if !look.brows.is_empty() {
        let mut style = file("brows", &look.brows)?.brow.ok_or_else(|| format!("{} holds no brow style", look.brows))?;
        style.pigment = pigment;
        out.strands(&style.grow(&head)?.fibres(), head.origin, centre, None, head_joint);
    }
    if !look.lashes.is_empty() {
        let style = file("lashes", &look.lashes)?.lash.ok_or_else(|| format!("{} holds no lash style", look.lashes))?;
        out.strands(&style.grow(&head)?.fibres(), head.origin, centre, None, head_joint);
    }
    out.face = (out.points.len(), out.triangles.len());
    if !look.hair.is_empty() {
        let style = file("hair", &look.hair)?;
        let mut recipe = style.recipe.ok_or_else(|| format!("{} holds no hairstyle", look.hair))?;
        recipe.pigment = pigment;
        recipe.grey = look.grey.clamp(0.0, 1.0);
        let groom = replay(&recipe.grow(&head)?, &style.edits, &Context::of(&head))?;
        let few = fibres_on(&groom, &head, &FibreOptions { samples: 4, lod: 0.02, guides: false }).count().max(1) as f32;
        let lod = (MAX_STRANDS / (few / 0.02)).clamp(0.005, 1.0);
        let ride = Ride::new(body)?;
        out.strands(&fibres_on(&groom, &head, &FibreOptions { samples: SAMPLES, lod, guides: false }), head.origin, centre, Some(&ride), head_joint);
        let points: Vec<[f32; 3]> = body.positions.iter().map(|p| p.map(|x| x / 1000.0)).collect();
        out.shade = scalp_shade(&groom, &head, &points);
    }
    Ok(out)
}

fn key(body: &Body, look: &Look) -> u64 {
    let mut h = ffb_body::math::FNV_START;
    let text = format!("{}|{}|{}|{}", body.shape.as_ref().map_or("", |s| s.model.as_str()), look.hair, look.brows, look.lashes);
    for b in text.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    ffb_body::math::hash_f32s(&mut h, &[look.depth, look.red, look.grey]);
    for p in body.positions.iter().step_by(37) {
        ffb_body::math::hash_f32s(&mut h, p);
    }
    h
}

/// Changes whenever the drawn hair, face or their colours do.
pub fn signature(body: &Body) -> u64 {
    body.look.as_ref().map_or(0, |l| key(body, l) ^ u64::from(l.show_hair))
}

type Held = Mutex<Vec<(u64, Result<Arc<Grown>, String>)>>;

fn grown(body: &Body) -> Option<Result<Arc<Grown>, String>> {
    static HELD: OnceLock<Held> = OnceLock::new();
    let look = body.look.as_ref()?;
    let k = key(body, look);
    let mut held = HELD.get_or_init(Held::default).lock().ok()?;
    if let Some(at) = held.iter().position(|h| h.0 == k) {
        return Some(held[at].1.clone());
    }
    let made = grow(body, look).map(Arc::new);
    if held.len() >= KEPT {
        held.drain(..1);
    }
    held.push((k, made.clone()));
    Some(made)
}

/// Why a look cannot be drawn, if it cannot.
pub fn problem(body: &Body) -> Option<String> {
    grown(body)?.err()
}

fn drawn(body: &Body) -> Option<(Arc<Grown>, (usize, usize))> {
    let g = grown(body)?.ok()?;
    let upto = if body.look.as_ref().is_some_and(|l| l.show_hair) { (g.points.len(), g.triangles.len()) } else { g.face };
    Some((g, upto))
}

/// Eyes, brows, lashes and hair in the body's pose, millimetres.
pub fn mesh(body: &Body) -> Option<Mesh> {
    let (g, upto) = drawn(body)?;
    let (bind, posed) = (skin::frames(&body.joints, None), skin::frames(&body.joints, Some(&body.pose)));
    let place = |f: &skin::Frames, j: usize| Mat4::from_rotation_translation(Quat::from_array(f.rot[j]).normalize(), Vec3::from(f.pos[j]) / 1000.0);
    let off = Vec3::from(body.pose_offset) / 1000.0;
    let move_of: Vec<Mat4> = (0..body.joints.len()).map(|j| Mat4::from_translation(off) * place(&posed, j) * place(&bind, j).inverse()).collect();
    let at = |v: usize| {
        let p = g.points[v];
        g.weights[v].iter().filter(|w| w.1 > 0.0).map(|(j, w)| move_of[*j as usize].transform_point3(p) * *w).sum::<Vec3>() * 1000.0
    };
    Some(((0..upto.0).map(|v| at(v).to_array()).collect(), g.triangles[..upto.1].to_vec()))
}

/// One colour a point of `mesh`.
pub fn colors(body: &Body) -> Vec<[u8; 3]> {
    drawn(body).map_or_else(Vec::new, |(g, upto)| g.colors[..upto.0].to_vec())
}

/// Darkens the skin the hair grows from, in place.
pub fn shade(body: &Body, skin: &mut [[u8; 3]]) {
    if !body.look.as_ref().is_some_and(|l| l.show_hair) {
        return;
    }
    if let Some((g, _)) = drawn(body) {
        for (c, s) in skin.iter_mut().zip(&g.shade) {
            *c = [0, 1, 2].map(|k| srgb(linear(c[k]) * s[k]));
        }
    }
}
