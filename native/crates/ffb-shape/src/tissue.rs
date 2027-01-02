//! Soft tissue on bodies made from the pack, through form3d's frg-tissue: two layers of prism tetrahedra under
//! the skin of each region, carried by the posed body, moved by gravity and pressed by what the body wears: the
//! caller works out the garment's force on the skin and passes it in (`SoftTissue::step_loaded`).

use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};

use ffb_body::{Body, BodyShape};
use frg_body::Pose;
use frg_tissue::{region, SoftTissue, TissueSpec};

pub use frg_tissue::REGIONS;

/// Forces on points of the body's skin, in newtons.
pub type Push = [(u32, [f64; 3])];

/// The tissue's own step, seconds.
pub const STEP: f64 = 1.0 / 60.0;
/// Steps at the rest pose whose sag is taken as zero (the rest shape already carries gravity).
const ZERO_STEPS: usize = 30;
const STANDARD_GRAVITY: f64 = 9.81;

pub struct Part {
    pub name: String,
    pub tissue: SoftTissue,
}

/// The tissue of one body, kept for the session so a pose change does not rebuild it.
pub struct Live {
    pub sig: u64,
    pub parts: Vec<Part>,
    zero: HashMap<u32, [f32; 3]>,
    gravity: f64,
}

pub struct Result {
    pub vertices: Vec<u32>,
    pub offsets: Vec<[f32; 3]>,
    pub largest: Vec<(String, f32)>,
    pub steps: usize,
}

/// What the built tissue depends on: the shape without its stance, the regions and the gravity scale.
pub fn signature(shape: &BodyShape, regions: &[String], gravity: f64) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let bare = BodyShape { stance: None, ..shape.clone() };
    serde_json::to_string(&bare).unwrap_or_default().hash(&mut h);
    regions.hash(&mut h);
    gravity.to_bits().hash(&mut h);
    h.finish()
}

fn metres(p: &[[f32; 3]]) -> Vec<[f32; 3]> {
    p.iter().map(|v| [v[0] / 1000.0, v[1] / 1000.0, v[2] / 1000.0]).collect()
}

impl Live {
    /// Builds the tissue of `regions` on a body made from the pack, and takes the sag it settles into at the
    /// rest pose as its zero.
    pub fn build(body: &Body, regions: &[String], gravity: f64) -> std::result::Result<Live, String> {
        let shape = body.shape.as_ref().ok_or_else(|| format!("{} is not made from the body pack", body.name))?;
        let s = crate::make::shaped(shape)?;
        let rest = crate::make::evaluate(&s, &Pose::default())?;
        if rest.positions.len() != body.positions.len() {
            return Err(format!("{}'s mesh no longer matches its shape record; load it again from the library", body.name));
        }
        let mut parts = Vec::with_capacity(regions.len());
        for name in regions {
            let r = region(&s.model, &rest, name)?;
            let tissue = SoftTissue::new(&rest, &r, &TissueSpec::for_region(name))?;
            parts.push(Part { name: name.clone(), tissue });
        }
        let mut live = Live { sig: signature(shape, regions, gravity), parts, zero: HashMap::new(), gravity };
        let bind = metres(&body.positions);
        live.reset(&bind);
        for _ in 0..ZERO_STEPS {
            live.step(&bind, STEP, &[]);
        }
        live.zero = live.raw(&bind).into_iter().collect();
        Ok(live)
    }

    fn gravity_vector(&self) -> [f64; 3] {
        [0.0, -STANDARD_GRAVITY * self.gravity, 0.0]
    }

    /// Every node where the posed body (metres) carries it, at rest.
    pub fn reset(&mut self, posed: &[[f32; 3]]) {
        for p in &mut self.parts {
            p.tissue.reset(posed);
        }
    }

    /// One step of every region against the posed body (metres) under `push`; the largest skin offset from where the
    /// body carries it, per region, in millimetres.
    pub fn step(&mut self, posed: &[[f32; 3]], dt: f64, push: &Push) -> Vec<(String, f32)> {
        let g = self.gravity_vector();
        self.parts.iter_mut().map(|p| (p.name.clone(), (p.tissue.step_loaded(posed, dt, g, push).largest_offset_m * 1000.0) as f32)).collect()
    }

    /// Skin offsets from the posed surface (metres in, millimetres out); where regions overlap, their mean.
    fn raw(&self, posed: &[[f32; 3]]) -> Vec<(u32, [f32; 3])> {
        let mut sum: BTreeMap<u32, ([f32; 3], f32)> = BTreeMap::new();
        for p in &self.parts {
            for (v, q) in p.tissue.skin() {
                let Some(b) = posed.get(v as usize) else { continue };
                let e = sum.entry(v).or_insert(([0.0; 3], 0.0));
                for k in 0..3 {
                    e.0[k] += (q[k] - b[k]) * 1000.0;
                }
                e.1 += 1.0;
            }
        }
        sum.into_iter().map(|(v, (d, n))| (v, [d[0] / n, d[1] / n, d[2] / n])).collect()
    }

    /// The offsets now, less the rest sag, for the posed surface (millimetres).
    pub fn offsets(&self, posed_mm: &[[f32; 3]]) -> (Vec<u32>, Vec<[f32; 3]>) {
        let raw = self.raw(&metres(posed_mm));
        let mut vertices = Vec::with_capacity(raw.len());
        let mut offsets = Vec::with_capacity(raw.len());
        for (v, d) in raw {
            let z = self.zero.get(&v).copied().unwrap_or([0.0; 3]);
            vertices.push(v);
            offsets.push([d[0] - z[0], d[1] - z[1], d[2] - z[2]]);
        }
        (vertices, offsets)
    }

    /// Puts the tissue on the posed surface (millimetres) and lets it settle for `seconds` under gravity and `push`.
    pub fn settle(&mut self, posed_mm: &[[f32; 3]], seconds: f64, push: &Push) -> Result {
        let posed = metres(posed_mm);
        self.reset(&posed);
        let steps = ((seconds / STEP).round() as usize).max(1);
        let mut largest = Vec::new();
        for _ in 0..steps {
            largest = self.step(&posed, STEP, push);
        }
        let (vertices, offsets) = self.offsets(posed_mm);
        Result { vertices, offsets, largest, steps }
    }

    /// One step against the posed surface (millimetres) under `push`, carrying on from where the tissue is.
    pub fn follow(&mut self, posed_mm: &[[f32; 3]], dt: f64, push: &Push) -> Vec<(String, f32)> {
        self.step(&metres(posed_mm), dt, push)
    }
}
