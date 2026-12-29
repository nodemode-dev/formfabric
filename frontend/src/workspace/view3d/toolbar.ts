import { setAttr, setClass, setHidden, setStyleVar, setTitle } from '../../ui/dom';
import { onLanguage, t } from '../../ui/i18n';
import { icon } from '../../ui/icons';
import { PREFS_EVENT, loadPrefs } from '../../ui/prefs';
import { UI_SCALE_EVENT } from '../../ui/ui-scale';
import { Pop, closePops, placePops, type Say } from '../viz/pop';
import './toolbar.css';

export type Section = 'drape' | 'cloth' | 'view' | 'output';

const SECTIONS: readonly Section[] = ['drape', 'cloth', 'view', 'output'];

const STEPS: ReadonlyArray<readonly [string, 'icon' | 'menu' | 'more']> = [
  ['capture', 'icon'], ['export', 'icon'], ['stage', 'icon'], ['measure', 'icon'], ['maps', 'icon'], ['views', 'icon'], ['display', 'icon'],
  ['cloth', 'menu'],
  ['export', 'more'], ['capture', 'more'], ['stage', 'more'], ['measure', 'more'], ['maps', 'more'], ['drape', 'icon'], ['cloth', 'more'], ['apply', 'more'],
  ['views', 'more'], ['gear', 'more'], ['display', 'more'], ['step', 'more'], ['reset', 'more'], ['quality', 'more'],
];

const KEY = 'formfabric.view3d.toolbar';
const EDGE = 8;
const SNAP = 28;
const CENTER = 12;
const SLOP = 4;
const NUDGE = 0.05;

interface Spot { edge: 'top' | 'bottom' | 'free'; x: number; y: number }
interface Item { el: HTMLElement; menu: HTMLElement | null; row: HTMLElement }

const unit = (v: unknown): number => (typeof v === 'number' && Number.isFinite(v) ? Math.min(1, Math.max(0, v)) : 0.5);

function savedSpot(): Spot | null {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? 'null') as Partial<Spot> | null;
    if (!v || (v.edge !== 'top' && v.edge !== 'bottom' && v.edge !== 'free')) return null;
    return { edge: v.edge, x: unit(v.x), y: unit(v.y) };
  } catch { return null; }
}

function keepSpot(spot: Spot | null): void {
  try {
    if (spot) localStorage.setItem(KEY, JSON.stringify(spot)); else localStorage.removeItem(KEY);
  } catch { return; }
}

export class Toolbar {
  readonly root = document.createElement('div');
  readonly under = document.createElement('div');
  readonly layer = document.createElement('div');
  readonly read = document.createElement('div');
  lift = 0;
  private readonly bar = document.createElement('div');
  private readonly grip = document.createElement('button');
  private readonly tail = document.createElement('div');
  private readonly more: Pop;
  private readonly sections = new Map<Section, HTMLElement>();
  private readonly items = new Map<string, Item>();
  private readonly mirrors: Array<[HTMLButtonElement, HTMLButtonElement]> = [];
  private readonly movedFns = new Set<() => void>();
  private widths: number[] = [];
  private readWidth = 0;
  private level = -1;
  private spot: Spot | null = savedSpot();
  private drag: { dx: number; dy: number; x: number; y: number; moved: boolean } | null = null;
  private queued = 0;

  constructor(readonly pane: HTMLElement) {
    this.root.className = 'ff3-dock';
    this.bar.className = 'ff3-tools';
    this.bar.setAttribute('role', 'toolbar');
    this.under.className = 'ff3-under';
    this.layer.className = 'ff3-pops';
    this.read.className = 'ff3-read is-empty';
    this.grip.type = 'button';
    this.grip.className = 'ff3-grip';
    this.grip.innerHTML = icon('grip', 12);
    this.bar.append(this.grip);
    for (const id of SECTIONS) {
      const s = document.createElement('div');
      s.className = 'ff3-sec';
      this.sections.set(id, s);
      this.bar.append(s);
    }
    this.tail.className = 'ff3-sec';
    this.more = new Pop(this.tail, this, 'more3', 'More', false);
    setClass(this.more.slot, 'is-icon', true);
    this.more.onOpen = () => this.syncMirrors();
    this.bar.append(this.tail);
    this.root.append(this.bar, this.read, this.under);
    pane.append(this.root, this.layer);
    this.wireGrip();
    this.titles();
    onLanguage(() => { this.titles(); queueMicrotask(() => this.remeasure()); });
    new ResizeObserver(() => this.fit()).observe(pane);
    new MutationObserver(() => this.lay()).observe(pane, { attributes: true, attributeFilter: ['class'] });
    document.addEventListener(PREFS_EVENT, (e) => {
      const keys = (e as CustomEvent<{ keys?: string[] }>).detail?.keys ?? [];
      if (keys.includes('viewToolbar')) this.put(null);
      if (keys.includes('uiFontSize')) this.soon();
    });
    document.addEventListener(UI_SCALE_EVENT, () => this.soon());
    void document.fonts?.ready.then(() => this.soon());
  }

  button(section: Section, id: string, el: HTMLButtonElement, iconName: string, label: Say): void {
    this.sections.get(section)?.append(el);
    this.mirrors.push([this.row(id, el, null, iconName, label, () => el.click()), el]);
  }

  menu(section: Section, id: string, iconName: string | null, label: Say): Pop {
    const pop = new Pop(this.sections.get(section) as HTMLElement, this, iconName, label);
    this.mirrors.push([this.row(id, pop.slot, null, iconName ?? 'settings', label, () => pop.show(this.more.button)), pop.button]);
    return pop;
  }

  tools(section: Section, id: string, el: HTMLElement, iconName: string, label: Say, buttons: ReadonlyArray<readonly [HTMLButtonElement, string, Say]>): Pop {
    const home = this.sections.get(section) as HTMLElement;
    home.append(el);
    const pop = new Pop(home, this, iconName, label);
    setClass(pop.slot, 'is-icon', true);
    setHidden(pop.slot, true);
    for (const [source, sign, name] of buttons) this.mirrors.push([pop.item(name, () => { pop.close(); source.click(); }, sign), source]);
    pop.onOpen = () => this.syncMirrors();
    this.mirrors.push([this.row(id, el, pop.slot, iconName, label, () => pop.show(this.more.button)), pop.button]);
    return pop;
  }

  anchor(id: string): HTMLElement {
    const item = this.items.get(id);
    return item && !item.el.hidden ? item.el : this.more.button;
  }

  onMoved(fn: () => void): void { this.movedFns.add(fn); }

  ready(): void { this.remeasure(); }

  private row(id: string, el: HTMLElement, menu: HTMLElement | null, iconName: string, label: Say, run: () => void): HTMLButtonElement {
    const row = this.more.item(label, () => { this.more.close(); run(); }, iconName);
    setHidden(row, true);
    this.items.set(id, { el, menu, row });
    return row;
  }

  private syncMirrors(): void {
    for (const [line, source] of this.mirrors) {
      if (line.disabled !== source.disabled) line.disabled = source.disabled;
      setClass(line, 'is-on', source.classList.contains('is-on'));
      setTitle(line, source.title);
    }
  }

  private titles(): void {
    setAttr(this.bar, 'aria-label', t('3D View toolbar'));
    setTitle(this.grip, t('Drag to move the toolbar. Double-click to put it back.'));
    setAttr(this.grip, 'aria-label', this.grip.title);
    setTitle(this.more.button, t('More'));
  }

  private soon(): void {
    if (this.queued) return;
    this.queued = requestAnimationFrame(() => { this.queued = 0; this.remeasure(); });
  }

  private remeasure(): void {
    this.widths = [];
    this.fit();
  }

  private apply(level: number): void {
    const done = new Set(STEPS.slice(0, level).map(([id, to]) => `${id} ${to}`));
    let packed = false;
    for (const [id, item] of this.items) {
      const gone = done.has(`${id} more`);
      const folded = item.menu !== null && done.has(`${id} menu`);
      if (!item.menu) setClass(item.el, 'is-icon', done.has(`${id} icon`));
      setHidden(item.el, gone || folded);
      if (item.menu) setHidden(item.menu, gone || !folded);
      setHidden(item.row, !gone);
      packed ||= gone;
    }
    for (const s of this.sections.values()) setHidden(s, !Array.from(s.children).some((c) => !(c as HTMLElement).hidden));
    setHidden(this.tail, !packed);
    this.level = level;
  }

  private fit(): void {
    const w = this.pane.clientWidth;
    if (w === 0) return;
    if (this.widths.length === 0) {
      for (let i = 0; i <= STEPS.length; i++) { this.apply(i); this.widths.push(this.bar.offsetWidth); }
      setHidden(this.read, false);
      this.readWidth = this.read.offsetWidth;
    }
    const room = w - 2 * EDGE;
    const at = this.widths.findIndex((x) => x <= room);
    const level = at < 0 ? STEPS.length : at;
    if (level !== this.level) this.apply(level);
    setStyleVar(this.root, '--ff3-room', `${room}px`);
    this.lay();
  }

  private slack(): { x: number; y: number } {
    const covered = parseFloat(getComputedStyle(this.pane).getPropertyValue('--ff-an-lift')) || 0;
    return {
      x: Math.max(0, this.pane.clientWidth - 2 * EDGE - this.widths[this.level]),
      y: Math.max(0, this.pane.clientHeight - covered - 2 * EDGE - this.bar.offsetHeight),
    };
  }

  private now(): Spot { return this.spot ?? { edge: loadPrefs().viewToolbar, x: 0.5, y: 0 }; }

  private lay(): void {
    if (this.pane.clientWidth === 0 || this.widths.length === 0) return;
    const spot = this.now();
    const free = this.slack();
    const left = Math.round(EDGE + spot.x * free.x);
    const down = spot.edge === 'top' ? 0 : spot.edge === 'bottom' ? free.y : spot.y * free.y;
    setStyleVar(this.root, 'left', `${left}px`);
    setStyleVar(this.root, 'top', `${Math.round(EDGE + down)}px`);
    setHidden(this.read, left + this.widths[this.level] + 6 + this.readWidth > this.pane.clientWidth - EDGE);
    setClass(this.root, 'is-up', spot.edge !== 'top' && down > free.y / 2);
    const lift = spot.edge === 'bottom' ? this.bar.offsetHeight + EDGE : 0;
    if (lift !== this.lift) {
      this.lift = lift;
      setStyleVar(this.pane, '--ff-bar-lift', `${lift}px`);
    }
    placePops();
    for (const fn of this.movedFns) fn();
  }

  private put(spot: Spot | null): void {
    this.spot = spot;
    keepSpot(spot);
    this.lay();
  }

  private point(e: PointerEvent): { x: number; y: number } {
    const p = this.pane.getBoundingClientRect();
    const scale = p.width / Math.max(1, this.pane.offsetWidth) || 1;
    return { x: (e.clientX - p.left) / scale, y: (e.clientY - p.top) / scale };
  }

  private settle(s: Spot): Spot {
    const free = this.slack();
    const down = s.y * free.y;
    const edge = down <= SNAP ? 'top' : free.y - down <= SNAP ? 'bottom' : 'free';
    return { edge, x: Math.abs(s.x - 0.5) * free.x <= CENTER ? 0.5 : s.x, y: s.y };
  }

  private wireGrip(): void {
    const g = this.grip;
    g.addEventListener('pointerdown', (e) => {
      if (e.button !== 0 || this.widths.length === 0) return;
      closePops();
      g.setPointerCapture(e.pointerId);
      const p = this.point(e);
      this.drag = { dx: p.x - this.root.offsetLeft, dy: p.y - this.root.offsetTop, x: p.x, y: p.y, moved: false };
    });
    g.addEventListener('pointermove', (e) => {
      const d = this.drag;
      if (!d) return;
      const p = this.point(e);
      if (!d.moved && Math.hypot(p.x - d.x, p.y - d.y) < SLOP) return;
      d.moved = true;
      setClass(this.root, 'is-drag', true);
      const free = this.slack();
      this.spot = { edge: 'free', x: free.x > 0 ? unit((p.x - d.dx - EDGE) / free.x) : 0.5, y: free.y > 0 ? unit((p.y - d.dy - EDGE) / free.y) : 0 };
      this.lay();
    });
    const drop = (): void => {
      const moved = this.drag?.moved === true;
      this.drag = null;
      setClass(this.root, 'is-drag', false);
      if (moved && this.spot) this.put(this.settle(this.spot));
    };
    g.addEventListener('pointerup', drop);
    g.addEventListener('pointercancel', drop);
    g.addEventListener('dblclick', () => this.put(null));
    g.addEventListener('keydown', (e) => {
      const s = this.now();
      if (e.key === 'ArrowUp') this.put({ ...s, edge: 'top' });
      else if (e.key === 'ArrowDown') this.put({ ...s, edge: 'bottom' });
      else if (e.key === 'ArrowLeft') this.put({ ...s, x: unit(s.x - NUDGE) });
      else if (e.key === 'ArrowRight') this.put({ ...s, x: unit(s.x + NUDGE) });
      else if (e.key === 'Home') this.put(null);
      else return;
      e.preventDefault();
      e.stopPropagation();
    });
  }
}
