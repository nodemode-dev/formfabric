import { LANG_CODES, type Lang } from './i18n/langs';

export type DialogValue = string | boolean;

export const PREFS_KEY = 'formfabric.prefs';
export const PREFS_EVENT = 'ff:prefs-changed';

interface Field<T> { def: T; read(v: unknown): T }

const flag = (def: boolean): Field<boolean> => ({ def, read: (v) => (typeof v === 'boolean' ? v : def) });
const num = (def: number, min: number, max: number): Field<number> => ({ def, read: (v) => (typeof v === 'number' && Number.isFinite(v) ? Math.min(max, Math.max(min, v)) : def) });
const own = (min: number, max: number): Field<number | null> => ({ def: null, read: (v) => (typeof v === 'number' && Number.isFinite(v) ? Math.min(max, Math.max(min, v)) : null) });
const text = (def: string, max = 200): Field<string> => ({ def, read: (v) => (typeof v === 'string' ? v.slice(0, max) : def) });
const pick = <T extends string | number>(def: T, options: readonly T[]): Field<T> => ({ def, read: (v) => (options.includes(v as T) ? (v as T) : def) });
const list = (): Field<string[]> => ({ def: [], read: (v) => (Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string').slice(0, 200) : []) });

export const UNITS = ['mm', 'cm', 'in'] as const;
export const LAYOUTS = ['split', '2d', '3d'] as const;
export const FONT_SIZES = ['small', 'normal', 'large'] as const;
export const DRAPE_PRESETS = ['fast', 'light', 'normal', 'quality', 'final'] as const;
export const TOOLBAR_EDGES = ['top', 'bottom'] as const;

const RENAMED: ReadonlyArray<readonly [string, string, number]> = [['simSubsteps', 'drapeSubsteps', 8], ['simThickness', 'drapeThickness', 2], ['simGravity', 'drapeGravity', 9.81]];

function carried(src: Record<string, unknown>): Record<string, unknown> {
  const out = { ...src };
  for (const [from, to, neverSent] of RENAMED) if (!(to in out) && from in out && out[from] !== neverSent) out[to] = out[from];
  return out;
}

const SPEC = {
  language: pick<Lang>('en', LANG_CODES),
  autoShowHome: flag(true),
  homeOnLastClose: flag(true),
  updateAtStart: flag(true),
  recentFileCount: num(10, 0, 40),
  themeAuto: flag(false),
  themeLight: text('light', 60),
  themeDark: text('form-dark', 60),
  favouriteThemes: list(),
  uiFontSize: pick<(typeof FONT_SIZES)[number]>('normal', FONT_SIZES),
  animations: flag(true),
  noticeSeconds: num(0, 0, 30),
  defaultLayout: pick<(typeof LAYOUTS)[number]>('split', LAYOUTS),
  rememberLayout: flag(true),
  useGpu: flag(true),
  renderer: pick<'auto' | 'webgpu' | 'webgl'>('auto', ['auto', 'webgpu', 'webgl']),
  framePacingMs: pick<number>(0, [0, 16, 33]),
  workerThreads: num(0, 0, 16),
  keyHintsOnHold: flag(true),
  historyStates: num(200, 10, 1000),
  historyCapMb: num(64, 0, 512),
  units: pick<(typeof UNITS)[number]>('mm', UNITS),
  gridSize: num(10, 1, 1000),
  snapGrid: flag(true),
  snapPoints: flag(true),
  snapEdges: flag(true),
  seamAllowance: num(10, 0, 50),
  simPreset: pick<(typeof DRAPE_PRESETS)[number]>('light', DRAPE_PRESETS),
  drapeSubsteps: own(1, 40),
  drapeGravity: num(9.8, 0, 30),
  drapeThickness: own(0.1, 20),
  simDevice: pick<'auto' | 'cpu' | 'gpu'>('auto', ['auto', 'cpu', 'gpu']),
  viewToolbar: pick<(typeof TOOLBAR_EDGES)[number]>('top', TOOLBAR_EDGES),
  vpShadows: flag(true),
  vpAntialias: pick<number>(4, [0, 2, 4]),
  vpBackground: pick<'theme' | 'dark' | 'light'>('theme', ['theme', 'dark', 'light']),
  vpFloor: flag(true),
  agentsAllowed: flag(true),
  nodemodeUrl: text('http://localhost:3000', 200),
};

type Spec = typeof SPEC;
type Simple = { [K in keyof Spec]: Spec[K] extends Field<infer T> ? T : never };

export interface SavedLayout {
  layout: (typeof LAYOUTS)[number];
  ratio: number;
  drawers: string[];
  dock: { open: boolean; h: number };
}

export interface Prefs extends Simple {
  dialogValues: Record<string, Record<string, DialogValue>>;
  shortcuts: Record<string, string[]>;
  shortcutSets: Record<string, Record<string, string[]>>;
  layouts: Record<string, SavedLayout>;
}

const isRecord = (v: unknown): v is Record<string, unknown> => !!v && typeof v === 'object' && !Array.isArray(v);

export function savedLayout(v: unknown): SavedLayout | null {
  if (!isRecord(v)) return null;
  const layout = LAYOUTS.find((l) => l === v.layout);
  if (!layout) return null;
  const ratio = typeof v.ratio === 'number' && Number.isFinite(v.ratio) ? Math.min(0.85, Math.max(0.15, v.ratio)) : 0.5;
  const drawers = Array.isArray(v.drawers) ? v.drawers.filter((x): x is string => typeof x === 'string').slice(0, 16) : [];
  const dock = isRecord(v.dock) ? { open: v.dock.open === true, h: typeof v.dock.h === 'number' && Number.isFinite(v.dock.h) ? Math.min(2000, Math.max(140, v.dock.h)) : 280 } : { open: false, h: 280 };
  return { layout, ratio, drawers, dock };
}

function layoutMap(v: unknown): Prefs['layouts'] {
  const out: Prefs['layouts'] = {};
  if (!isRecord(v)) return out;
  for (const [name, raw] of Object.entries(v)) {
    const s = savedLayout(raw);
    if (s && name.trim() && Object.keys(out).length < 24) out[name.trim().slice(0, 60)] = s;
  }
  return out;
}

function dialogValues(v: unknown): Prefs['dialogValues'] {
  const out: Prefs['dialogValues'] = {};
  if (!isRecord(v)) return out;
  for (const [title, vals] of Object.entries(v)) {
    if (!isRecord(vals)) continue;
    const kept: Record<string, DialogValue> = {};
    for (const [k, x] of Object.entries(vals)) if (typeof x === 'string' || typeof x === 'boolean') kept[k] = x;
    out[title] = kept;
  }
  return out;
}

function combos(v: unknown): Record<string, string[]> {
  const out: Record<string, string[]> = {};
  if (!isRecord(v)) return out;
  for (const [id, keys] of Object.entries(v)) if (Array.isArray(keys)) out[id] = keys.filter((k): k is string => typeof k === 'string');
  return out;
}

function sets(v: unknown): Prefs['shortcutSets'] {
  const out: Prefs['shortcutSets'] = {};
  if (!isRecord(v)) return out;
  for (const [name, bindings] of Object.entries(v)) out[name] = combos(bindings);
  return out;
}

function defaults(): Prefs {
  const simple = {} as Record<string, unknown>;
  for (const [k, f] of Object.entries(SPEC)) simple[k] = (f as Field<unknown>).def;
  return { ...(simple as Simple), dialogValues: {}, shortcuts: {}, shortcutSets: {}, layouts: {} };
}

export const DEFAULT_PREFS: Prefs = defaults();

let cache: Prefs | null = null;

export function loadPrefs(): Prefs {
  if (cache) return cache;
  let raw: unknown = null;
  try { raw = JSON.parse(localStorage.getItem(PREFS_KEY) ?? 'null'); } catch { raw = null; }
  const src = carried(isRecord(raw) ? raw : {});
  const simple = {} as Record<string, unknown>;
  for (const [k, f] of Object.entries(SPEC)) simple[k] = (f as Field<unknown>).read(src[k]);
  cache = { ...(simple as Simple), dialogValues: dialogValues(src.dialogValues), shortcuts: combos(src.shortcuts), shortcutSets: sets(src.shortcutSets), layouts: layoutMap(src.layouts) };
  return cache;
}

export function sanitizePrefs(given: Record<string, unknown>): Partial<Prefs> {
  const src = carried(given);
  const out: Record<string, unknown> = {};
  for (const [k, f] of Object.entries(SPEC)) if (k in src) out[k] = (f as Field<unknown>).read(src[k]);
  return out as Partial<Prefs>;
}

export function savePrefs(p: Prefs): void {
  cache = p;
  try { localStorage.setItem(PREFS_KEY, JSON.stringify(p)); } catch { return; }
}

export function updatePrefs(patch: Partial<Prefs>): Prefs {
  const next = { ...loadPrefs(), ...patch };
  savePrefs(next);
  document.dispatchEvent(new CustomEvent(PREFS_EVENT, { detail: { keys: Object.keys(patch) } }));
  return next;
}

export function resetPrefs(): void {
  cache = null;
  try {
    for (const k of Object.keys(localStorage)) if (k.startsWith('formfabric.') || k === 'nodemode_ui_settings') localStorage.removeItem(k);
  } catch { return; }
}
