use ffb_sim::{Cloth, Collider, Params, PinPoint, SeamBind, SeamPair, StepStats, WELDED};

use super::adapter::Raw;

struct Map {
    of: Vec<u32>,
    out: Vec<[f32; 3]>,
}

pub(crate) struct Welded {
    pub inner: Raw,
    map: Option<Map>,
}

fn find(parent: &mut [u32], mut i: u32) -> u32 {
    while parent[i as usize] != i {
        let up = parent[parent[i as usize] as usize];
        parent[i as usize] = up;
        i = up;
    }
    i
}

pub(crate) fn groups(n: usize, pairs: &[[u32; 2]]) -> Option<Vec<u32>> {
    let mut parent: Vec<u32> = (0..n as u32).collect();
    let mut merged = false;
    for &[a, b] in pairs {
        if a as usize >= n || b as usize >= n {
            continue;
        }
        let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
        if ra != rb {
            parent[ra.max(rb) as usize] = ra.min(rb);
            merged = true;
        }
    }
    if !merged {
        return None;
    }
    let mut id = vec![u32::MAX; n];
    let mut of = vec![0u32; n];
    let mut next = 0u32;
    for (i, slot) in of.iter_mut().enumerate() {
        let root = find(&mut parent, i as u32) as usize;
        if id[root] == u32::MAX {
            id[root] = next;
            next += 1;
        }
        *slot = id[root];
    }
    Some(of)
}

pub(crate) fn compress(cloth: Cloth, pairs: &[[u32; 2]]) -> (Cloth, Option<Vec<u32>>) {
    let n = cloth.positions.len();
    let Some(of) = groups(n, pairs) else { return (cloth, None) };
    let count = of.iter().max().map_or(0, |m| *m as usize + 1);
    let mut members = vec![0u32; count];
    let mut sum = vec![[0.0f64; 3]; count];
    let mut first = vec![u32::MAX; count];
    for (i, &p) in of.iter().enumerate() {
        let p = p as usize;
        members[p] += 1;
        for (s, v) in sum[p].iter_mut().zip(cloth.positions[i]) {
            *s += f64::from(v);
        }
        if first[p] == u32::MAX {
            first[p] = i as u32;
        }
    }
    let at = |v: u32| of[v as usize];
    let mut out = Cloth { materials: cloth.materials.clone(), ..Cloth::default() };
    out.positions = (0..count).map(|p| sum[p].map(|s| (s / f64::from(members[p])) as f32)).collect();
    out.rest = (0..count).map(|p| cloth.rest.get(first[p] as usize).copied().unwrap_or([0.0, 0.0])).collect();
    out.vertex_panel = (0..count).map(|p| if members[p] > 1 { WELDED } else { cloth.vertex_panel.get(first[p] as usize).copied().unwrap_or(0) }).collect();
    out.vertex_layer = (0..count).map(|p| cloth.vertex_layer.get(first[p] as usize).copied().unwrap_or(0)).collect();
    for (ti, t) in cloth.triangles.iter().enumerate() {
        let w = t.map(at);
        if w[0] == w[1] || w[1] == w[2] || w[0] == w[2] {
            continue;
        }
        out.triangles.push(w);
        out.corner_rest.push(cloth.rest_corners(ti));
        out.triangle_material.push(cloth.triangle_material.get(ti).copied().unwrap_or(0));
        out.triangle_grain.push(cloth.triangle_grain.get(ti).copied().unwrap_or(0.0));
    }
    for s in &cloth.seams {
        let (a, b) = (at(s.a), at(s.b));
        if a != b {
            out.seams.push(SeamPair { a, b, ..*s });
        }
    }
    for b in &cloth.binds {
        let (a, b0, b1) = (at(b.a), at(b.b[0]), at(b.b[1]));
        if a == b0 || a == b1 {
            continue;
        }
        if b0 == b1 {
            out.seams.push(SeamPair { a, b: b0, rest_length: b.rest_length, stiffness: b.stiffness });
        } else {
            out.binds.push(SeamBind { a, b: [b0, b1], ..*b });
        }
    }
    for f in &cloth.folds {
        let (e, o) = (f.edge.map(at), f.opposite.map(at));
        if e[0] != e[1] && !o.contains(&e[0]) && !o.contains(&e[1]) && o[0] != o[1] {
            out.folds.push(ffb_sim::Fold { edge: e, opposite: o, ..*f });
        }
    }
    out.pins = welded_pins(&cloth.pins, &of);
    (out, Some(of))
}

fn welded_pins(pins: &[PinPoint], of: &[u32]) -> Vec<PinPoint> {
    let mut out: Vec<PinPoint> = Vec::with_capacity(pins.len());
    for p in pins {
        let Some(&v) = of.get(p.vertex as usize) else { continue };
        if !out.iter().any(|q| q.vertex == v) {
            out.push(PinPoint { vertex: v, target: p.target });
        }
    }
    out
}

impl Welded {
    pub(crate) fn new(inner: Raw, of: Option<Vec<u32>>) -> Welded {
        let mut w = Welded { inner, map: of.map(|of| Map { out: vec![[0.0; 3]; of.len()], of }) };
        w.refresh();
        w
    }

    pub(crate) fn particles(&self) -> Option<(usize, usize)> {
        self.map.as_ref().map(|m| (m.of.len(), self.inner.positions().len()))
    }

    fn refresh(&mut self) {
        if let Some(m) = self.map.as_mut() {
            let x = self.inner.positions();
            for (slot, &p) in m.out.iter_mut().zip(&m.of) {
                if let Some(q) = x.get(p as usize) {
                    *slot = *q;
                }
            }
        }
    }

    pub(crate) fn positions(&self) -> &[[f32; 3]] {
        match &self.map {
            Some(m) => &m.out,
            None => self.inner.positions(),
        }
    }

    pub(crate) fn set_positions(&mut self, p: &[[f32; 3]]) {
        match &self.map {
            Some(m) => {
                let n = self.inner.positions().len();
                let mut sum = vec![[0.0f64; 3]; n];
                let mut count = vec![0u32; n];
                for (q, &v) in p.iter().zip(&m.of) {
                    if let Some(s) = sum.get_mut(v as usize) {
                        for (a, b) in s.iter_mut().zip(q) {
                            *a += f64::from(*b);
                        }
                        count[v as usize] += 1;
                    }
                }
                let mut merged: Vec<[f32; 3]> = self.inner.positions().to_vec();
                for ((slot, s), c) in merged.iter_mut().zip(&sum).zip(&count) {
                    if *c > 0 {
                        *slot = s.map(|x| (x / f64::from(*c)) as f32);
                    }
                }
                self.inner.set_positions(&merged);
            }
            None => self.inner.set_positions(p),
        }
        self.refresh();
    }

    pub(crate) fn step(&mut self) -> StepStats {
        let stats = self.inner.step();
        self.refresh();
        stats
    }

    pub(crate) fn push_out(&mut self, margin: f32) -> usize {
        let moved = self.inner.push_out(margin);
        self.refresh();
        moved
    }

    pub(crate) fn set_pins(&mut self, pins: Vec<PinPoint>) {
        match &self.map {
            Some(m) => {
                let mapped = welded_pins(&pins, &m.of);
                self.inner.set_pins(mapped);
            }
            None => self.inner.set_pins(pins),
        }
    }

    pub(crate) fn grab(&mut self, vertex: u32, target: Option<[f32; 3]>) {
        let v = self.map.as_ref().map_or(Some(vertex), |m| m.of.get(vertex as usize).copied());
        if let Some(v) = v {
            self.inner.grab(v, target);
        }
    }

    pub(crate) fn set_external_forces(&mut self, forces: &[[f32; 3]]) {
        let Some(m) = &self.map else {
            self.inner.set_external_forces(forces);
            return;
        };
        if forces.is_empty() {
            self.inner.set_external_forces(forces);
            return;
        }
        let mut summed = vec![[0.0f32; 3]; self.inner.positions().len()];
        for (f, &p) in forces.iter().zip(&m.of) {
            if let Some(s) = summed.get_mut(p as usize) {
                for (a, b) in s.iter_mut().zip(f) {
                    *a += b;
                }
            }
        }
        self.inner.set_external_forces(&summed);
    }

    pub(crate) fn set_colliders(&mut self, colliders: Vec<Collider>) {
        self.inner.set_colliders(colliders);
    }

    pub(crate) fn move_colliders(&mut self, colliders: Vec<Collider>) {
        self.inner.move_colliders(colliders);
    }

    pub(crate) fn set_params(&mut self, params: Params) {
        self.inner.set_params(params);
    }

    pub(crate) fn scale_links(&mut self, factor: f64) {
        self.inner.scale_links(factor);
    }

    pub(crate) fn link_count(&self) -> usize {
        self.inner.link_count()
    }

    pub(crate) fn max_link_gap(&self) -> f32 {
        self.inner.max_link_gap()
    }

    pub(crate) fn damp_velocities(&mut self, keep: f64) {
        self.inner.damp_velocities(keep);
    }

    pub(crate) fn kinetic_energy(&self) -> f32 {
        self.inner.kinetic_energy()
    }

    pub(crate) fn max_penetration(&self) -> f32 {
        self.inner.max_penetration()
    }

    pub(crate) fn neural_residual(&self) -> Option<f32> {
        self.inner.neural_residual()
    }

    pub(crate) fn neural_error(&self) -> Option<&str> {
        self.inner.neural_error()
    }
}
