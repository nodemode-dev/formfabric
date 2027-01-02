//! Buttons, clasps, buckles and zips as solid parts standing on the posed cloth, for the export formats.

use ffb_io::export::{Group, Material, Object, Scene};
use ffb_pattern::trim::accessory::solid;
use ffb_pattern::trim::solid::Solid;
use ffb_pattern::trim::zipparts::{zip_parts, ZipParts};
use ffb_pattern::trim::{locate, span_path, TrimMesh};
use ffb_mesh::layout;
use ffb_pattern::{polygon, Garment, SeamEnd, Style};
use glam::{DVec2, DVec3, Vec3};

use super::scene::PanelGeo;
use crate::Session;

const OFF_CLOTH: f64 = 0.5;
const TAPE_OFF: f64 = 0.7;
const TEETH_OFF: f64 = 0.9;
const TAPE_STEP: f64 = 8.0;
const PARTED: f64 = 12.0;

/// A place on the cloth and a direction along it, held by the triangle under it: each is a weighted sum of the
/// triangle's corners, so it follows any pose. `turned` is -1 where x, y and the outside make a left hand.
#[derive(Clone, Copy)]
struct Place {
    v: [usize; 3],
    w: [f64; 3],
    x: [f64; 3],
    out: f64,
    turned: f64,
}

struct Frame {
    p: DVec3,
    x: DVec3,
    y: DVec3,
    z: DVec3,
}

impl Place {
    fn frame(&self, raw: &[[f32; 3]]) -> Frame {
        let c = self.v.map(|i| Vec3::from(raw[i]).as_dvec3());
        let sum = |w: &[f64; 3]| c[0] * w[0] + c[1] * w[1] + c[2] * w[2];
        let z = (c[1] - c[0]).cross(c[2] - c[0]).normalize_or(DVec3::Z) * self.out;
        let along = sum(&self.x);
        let x = (along - z * along.dot(z)).normalize_or(z.any_orthonormal_vector());
        Frame { p: sum(&self.w), x, y: z.cross(x) * self.turned, z }
    }
}

enum Part {
    /// A solid at one place, or half way between two.
    Solid { solid: std::rc::Rc<Solid>, at: Place, with: Option<Place>, lift: f64 },
    Tape { at: Vec<Place>, wide: f64, color: [f32; 3] },
}

struct Item {
    name: String,
    parts: Vec<Part>,
}

/// Every piece of hardware of a garment, ready to stand on any pose of it.
pub(super) struct Hardware {
    items: Vec<Item>,
}

struct Ground<'a> {
    garment: &'a Garment,
    meshes: Vec<(u32, usize, f64, std::sync::Arc<crate::mesh_cmds::Built>)>,
}

impl Ground<'_> {
    fn place(&self, panel: u32, p: DVec2, x: DVec2, y: DVec2) -> Option<Place> {
        let (_, first, out, built) = self.meshes.iter().find(|m| m.0 == panel)?;
        let m = TrimMesh { positions: &built.mesh.positions, triangles: &built.mesh.triangles, boundary: &[], boundary_param: &[], inner_edges: &[] };
        let (b, _) = locate(panel, &m, p.to_array())?;
        let c = b.vertices.map(|i| DVec2::from(built.mesh.positions[i as usize]));
        let whole = (c[1] - c[0]).perp_dot(c[2] - c[0]);
        let lean = |d: DVec2| {
            let (u, v) = (d.perp_dot(c[2] - c[0]) / whole, (c[1] - c[0]).perp_dot(d) / whole);
            [-u - v, u, v]
        };
        Some(Place { v: b.vertices.map(|i| i as usize + first), w: b.weights, x: lean(x), out: *out, turned: x.perp_dot(y).signum() * out * whole.signum() })
    }
}

/// One side of a zip: for each panel it runs on, its line, and which way the cloth lies from it.
struct Side {
    runs: Vec<(u32, Vec<DVec2>, f64)>,
    total: f64,
}

fn length(l: &[DVec2]) -> f64 {
    l.windows(2).map(|w| w[0].distance(w[1])).sum()
}

fn along(l: &[DVec2], at: f64) -> (DVec2, DVec2) {
    let mut rest = at;
    for w in l.windows(2) {
        let d = w[0].distance(w[1]);
        if rest <= d && d > 1.0e-9 {
            return (w[0].lerp(w[1], rest / d), (w[1] - w[0]) / d);
        }
        rest -= d;
    }
    let n = l.len();
    (l[n - 1], (l[n - 1] - l[n - 2]).normalize_or(DVec2::X))
}

fn side(g: &Ground, ends: &[SeamEnd]) -> Option<Side> {
    let mut out = Side { runs: Vec::new(), total: 0.0 };
    for part in ends.chunk_by(|a, b| a.panel == b.panel) {
        let id = part[0].panel;
        let line: Vec<DVec2> = span_path(g.garment, part)?.into_iter().map(DVec2::from).collect();
        let whole = length(&line);
        let (mid, d) = along(&line, whole / 2.0);
        let outline = ffb_pattern::path::flatten(&g.garment.panels.iter().find(|p| p.id == id)?.outline, true, 0.1);
        let into = if polygon::contains(&outline, (mid + d.perp() * 2.0).to_array()) { 1.0 } else { -1.0 };
        out.total += whole;
        out.runs.push((id, line, into));
    }
    (!out.runs.is_empty()).then_some(out)
}

impl Side {
    fn place(&self, g: &Ground, at: f64) -> Option<Place> {
        let mut rest = at.clamp(0.0, self.total);
        for (k, (panel, line, into)) in self.runs.iter().enumerate() {
            let whole = length(line);
            if rest <= whole || k + 1 == self.runs.len() {
                let (p, d) = along(line, rest.min(whole));
                return g.place(*panel, p, d, d.perp() * *into);
            }
            rest -= whole;
        }
        None
    }
}

fn zip(g: &Ground, a: &Side, b: &Side, closed: f64, z: ZipParts) -> Vec<Part> {
    let mut out = Vec::new();
    let (tooth, stop) = (z.tooth.map(std::rc::Rc::new), z.stop.map(std::rc::Rc::new));
    for (s, shift) in [(a, 0.25), (b, 0.75)] {
        let steps = (s.total / TAPE_STEP).ceil().max(1.0) as usize;
        if tooth.is_some() {
            out.push(Part::Tape { at: (0..=steps).filter_map(|k| s.place(g, s.total * k as f64 / steps as f64)).collect(), wide: z.tape, color: z.tape_color });
        }
        if let Some(tooth) = &tooth {
            let mut at = z.pitch * shift;
            while at < s.total {
                if let Some(place) = s.place(g, at) {
                    out.push(Part::Solid { solid: tooth.clone(), at: place, with: None, lift: TEETH_OFF });
                }
                at += z.pitch;
            }
        }
        if let Some(stop) = &stop {
            out.extend([1.5, s.total - 1.5].into_iter().filter_map(|t| s.place(g, t)).map(|at| Part::Solid { solid: stop.clone(), at, with: None, lift: TEETH_OFF }));
        }
    }
    if let (Some(at), with) = (a.place(g, a.total * closed), b.place(g, b.total * closed)) {
        out.push(Part::Solid { solid: z.slider.into(), at, with, lift: TEETH_OFF });
    }
    out
}

fn named(style: Option<&Style>, kind: &str, id: u32) -> String {
    let name = style.map_or("", |s| s.name.trim());
    format!("{}_{id}", if name.is_empty() { kind } else { name })
}

impl Hardware {
    pub(super) fn of(s: &mut Session, geos: &[PanelGeo]) -> Hardware {
        let garment = s.garment.clone();
        let mut g = Ground { garment: &garment, meshes: Vec::new() };
        let mut first = 0;
        for geo in geos {
            if let Some(panel) = garment.panels.iter().find(|p| p.id == geo.id) {
                if let Ok(built) = s.mesh.ensure(panel, false).built {
                    g.meshes.push((geo.id, first, if layout::mirrored_flat(panel) { -1.0 } else { 1.0 }, built));
                }
            }
            first += geo.pos3.len();
        }
        let style = |id: u32| garment.styles.iter().find(|x| x.id == id);
        let mut items = Vec::new();
        for h in &garment.hardware {
            let Some(solid) = style(h.style).and_then(solid) else { continue };
            let turn = DVec2::from_angle(h.rotation.to_radians());
            if let Some(at) = g.place(h.anchor.panel, DVec2::from(h.anchor.point), turn, turn.perp()).map(|p| Place { turned: 1.0, ..p }) {
                items.push(Item { name: named(style(h.style), "accessory", h.id), parts: vec![Part::Solid { solid: solid.into(), at, with: None, lift: OFF_CLOTH }] });
            }
        }
        for z in &garment.zippers {
            let (Some(parts), Some(a), Some(b)) = (style(z.style).and_then(zip_parts), side(&g, &z.a), side(&g, &z.b)) else { continue };
            items.push(Item { name: named(style(z.style), "zip", z.id), parts: zip(&g, &a, &b, z.closed.clamp(0.0, 1.0), parts) });
        }
        Hardware { items }
    }

    fn shape(&self, item: &Item, raw: &[[f32; 3]], mut put: impl FnMut(DVec3, DVec3)) {
        for part in &item.parts {
            match part {
                Part::Solid { solid, at, with, lift } => {
                    let mut f = at.frame(raw);
                    if let Some(o) = with.map(|w| w.frame(raw)).filter(|o| o.p.distance(f.p) < PARTED) {
                        let z = (f.z + o.z).normalize_or(f.z);
                        let x = f.x + o.x;
                        let x = (x - z * x.dot(z)).normalize_or(f.x);
                        f = Frame { p: (f.p + o.p) / 2.0, x, y: z.cross(x) * at.turned, z };
                    }
                    for (p, n) in solid.positions.iter().zip(&solid.normals) {
                        let turn = |v: &[f32; 3]| f.x * f64::from(v[0]) + f.y * f64::from(v[1]) + f.z * f64::from(v[2]);
                        put(f.p + f.z * *lift + turn(p), turn(n));
                    }
                }
                Part::Tape { at, wide, .. } => {
                    for f in at.iter().map(|a| a.frame(raw)) {
                        put(f.p + f.z * TAPE_OFF - f.y * 1.2, f.z);
                        put(f.p + f.z * TAPE_OFF + f.y * *wide, f.z);
                    }
                }
            }
        }
    }

    /// The corners of every piece on a pose of the cloth, in the order `add` puts them.
    pub(super) fn corners(&self, raw: &[[f32; 3]]) -> Vec<[f32; 3]> {
        let mut out = Vec::new();
        self.items.iter().for_each(|i| self.shape(i, raw, |p, _| out.push(p.as_vec3().to_array())));
        out
    }

    /// Adds one object a piece to the scene, with a material for each finish and colour in use.
    pub(super) fn add(&self, scene: &mut Scene, raw: &[[f32; 3]]) {
        for item in &self.items {
            let mut o = Object { name: item.name.clone(), ..Object::default() };
            self.shape(item, raw, |p, n| {
                o.positions.push(p.as_vec3().to_array());
                o.normals.push(n.as_vec3().normalize_or(Vec3::Z).to_array());
            });
            o.uvs = vec![[0.0, 0.0]; o.positions.len()];
            let mut runs: Vec<(usize, Vec<u32>)> = Vec::new();
            let mut take = |material: usize, tris: &mut dyn Iterator<Item = [u32; 3]>| {
                let k = runs.iter().position(|r| r.0 == material).unwrap_or_else(|| {
                    runs.push((material, Vec::new()));
                    runs.len() - 1
                });
                tris.for_each(|t| runs[k].1.extend(t));
            };
            let mut base = 0u32;
            for part in &item.parts {
                match part {
                    Part::Solid { solid, at, .. } => {
                        let flip = at.turned < 0.0;
                        for g in &solid.groups {
                            let m = material(scene, g.finish, g.color, g.metal, g.rough);
                            take(m, &mut solid.triangles[g.first..g.first + g.count].iter().map(|t| if flip { [t[0] + base, t[2] + base, t[1] + base] } else { t.map(|i| i + base) }));
                        }
                        base += solid.positions.len() as u32;
                    }
                    Part::Tape { at, color, .. } => {
                        let m = material(scene, "zip tape", *color, 0.0, 0.9);
                        let flip = at.first().is_some_and(|a| a.turned < 0.0);
                        take(
                            m,
                            &mut (1..at.len() as u32).flat_map(|k| {
                                let (a, b) = (base + 2 * (k - 1), base + 2 * k);
                                if flip { [[a, a + 1, b + 1], [a, b + 1, b]] } else { [[a, b + 1, a + 1], [a, b, b + 1]] }
                            }),
                        );
                        base += 2 * at.len() as u32;
                    }
                }
            }
            for (material, tris) in runs {
                o.groups.push(Group { material, first: o.indices.len() / 3, count: tris.len() / 3 });
                o.indices.extend(tris);
            }
            if !o.indices.is_empty() {
                scene.objects.push(o);
            }
        }
    }

    pub(super) fn count(&self) -> usize {
        self.items.len()
    }

    pub(super) fn points(&self) -> usize {
        let of = |p: &Part| match p {
            Part::Solid { solid, .. } => solid.positions.len(),
            Part::Tape { at, .. } => 2 * at.len(),
        };
        self.items.iter().flat_map(|i| &i.parts).map(of).sum()
    }
}

fn material(scene: &mut Scene, finish: &str, color: [f32; 3], metal: f32, rough: f32) -> usize {
    let want = [color[0], color[1], color[2], 1.0];
    if let Some(k) = scene.materials.iter().position(|m| m.color == want && m.metalness == metal && m.roughness == rough && m.name.starts_with(finish)) {
        return k;
    }
    let same = scene.materials.iter().filter(|m| m.name.starts_with(finish)).count();
    let name = if same == 0 { finish.to_string() } else { format!("{finish} {}", same + 1) };
    scene.materials.push(Material { name, color: want, roughness: rough, metalness: metal, double_sided: true, ..Material::default() });
    scene.materials.len() - 1
}
