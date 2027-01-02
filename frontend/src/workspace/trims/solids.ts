import { call } from '../../engine/service';
import { geoOf } from '../geom';
import type { Garment, Panel, Vec } from '../types';
import { spotAt, type PanelSurface, type SurfaceOf } from './hook3d';
import { atLength, sceneOf, walkOf, type LocalRun, type Walk } from './scene';
import type { TStyle } from './types';

type V3 = [number, number, number];

interface Group { first: number; count: number; color: V3; metal: number; rough: number }
export interface RawSolid { positions: number[]; normals: number[]; triangles: number[]; groups: Group[] }
interface RawZip { tooth: RawSolid | null; stop: RawSolid | null; slider: RawSolid; pitch: number; tape: number; tape_color: V3 }

/** One solid as the engine made it: eight floats a corner (position, normal, metal, roughness) and its colours. */
export interface SolidMesh { corners: Float32Array; colors: Float32Array; indices: Uint32Array }

interface Zip { tooth: SolidMesh | null; stop: SolidMesh | null; slider: SolidMesh; pitch: number; tape: number; tapeColor: V3 }
type Made = { solid: SolidMesh } | { zip: Zip };

/** Solids to draw: each mesh with twelve floats a copy, its three directions and its place. */
export interface SolidDraw { mesh: SolidMesh; at: Float32Array; count: number }
export interface Ribbon { at: Float32Array; count: number; color: V3 }
export interface SolidFrame { draws: SolidDraw[]; ribbons: Ribbon[] }

const OFF_CLOTH = 0.5;
const TAPE_OFF = 0.7;
const TEETH_OFF = 0.9;
const TAPE_STEP = 8;
const PARTED = 12;

export function meshOf(raw: RawSolid): SolidMesh {
  const n = raw.positions.length / 3;
  const corners = new Float32Array(n * 8);
  const colors = new Float32Array(n * 3);
  for (let i = 0; i < n; i++) {
    for (let k = 0; k < 3; k++) { corners[i * 8 + k] = raw.positions[i * 3 + k]; corners[i * 8 + 3 + k] = raw.normals[i * 3 + k]; }
  }
  for (const g of raw.groups) {
    for (let i = g.first * 3; i < (g.first + g.count) * 3; i++) {
      const v = raw.triangles[i];
      corners[v * 8 + 6] = g.metal;
      corners[v * 8 + 7] = g.rough;
      colors.set(g.color, v * 3);
    }
  }
  return { corners, colors, indices: Uint32Array.from(raw.triangles) };
}

function within(panel: Panel, p: Vec): boolean {
  let hit = false;
  const pts = panel.outline;
  for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
    const a = pts[i].p;
    const b = pts[j].p;
    if (a[1] > p[1] !== b[1] > p[1] && p[0] < ((b[0] - a[0]) * (p[1] - a[1])) / (b[1] - a[1]) + a[0]) hit = !hit;
  }
  return hit;
}

/** A place held by a triangle of the cloth, and a direction along the cloth as a sum of the triangle's corners. */
interface Place { surface: PanelSurface; panel: number; t: number; w: V3; d: V3; left: 1 | -1 }

function placeAt(panel: number, surface: PanelSurface, p: Vec, d: Vec, into: 1 | -1 | 0): Place | null {
  const s = spotAt(surface, p);
  if (!s) return null;
  const at = (k: number): Vec => { const i = surface.idx[s.t * 3 + k] * 2; return [surface.local[i], surface.local[i + 1]]; };
  const [a, b, c] = [at(0), at(1), at(2)];
  const [u, v]: Vec[] = [[b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]];
  const whole = u[0] * v[1] - u[1] * v[0];
  if (Math.abs(whole) < 1e-9) return null;
  const x = (d[0] * v[1] - d[1] * v[0]) / whole;
  const y = (u[0] * d[1] - u[1] * d[0]) / whole;
  const left = into === 0 || into * Math.sign(whole) > 0 ? 1 : -1;
  return { surface, panel, t: s.t, w: s.w, d: [-x - y, x, y], left };
}

const unit = (v: V3): V3 => { const l = Math.hypot(v[0], v[1], v[2]) || 1; return [v[0] / l, v[1] / l, v[2] / l]; };
const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const dot = (a: V3, b: V3): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const off = (a: V3, n: V3): V3 => { const k = dot(a, n); return unit([a[0] - n[0] * k, a[1] - n[1] * k, a[2] - n[2] * k]); };

interface Stand { p: V3; x: V3; z: V3 }

function stand(at: Place): Stand {
  const { idx, pos } = at.surface;
  const c: V3[] = [0, 1, 2].map((k) => { const i = idx[at.t * 3 + k] * 3; return [pos[i], pos[i + 1], pos[i + 2]]; });
  const sum = (w: V3): V3 => [0, 1, 2].map((k) => c[0][k] * w[0] + c[1][k] * w[1] + c[2][k] * w[2]) as V3;
  const z = unit(cross([c[1][0] - c[0][0], c[1][1] - c[0][1], c[1][2] - c[0][2]], [c[2][0] - c[0][0], c[2][1] - c[0][1], c[2][2] - c[0][2]]));
  return { p: sum(at.w), x: off(sum(at.d), z), z };
}

interface Row { mesh: SolidMesh; at: Place[]; with: (Place | null)[] | null; lift: number; draw: SolidDraw }
interface Band { at: Place[]; wide: number; ribbon: Ribbon }
interface Plan { rows: Row[]; bands: Band[]; waits: boolean }

function write(out: Float32Array, i: number, s: Stand, left: number, lift: number): void {
  const y = cross(s.z, s.x);
  for (let k = 0; k < 3; k++) {
    out[i * 12 + k] = s.x[k];
    out[i * 12 + 3 + k] = y[k] * left;
    out[i * 12 + 6 + k] = s.z[k];
    out[i * 12 + 9 + k] = s.p[k] + s.z[k] * lift;
  }
}

interface Side { runs: { panel: number; surface: PanelSurface; walk: Walk; into: 1 | -1 }[]; total: number }

function sideOf(runs: LocalRun[], surface: SurfaceOf): Side | null {
  const out: Side = { runs: [], total: 0 };
  for (const r of runs) {
    const s = surface(r.panel.id);
    if (!s) return null;
    const walk = walkOf(r.pts);
    const { p, d } = atLength(walk, walk.total / 2);
    out.runs.push({ panel: r.panel.id, surface: s, walk, into: within(r.panel, [p[0] - d[1] * 2, p[1] + d[0] * 2]) ? 1 : -1 });
    out.total += walk.total;
  }
  return out.runs.length ? out : null;
}

function onSide(side: Side, at: number): Place | null {
  let rest = Math.max(0, Math.min(side.total, at));
  let k = 0;
  while (k < side.runs.length - 1 && rest > side.runs[k].walk.total) { rest -= side.runs[k].walk.total; k++; }
  const r = side.runs[k];
  const { p, d } = atLength(r.walk, rest);
  return placeAt(r.panel, r.surface, p, d, r.into);
}

/** The buttons, clasps and zips of a garment as solids on the posed cloth. The engine builds every shape once; here
 *  each copy is only placed, so a frame costs a few numbers a tooth. */
export class Solids {
  private readonly made = new Map<string, Made | null>();
  private readonly keys = new WeakMap<TStyle, string>();
  private garment: Garment | null = null;
  private surfaces: PanelSurface['local'][] = [];
  private plan: Plan = { rows: [], bands: [], waits: false };

  constructor(private readonly ready: () => void) {}

  private of(style: TStyle | undefined): Made | null {
    if (!style) return null;
    let key = this.keys.get(style);
    if (!key) { key = `${style.kind} ${style.id} ${JSON.stringify(style.params)}`; this.keys.set(style, key); }
    const hit = this.made.get(key);
    if (hit !== undefined) return hit;
    this.made.set(key, null);
    this.plan.waits = true;
    void this.fetch(key, style.id);
    return null;
  }

  private async fetch(key: string, style: number): Promise<void> {
    try {
      const got = await call<{ solid?: RawSolid; zip?: RawZip }>('accessory.mesh', { style });
      if (got.solid) this.made.set(key, { solid: meshOf(got.solid) });
      else if (got.zip) {
        const z = got.zip;
        this.made.set(key, { zip: { tooth: z.tooth && meshOf(z.tooth), stop: z.stop && meshOf(z.stop), slider: meshOf(z.slider), pitch: z.pitch, tape: z.tape, tapeColor: z.tape_color } });
      }
      this.garment = null;
      this.ready();
    } catch { this.made.delete(key); }
  }

  private build(garment: Garment, surface: SurfaceOf): Plan {
    const plan: Plan = { rows: [], bands: [], waits: false };
    this.plan = plan;
    const row = (mesh: SolidMesh, at: (Place | null)[], lift: number, mate: (Place | null)[] | null = null): void => {
      const on = at.filter((p): p is Place => p !== null);
      if (on.length) plan.rows.push({ mesh, at: on, with: mate, lift, draw: { mesh, at: new Float32Array(on.length * 12), count: on.length } });
    };
    const scene = sceneOf(garment.panels.map(geoOf), garment);
    const byStyle = new Map<SolidMesh, (Place | null)[]>();
    for (const h of scene.hardware) {
      if (h.style?.kind === 'buttonhole') continue;
      const made = this.of(h.style);
      const s = surface(h.panel.id);
      if (!made || !('solid' in made) || !s) continue;
      const r = (h.hw.rotation * Math.PI) / 180;
      const list = byStyle.get(made.solid) ?? [];
      list.push(placeAt(h.panel.id, s, h.hw.anchor.point, [Math.cos(r), Math.sin(r)], 0));
      byStyle.set(made.solid, list);
    }
    for (const [mesh, at] of byStyle) row(mesh, at, OFF_CLOTH);
    for (const z of scene.zippers) {
      const made = this.of(z.style);
      const a = sideOf(z.localA, surface);
      const b = sideOf(z.localB, surface);
      if (!made || !('zip' in made) || !a || !b) continue;
      const zip = made.zip;
      for (const [side, shift] of [[a, 0.25], [b, 0.75]] as const) {
        if (zip.tooth) {
          const steps = Math.max(1, Math.ceil(side.total / TAPE_STEP));
          const tape = Array.from({ length: steps + 1 }, (_, i) => onSide(side, (side.total * i) / steps)).filter((p): p is Place => p !== null);
          plan.bands.push({ at: tape, wide: zip.tape, ribbon: { at: new Float32Array(tape.length * 12), count: tape.length * 2, color: zip.tapeColor } });
          const teeth: (Place | null)[] = [];
          for (let at = zip.pitch * shift; at < side.total; at += zip.pitch) teeth.push(onSide(side, at));
          row(zip.tooth, teeth, TEETH_OFF);
        }
        if (zip.stop) row(zip.stop, [onSide(side, 1.5), onSide(side, side.total - 1.5)], TEETH_OFF);
      }
      const closed = Math.min(1, Math.max(0, z.zipper.closed));
      row(zip.slider, [onSide(a, a.total * closed)], TEETH_OFF, [onSide(b, b.total * closed)]);
    }
    return plan;
  }

  frame(garment: Garment, surface: SurfaceOf): SolidFrame {
    const seen = garment.panels.map((p) => surface(p.id)?.local).filter((l): l is Float32Array<ArrayBuffer> => l !== undefined);
    if (garment !== this.garment || seen.length !== this.surfaces.length || seen.some((l, i) => l !== this.surfaces[i])) {
      this.plan = this.build(garment, surface);
      this.garment = garment;
      this.surfaces = seen;
    }
    const now = (at: Place): Place => { const s = surface(at.panel); return s && s.pos !== at.surface.pos ? { ...at, surface: s } : at; };
    for (const r of this.plan.rows) {
      r.at.forEach((at, i) => {
        let s = stand(now(at));
        const mate = r.with?.[i];
        const o = mate ? stand(now(mate)) : null;
        if (o && Math.hypot(s.p[0] - o.p[0], s.p[1] - o.p[1], s.p[2] - o.p[2]) < PARTED) {
          const z = unit([s.z[0] + o.z[0], s.z[1] + o.z[1], s.z[2] + o.z[2]]);
          s = { p: [(s.p[0] + o.p[0]) / 2, (s.p[1] + o.p[1]) / 2, (s.p[2] + o.p[2]) / 2], x: off([s.x[0] + o.x[0], s.x[1] + o.x[1], s.x[2] + o.x[2]], z), z };
        }
        write(r.draw.at, i, s, at.left, r.lift);
      });
    }
    for (const b of this.plan.bands) {
      b.at.forEach((at, i) => {
        const s = stand(now(at));
        const y = cross(s.z, s.x);
        for (let k = 0; k < 3; k++) {
          const c = s.p[k] + s.z[k] * TAPE_OFF;
          b.ribbon.at[i * 12 + k] = c - y[k] * at.left * 1.2;
          b.ribbon.at[i * 12 + 6 + k] = c + y[k] * at.left * b.wide;
          b.ribbon.at[i * 12 + 3 + k] = s.z[k];
          b.ribbon.at[i * 12 + 9 + k] = s.z[k];
        }
      });
    }
    return { draws: this.plan.rows.map((r) => r.draw), ribbons: this.plan.bands.map((b) => b.ribbon) };
  }
}
