import { el, q, setClass, setHidden, setText, setValue } from '../../ui/dom';
import { call } from '../../engine/service';
import { onLanguage, t } from '../../ui/i18n';
import { icon } from '../../ui/icons';
import { toast } from '../../ui/toast';
import { choice, word } from '../../ui/words';
import type { DocStore } from '../doc';
import { fromHex, toHex } from '../fabric/types';
import { AccessoryPreview } from './preview';
import { meshOf, type RawSolid } from './solids';
import { trimState } from './state';
import { styleOf, trimDoc, type TStyle } from './types';
import { action, label, numRow, patchKeyed, selRow, textRow, titled } from './widgets';

type Part = Record<string, unknown> & { shape: string };
interface KindInfo { kind: string; label: string; family: string; width: number; finish: string }
interface Kinds { kinds: KindInfo[]; finishes: { finish: string; color: [number, number, number] }[]; shapes: string[] }

interface Field { key: string; of: 1 | 2 | 3 | 'points2' | 'points3' | 'bool'; def: unknown }

const PLACED: Field[] = [{ key: 'at', of: 3, def: [0, 0, 0] }, { key: 'turn', of: 3, def: [0, 0, 0] }];
const WIRE: Field[] = [{ key: 'wire', of: 1, def: 1 }, { key: 'high', of: 1, def: null }];

const SHAPES: Record<string, { fields: Field[]; fresh: Part }> = {
  disc: { fields: [{ key: 'radius', of: 1, def: 7 }, { key: 'depth', of: 1, def: 3 }, { key: 'dish', of: 1, def: 0 }, { key: 'holes', of: 1, def: 0 }, { key: 'hole_radius', of: 1, def: null }, { key: 'spread', of: 1, def: null }], fresh: { shape: 'disc', radius: 7, depth: 3, dish: 0.8, holes: 4, hole_radius: 0.8, spread: 2 } },
  ball: { fields: [{ key: 'radius', of: 1, def: 5 }, { key: 'squash', of: 1, def: 1 }], fresh: { shape: 'ball', radius: 5, squash: 0.6 } },
  lathe: { fields: [{ key: 'profile', of: 'points2', def: [] }, { key: 'sides', of: 1, def: 32 }, { key: 'flat', of: 'bool', def: false }], fresh: { shape: 'lathe', profile: [[0, 0], [7, 0], [7, 2], [5, 4], [0, 5]] } },
  plate: { fields: [{ key: 'outline', of: 'points2', def: [] }, { key: 'depth', of: 1, def: 2 }, { key: 'soft', of: 1, def: 0 }], fresh: { shape: 'plate', outline: [[-8, -5], [8, -5], [8, 5], [-8, 5]], depth: 2, soft: 0.4 } },
  cuboid: { fields: [{ key: 'size', of: 3, def: [10, 6, 2] }, { key: 'round', of: 1, def: 0 }, { key: 'soft', of: 1, def: null }], fresh: { shape: 'cuboid', size: [14, 8, 2], round: 1.5 } },
  ring: { fields: [{ key: 'radius', of: 1, def: 10 }, ...WIRE], fresh: { shape: 'ring', radius: 10, wire: 1.2 } },
  loop: { fields: [{ key: 'size', of: 2, def: [20, 14] }, { key: 'round', of: 1, def: 2 }, ...WIRE], fresh: { shape: 'loop', size: [22, 15], round: 2, wire: 1.2 } },
  wire: { fields: [{ key: 'path', of: 'points3', def: [] }, ...WIRE, { key: 'closed', of: 'bool', def: false }, { key: 'smooth', of: 'bool', def: false }], fresh: { shape: 'wire', path: [[-10, 0, 1], [0, 6, 1], [10, 0, 1]], wire: 1, smooth: true } },
};

const short = (x: number): string => String(Math.round(x * 100) / 100);
const isNum = (x: unknown): x is number => typeof x === 'number' && Number.isFinite(x);

function show(v: unknown, of: Field['of']): string {
  if (v === undefined || v === null) return '';
  if (of === 1) return isNum(v) ? short(v) : '';
  if (of === 'points2' || of === 'points3') return Array.isArray(v) ? v.map((p) => (Array.isArray(p) ? p.filter(isNum).map(short).join(', ') : '')).join('; ') : '';
  return Array.isArray(v) ? v.filter(isNum).map(short).join(', ') : '';
}

function read(text: string, of: Field['of']): unknown {
  const nums = (s: string): number[] | null => { const l = s.split(/[\s,]+/).filter(Boolean).map(Number); return l.every(Number.isFinite) ? l : null; };
  if (of === 'points2' || of === 'points3') {
    const n = of === 'points2' ? 2 : 3;
    const l = text.split(/[;\n]+/).map((s) => s.trim()).filter(Boolean).map(nums);
    return l.length > 0 && l.every((p) => p !== null && p.length === n) ? l : undefined;
  }
  const l = nums(text);
  if (!l) return undefined;
  if (of === 1) return l.length === 1 ? l[0] : undefined;
  return l.length === of ? l : undefined;
}

/** The accessory maker in the Trims panel: pick a ready-made one or build one from shapes, turn it about, then add it. */
export class AccessoryMaker {
  readonly root = el('<div class="ff-tr-maker"></div>');
  private info: Kinds | null = null;
  private kind = 'button_4_hole';
  private parts: Part[] = [];
  private custom = false;
  private width = 15;
  private finish = 'resin';
  private color: [number, number, number] | null = null;
  private title = '';
  private editing: number | null = null;
  private open = false;
  private turn = 0;
  private readonly preview = new AccessoryPreview();
  private readonly pick = selRow('Accessory', [], false, (v) => { void this.choose(v); });
  private readonly nameRow = textRow('Name', (v) => { this.title = v; });
  private readonly widthRow = numRow('Width', 'mm', { min: 1, max: 300, step: 0.5 }, (v) => { this.resize(v); });
  private readonly finishRow = selRow('Finish', [], false, (v) => { this.finish = v; this.color = null; this.refresh(); });
  private readonly colorRow = el('<label class="cv-field ff-tr-row ff-tr-wide"><span class="ff-tr-label"></span><input class="cv-input cv-color" type="color"></label>');
  private readonly list = el('<div class="ff-tr-parts"></div>');
  private readonly note = el('<p class="ff-tr-note" role="status"></p>');
  private readonly shape = selRow('Shape', [], false, () => undefined);
  private readonly add = action('Add to garment', 'add', () => { void this.commit(); });
  private readonly place = action('Place on a panel', 'tButton', () => { void this.toPanel(); });
  private readonly keep = action('Save to library', 'save', () => { void this.toLibrary(); });

  constructor(private readonly doc: DocStore) {
    this.root.append(this.preview.canvas, this.note, this.pick.el, this.nameRow.el, this.widthRow.el, this.finishRow.el, this.colorRow);
    label(q(this.colorRow, 'span'), 'Color');
    const color = q<HTMLInputElement>(this.colorRow, 'input');
    color.addEventListener('input', () => { const c = fromHex(color.value, 1); this.color = [c[0], c[1], c[2]]; this.refresh(); });
    const head = el('<p class="ff-tr-sub"></p>');
    label(head, 'Parts');
    const more = el('<div class="ff-tr-pathrow"></div>');
    const addPart = el<HTMLButtonElement>(`<button class="cv-icon-btn" type="button">${icon('add', 16)}</button>`);
    titled(addPart, 'Add part');
    addPart.addEventListener('click', () => {
      this.parts.push(structuredClone(SHAPES[this.shape.select.value]?.fresh ?? SHAPES.disc.fresh));
      this.touched();
    });
    more.append(this.shape.el, addPart);
    const acts = el('<div class="ff-tr-actions"></div>');
    acts.append(this.place.el, this.add.el, this.keep.el);
    this.root.append(head, this.list, more, acts);
    for (const r of [this.pick, this.nameRow, this.widthRow, this.finishRow, this.shape]) r.disable(false);
    onLanguage(() => this.words());
  }

  setOpen(on: boolean): void {
    this.open = on;
    if (!on) return;
    if (this.info) { this.refresh(); return; }
    void call<Kinds>('accessory.kinds').then((k) => { this.info = k; this.words(); return this.choose(this.kind); }).catch(() => undefined);
  }

  /** Takes up an accessory that is in the garment, to change it. */
  edit(style: TStyle | null): void {
    const parts = style && (style.kind === 'button' || style.kind === 'trim') ? style.params.parts : undefined;
    if (!style || !Array.isArray(parts)) { this.editing = null; this.words(); return; }
    if (this.editing === style.id && JSON.stringify(parts) === JSON.stringify(this.parts)) return;
    this.editing = style.id;
    this.title = style.name;
    this.parts = structuredClone(parts) as Part[];
    this.kind = typeof style.params.accessory === 'string' ? style.params.accessory : this.kind;
    this.custom = typeof style.params.accessory !== 'string';
    this.width = isNum(style.params.width) ? style.params.width : this.width;
    this.finish = typeof style.params.finish === 'string' ? style.params.finish : this.finish;
    const c = style.params.color;
    this.color = Array.isArray(c) && c.length === 3 && c.every(isNum) ? [c[0], c[1], c[2]] : null;
    this.refresh();
  }

  private words(): void {
    const k = this.info;
    if (!k) return;
    const kinds = k.kinds.map((x) => x.kind);
    this.pick.options(k.kinds.map((x): [string, string] => { const w = choice(x.kind, kinds); return [x.kind, w === x.kind ? x.label : w]; }), false);
    const names = k.finishes.map((f) => f.finish);
    this.finishRow.options(names.map((f): [string, string] => { const w = choice(f, names); return [f, w.charAt(0).toUpperCase() + w.slice(1)]; }), false);
    this.shape.options(k.shapes.map((s): [string, string] => { const w = choice(s, k.shapes); return [s, w.charAt(0).toUpperCase() + w.slice(1)]; }), false);
    label(q(this.add.el, 'span:last-child'), this.editing === null ? 'Add to garment' : 'Apply');
  }

  private async choose(kind: string): Promise<void> {
    const got = await call<KindInfo & { parts: Part[] }>('accessory.kinds', { kind }).catch(() => null);
    if (!got) return;
    this.kind = kind;
    this.custom = false;
    this.editing = null;
    this.parts = got.parts;
    this.width = got.width;
    this.finish = got.finish;
    this.color = null;
    this.title = '';
    this.refresh();
  }

  private resize(v: number): void {
    this.width = Math.min(300, Math.max(1, v));
    this.refresh();
  }

  private touched(): void {
    this.custom = true;
    this.refresh();
  }

  private ask(): Record<string, unknown> {
    const out: Record<string, unknown> = { finish: this.finish };
    if (this.custom) out.parts = this.parts;
    else { out.kind = this.kind; out.width = this.width; }
    if (this.color) out.color = this.color;
    if (this.title) out.name = this.title;
    return out;
  }

  private refresh(): void {
    if (!this.open) return;
    this.words();
    this.pick.set(this.kind);
    this.nameRow.set(this.title);
    this.widthRow.set(this.width);
    this.widthRow.disable(this.custom);
    this.finishRow.set(this.finish);
    const own = this.info?.finishes.find((f) => f.finish === this.finish)?.color ?? [0.5, 0.5, 0.5];
    const c = this.color ?? own;
    setValue(q<HTMLInputElement>(this.colorRow, 'input'), toHex([c[0], c[1], c[2], 1]));
    this.renderParts();
    const mine = ++this.turn;
    const { name: _, ...ask } = this.ask();
    void call<{ solid: RawSolid; width: number; thickness: number; weight: number }>('accessory.mesh', ask).then((r) => {
      if (mine !== this.turn) return;
      this.preview.show(meshOf(r.solid), Math.max(r.width, r.thickness), r.thickness);
      if (this.custom) { this.width = r.width; this.widthRow.set(r.width); }
      setText(this.note, `${short(r.width)} × ${short(r.thickness)} mm · ${short(r.weight)} g`);
      setClass(this.note, 'is-bad', false);
      this.ready(true);
    }).catch((e: unknown) => {
      if (mine !== this.turn) return;
      setText(this.note, e instanceof Error ? e.message : String(e));
      setClass(this.note, 'is-bad', true);
      this.ready(false);
    });
  }

  private ready(on: boolean): void {
    for (const a of [this.add, this.place, this.keep]) a.set(!on);
  }

  private renderParts(): void {
    patchKeyed(this.list, this.parts.map((part, i) => ({ part, i })), {
      key: (r) => `${r.i}:${r.part.shape}`,
      create: (r) => this.partNode(r.part.shape),
      update: (n, r) => {
        n.dataset.i = String(r.i);
        for (const f of [...(SHAPES[r.part.shape]?.fields ?? []), ...PLACED]) {
          const input = q<HTMLInputElement>(n, `[data-f="${f.key}"]`);
          const v = r.part[f.key] ?? f.def;
          if (f.of === 'bool') { if (input.checked !== (v === true)) input.checked = v === true; } else setValue(input, show(v, f.of));
        }
      },
    });
  }

  private partNode(shape: string): HTMLElement {
    const w = choice(shape, this.info?.shapes ?? []);
    const n = el(`<details class="ff-tr-part"><summary><span class="ff-tr-chev">${icon('chevronDown', 12)}</span><span class="ff-tr-name"></span><button class="cv-icon-btn" type="button">${icon('delete', 14)}</button></summary><div class="ff-tr-group"></div></details>`);
    setText(q(n, '.ff-tr-name'), w.charAt(0).toUpperCase() + w.slice(1));
    const del = q<HTMLButtonElement>(n, 'button');
    titled(del, 'Delete');
    del.addEventListener('click', (e) => { e.preventDefault(); this.parts.splice(Number(n.dataset.i), 1); this.touched(); });
    const body = q(n, '.ff-tr-group');
    for (const f of [...(SHAPES[shape]?.fields ?? []), ...PLACED]) {
      const text = f.key === 'at' ? t('Position') : f.key === 'turn' ? t('Rotation') : word((f.key.charAt(0).toUpperCase() + f.key.slice(1)).replace('_', ' '), 'field');
      const row = el(f.of === 'bool'
        ? `<label class="cv-field cv-toggle-row ff-tr-row ff-tr-sw"><span class="ff-tr-label"></span><span class="cv-toggle"><input type="checkbox" data-f="${f.key}"><span class="cv-toggle-track"><span class="cv-toggle-knob"></span></span></span></label>`
        : `<label class="cv-field ff-tr-row ff-tr-wide"><span class="ff-tr-label"></span><input class="cv-input" type="text" inputmode="${f.of === 1 ? 'decimal' : 'text'}" spellcheck="false" autocomplete="off" data-f="${f.key}"></label>`);
      setText(q(row, '.ff-tr-label'), text);
      const input = q<HTMLInputElement>(row, 'input');
      input.addEventListener('change', () => {
        const part = this.parts[Number(n.dataset.i)];
        if (!part) return;
        if (f.of === 'bool') part[f.key] = input.checked;
        else if (input.value.trim() === '' && f.def === null) delete part[f.key];
        else {
          const v = read(input.value, f.of);
          if (v === undefined) { input.value = show(part[f.key] ?? f.def, f.of); return; }
          part[f.key] = v;
        }
        this.touched();
      });
      body.appendChild(row);
    }
    return n;
  }

  private async commit(): Promise<number | null> {
    if (this.editing !== null && styleOf(trimDoc(this.doc.garment), this.editing)) {
      const { kind: _, ...change } = this.ask();
      await this.doc.run('accessory.edit', { style: this.editing, ...change, ...(this.custom ? {} : { width: this.width }) });
      return this.editing;
    }
    const r = await this.doc.run<{ style?: number }>('accessory.create', this.ask());
    this.editing = typeof r?.style === 'number' ? r.style : null;
    this.words();
    return this.editing;
  }

  private async toPanel(): Promise<void> {
    const id = await this.commit();
    if (id === null) return;
    trimState.setPlacing(id);
    document.querySelector<HTMLButtonElement>('.ff-tool[data-id="button"]')?.click();
    toast(t('Click a panel in the pattern to place it'), 'info');
  }

  private async toLibrary(): Promise<void> {
    const id = await this.commit();
    const style = id === null ? undefined : styleOf(trimDoc(this.doc.garment), id);
    if (!style) return;
    const r = await this.doc.run('library.add', { kind: style.kind === 'trim' ? 'trim' : 'style', name: style.name.slice(0, 64), from: style.id });
    if (r !== undefined) toast(`${t('Saved')} ${style.name}`, 'info');
  }

  hide(on: boolean): void { setHidden(this.root, on); }
}
