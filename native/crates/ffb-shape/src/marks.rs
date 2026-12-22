//! Where a face is on a head: named marks in metres in the body's rest frame. A body from the body pack has them on
//! named vertices; a Blender body gives a few of its own and the rest are read off its midline profile and its
//! outline. `head` turns any skinned head with marks into the head frg-groom grows hair on.

use std::collections::BTreeMap;

use frg_groom::{chart_centre, hairline_density, vertex_normals, Anchors, Field, Head, Scalp};
use glam::Vec3;

pub type Marks = BTreeMap<String, Vec3>;

const ROWS: usize = 80;
const HEAD_CELL: f32 = 0.004;
const BODY_CELL: f32 = 0.008;
const ROUND: f32 = 0.05;
const REACH: f32 = 0.06;
const BELOW: [f32; 3] = [0.42, 0.96, 0.36];
/// The height from chin to crown of a real head, which frg-groom's hairline is drawn for.
const REAL_HEAD: f32 = 0.225;

/// The skin's furthest point toward the viewer on the line through (x, y).
fn front(points: &[Vec3], triangles: &[[u32; 3]], x: f32, y: f32) -> Option<f32> {
    let mut best: Option<f32> = None;
    for t in triangles {
        let [a, b, c] = t.map(|v| points[v as usize]);
        let area = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
        if area.abs() < 1e-12 {
            continue;
        }
        let u = ((b.x - x) * (c.y - y) - (c.x - x) * (b.y - y)) / area;
        let v = ((c.x - x) * (a.y - y) - (a.x - x) * (c.y - y)) / area;
        let w = 1.0 - u - v;
        if u > -1e-5 && v > -1e-5 && w > -1e-5 {
            let z = u * a.z + v * b.z + w * c.z;
            best = Some(best.map_or(z, |m| m.max(z)));
        }
    }
    best
}

/// The marks of a head that names only its nose tip, chin, crown, eyes, brows and one mouth corner a side.
pub fn read(points: &[Vec3], triangles: &[[u32; 3]], given: &Marks, head_joint: Vec3) -> Result<Marks, String> {
    let need = |n: &str| given.get(n).copied().ok_or_else(|| format!("this head has no {n} mark"));
    let (nose, chin, top) = (need("nose")?, need("chin")?, need("head_top")?);
    let (eye, brow, corner) = (need("eye_l")?, need("brow_l")?, need("mouth_l")?);
    let tall = top.y - chin.y;
    if tall < 0.05 {
        return Err("this head's marks do not stand above each other".into());
    }
    let face: Vec<[u32; 3]> = triangles
        .iter()
        .filter(|t| t.iter().all(|v| { let p = points[*v as usize]; p.z > head_joint.z && p.y > chin.y - 0.1 * tall && p.y < top.y && p.x.abs() < 0.5 * tall }))
        .copied()
        .collect();
    let line: Vec<[u32; 3]> = face.iter().filter(|t| t.iter().any(|v| points[*v as usize].x >= 0.0) && t.iter().any(|v| points[*v as usize].x <= 0.0)).copied().collect();
    let rows = |lo: f32, hi: f32| (0..=ROWS).map(move |k| lo + (hi - lo) * k as f32 / ROWS as f32);
    let at = |y: f32| front(points, &line, 0.0, y).map(|z| Vec3::new(0.0, y, z));
    let ahead = |lo: f32, hi: f32| rows(lo, hi).filter_map(at).max_by(|a, b| a.z.total_cmp(&b.z));
    let behind = |lo: f32, hi: f32| rows(lo, hi).filter_map(at).min_by(|a, b| a.z.total_cmp(&b.z));
    let or = |p: Option<Vec3>, what: &str| p.ok_or_else(|| format!("this head's profile has no {what}"));
    let lip = nose.y - corner.y;
    let mut out = Marks::new();
    out.insert("head_top".into(), top);
    out.insert("nose_tip".into(), nose);
    out.insert("chin".into(), chin);
    out.insert("nose_bridge".into(), or(behind(eye.y - 0.3 * (eye.y - nose.y), brow.y), "nose bridge")?);
    out.insert("forehead".into(), or(ahead(brow.y + 0.04 * tall, brow.y + 0.22 * tall), "forehead")?);
    out.insert("nose_base".into(), or(behind(corner.y + 0.45 * lip, nose.y - 0.1 * lip), "nose base")?);
    let upper = or(ahead(corner.y + 0.04 * lip, corner.y + 0.42 * lip), "upper lip")?;
    let lower = or(ahead(corner.y - 0.55 * lip, corner.y - 0.06 * lip), "lower lip")?;
    out.insert("mouth".into(), or(behind(lower.y, upper.y), "mouth line")?);
    out.insert("lip_upper".into(), upper);
    out.insert("lip_lower".into(), lower);
    let widest = |lo: f32, hi: f32, back: f32| points.iter().filter(|p| p.y > lo && p.y < hi && p.z > back && p.x > 0.0 && p.x < 0.7 * tall).max_by(|a, b| a.x.total_cmp(&b.x)).copied();
    let ear = or(widest(nose.y - 0.02 * tall, eye.y + 0.02 * tall, f32::MIN), "ear")?;
    let jaw = or(widest(chin.y + 0.1 * tall, corner.y, head_joint.z - 0.15 * tall), "jaw")?;
    let lid = front(points, &face, eye.x, eye.y + 0.05 * tall).unwrap_or(eye.z);
    for (name, p) in [("eye", Vec3::new(eye.x, eye.y, lid)), ("brow", brow), ("mouth", corner), ("ear", ear), ("jaw", jaw)] {
        out.insert(format!("{name}_l"), p);
        out.insert(format!("{name}_r"), given.get(&format!("{name}_r")).copied().filter(|_| name == "brow" || name == "mouth").unwrap_or(Vec3::new(-p.x, p.y, p.z)));
    }
    Ok(out)
}

fn anchors(marks: &Marks, origin: Vec3) -> Result<Anchors, String> {
    let at = |n: &str| marks.get(n).map(|p| (*p - origin).to_array()).ok_or_else(|| format!("this head has no {n} mark"));
    let two = |n: &str| -> Result<[[f32; 3]; 2], String> { Ok([at(&format!("{n}_l"))?, at(&format!("{n}_r"))?]) };
    Ok(Anchors {
        top: at("head_top")?,
        forehead: at("forehead")?,
        bridge: at("nose_bridge")?,
        nose_base: at("nose_base")?,
        mouth: at("mouth")?,
        chin: at("chin")?,
        eye: two("eye")?,
        brow: two("brow")?,
        ear: two("ear")?,
        jaw: two("jaw")?,
    })
}

/// Bare skin round the ears of a head larger than a real one, whose ears are larger with it.
fn off_large_ears(a: &Anchors, p: Vec3) -> bool {
    let size = (a.top[1] - a.chin[1]) / REAL_HEAD;
    size < 1.15 || !a.ear.iter().any(|e| p.x * e[0] > 0.0 && ((p.y - e[1]) / (0.038 * size)).hypot((p.z - e[2]) / (0.024 * size)) < 1.0)
}

/// Keeps growth only where it is joined to the crown, so the mouth's and the nose's insides grow nothing.
fn from_crown(points: &[Vec3], triangles: &[[u32; 3]], density: &mut [f32]) {
    let grown = |d: &[f32], v: u32| d[v as usize] > 0.0;
    let mut group: Vec<u32> = (0..points.len() as u32).collect();
    fn root(g: &mut [u32], mut v: u32) -> u32 {
        while g[v as usize] != v {
            g[v as usize] = g[g[v as usize] as usize];
            v = g[v as usize];
        }
        v
    }
    for t in triangles {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            if grown(density, a) && grown(density, b) {
                let (a, b) = (root(&mut group, a), root(&mut group, b));
                group[a as usize] = b;
            }
        }
    }
    let Some(crown) = (0..points.len() as u32).filter(|v| grown(density, *v)).max_by(|a, b| points[*a as usize].y.total_cmp(&points[*b as usize].y)) else { return };
    let kept = root(&mut group, crown);
    for v in 0..points.len() as u32 {
        if root(&mut group, v) != kept {
            density[v as usize] = 0.0;
        }
    }
}

/// The head frg-groom grows on: `points` and `triangles` the whole skin at rest (metres), `share` each point's
/// weight on the neck joint and what hangs from it, `origin` the head joint.
pub fn head(points: &[Vec3], triangles: &[[u32; 3]], share: &[f32], origin: Vec3, marks: &Marks) -> Result<Head, String> {
    let anchors = anchors(marks, origin)?;
    let all: Vec<Vec3> = points.iter().map(|p| *p - origin).collect();
    let mut index = vec![u32::MAX; all.len()];
    let mut vertices = Vec::new();
    for (v, w) in share.iter().enumerate() {
        if *w >= 0.5 {
            index[v] = vertices.len() as u32;
            vertices.push(v as u32);
        }
    }
    let skin: Vec<Vec3> = vertices.iter().map(|v| all[*v as usize]).collect();
    let skin_triangles: Vec<[u32; 3]> = triangles.iter().map(|t| t.map(|v| index[v as usize])).filter(|t| t.iter().all(|v| *v != u32::MAX)).collect();
    if skin_triangles.is_empty() {
        return Err("this body has no head to grow hair on".into());
    }
    let centre = chart_centre(&anchors);
    let normals = vertex_normals(&skin, &skin_triangles);
    let mut density: Vec<f32> = skin
        .iter()
        .zip(&normals)
        .map(|(p, n)| {
            let facing = ((n.dot((*p - centre).normalize_or_zero()) - 0.1) / 0.3).clamp(0.0, 1.0);
            if off_large_ears(&anchors, *p) { hairline_density(&anchors, centre, *p) * facing * facing * (3.0 - 2.0 * facing) } else { 0.0 }
        })
        .collect();
    from_crown(&skin, &skin_triangles, &mut density);
    let scalp = Scalp::new(skin.clone(), skin_triangles.clone(), density, centre)?;
    let near = |lo: Vec3, hi: Vec3| -> Vec<[u32; 3]> {
        let (lo, hi) = (lo - REACH, hi + REACH);
        triangles.iter().filter(|t| t.iter().any(|v| { let p = all[*v as usize]; p.cmpge(lo).all() && p.cmple(hi).all() })).copied().collect()
    };
    let (lo, hi) = skin.iter().fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(*p), h.max(*p)));
    let (lo, hi) = (lo - ROUND, hi + ROUND);
    let whole = Field::in_box_closed(&all, &near(lo, hi), triangles, HEAD_CELL, lo, hi)?;
    let (blo, bhi) = (Vec3::new(-BELOW[0], -BELOW[1], -BELOW[2]), Vec3::new(BELOW[0], 0.08, 0.32));
    let around = near(blo, bhi);
    let mut body = Field::in_box_closed(&all, &around, triangles, BODY_CELL, blo, bhi)?;
    let rest: Vec<[u32; 3]> = around.into_iter().filter(|t| t.iter().any(|v| share[*v as usize] < 0.5)).collect();
    if !rest.is_empty() {
        let mut own = Field::in_box_closed(&all, &rest, triangles, BODY_CELL, blo, bhi)?;
        for (v, w) in own.values.iter_mut().zip(&body.values) {
            if w.abs() + 1e-6 < v.abs() {
                *v = v.abs();
            }
        }
        body = own;
    }
    Ok(Head { origin, skin, skin_triangles, vertices, scalp, field: whole.clone(), body, capsules: Vec::new(), anchors, whole })
}
