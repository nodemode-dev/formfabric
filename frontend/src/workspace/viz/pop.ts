import { setClass, setStyleVar, setText } from '../../ui/dom';
import { onLanguage, t } from '../../ui/i18n';
import { icon } from '../../ui/icons';

export type Say = string | (() => string);

const said = (s: Say): string => (typeof s === 'string' ? t(s) : s());
const EDGE = 8;
const GAP = 6;
const ROOMY = 260;

const open = new Set<Pop>();
let wired = false;

export function closePops(): void { for (const p of [...open]) p.close(); }

export function placePops(): void { for (const p of open) p.place(); }

export function placeBy(panel: HTMLElement, anchor: HTMLElement, pane: HTMLElement): void {
  const box = pane.getBoundingClientRect();
  const from = anchor.getBoundingClientRect();
  const scale = box.width / Math.max(1, pane.offsetWidth) || 1;
  const above = (from.top - box.top) / scale - GAP - EDGE;
  const below = (box.bottom - from.bottom) / scale - GAP - EDGE;
  const up = below < Math.min(panel.scrollHeight, ROOMY) && above > below;
  setStyleVar(panel, 'max-height', `${Math.max(96, Math.floor(up ? above : below))}px`);
  setStyleVar(panel, 'left', `${Math.max(EDGE, Math.min((from.left - box.left) / scale, pane.offsetWidth - panel.offsetWidth - EDGE))}px`);
  setStyleVar(panel, 'top', up ? 'auto' : `${(from.bottom - box.top) / scale + GAP}px`);
  setStyleVar(panel, 'bottom', up ? `${(box.bottom - from.top) / scale + GAP}px` : 'auto');
}

function wire(): void {
  if (wired) return;
  wired = true;
  document.addEventListener('pointerdown', (e) => {
    const at = e.target as Node;
    for (const p of [...open]) if (!p.panel.contains(at) && !p.anchor.contains(at)) p.close();
  }, true);
  document.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape' || open.size === 0) return;
    e.preventDefault();
    closePops();
  }, true);
}

export class Pop {
  readonly slot: HTMLDivElement;
  readonly button: HTMLButtonElement;
  readonly panel: HTMLDivElement;
  anchor: HTMLElement;
  private active = false;
  private named = '';
  private readonly label: HTMLSpanElement;
  private readonly keys = new Map<HTMLElement, Say>();
  onOpen: (() => void) | null = null;

  constructor(parent: HTMLElement, private readonly bar: { pane: HTMLElement; layer: HTMLElement }, iconName: string | null, private english: Say, caret = true) {
    wire();
    this.slot = document.createElement('div');
    this.slot.className = 'ffz-slot';
    this.button = document.createElement('button');
    this.button.type = 'button';
    this.button.className = 'ff3-btn';
    this.button.setAttribute('aria-haspopup', 'menu');
    this.button.innerHTML = `${iconName ? icon(iconName, 14) : ''}<span class="ff3-l"></span>${caret ? icon('chevronDown', 10) : ''}`;
    this.anchor = this.button;
    this.label = this.button.querySelector('.ff3-l') as HTMLSpanElement;
    this.panel = document.createElement('div');
    this.panel.className = 'ffz-pop';
    this.panel.hidden = true;
    this.slot.append(this.button);
    parent.appendChild(this.slot);
    bar.layer.appendChild(this.panel);
    this.button.addEventListener('click', (e) => {
      if (this.panel.hidden) this.show(); else this.close();
      if (e.detail > 0) this.button.blur();
    });
    this.relabel();
    onLanguage(() => this.relabel());
  }

  get isOpen(): boolean {
    return !this.panel.hidden;
  }

  show(anchor: HTMLElement = this.button): void {
    if (!this.panel.hidden) return;
    for (const p of [...open]) if (p !== this) p.close();
    this.anchor = anchor;
    this.panel.hidden = false;
    open.add(this);
    this.onOpen?.();
    this.place();
    this.paint();
  }

  place(): void { placeBy(this.panel, this.anchor, this.bar.pane); }

  close(): void {
    if (this.panel.hidden) return;
    if (this.panel.contains(document.activeElement)) this.anchor.focus();
    this.panel.hidden = true;
    open.delete(this);
    this.paint();
  }

  private paint(): void {
    setClass(this.button, 'is-on', this.active || this.isOpen);
    this.button.setAttribute('aria-expanded', String(this.isOpen));
  }

  setLabel(english: string): void {
    this.english = english;
    setText(this.label, t(english));
  }

  choices(list: ReadonlyArray<readonly [string, () => string]>): (id: string) => void {
    this.label.textContent = '';
    this.label.classList.add('is-choice');
    const spans = new Map<string, HTMLElement>();
    for (const [id, name] of list) {
      const s = document.createElement('span');
      this.label.appendChild(s);
      this.text(s, name);
      spans.set(id, s);
    }
    return (id) => { for (const [k, s] of spans) setClass(s, 'is-shown', k === id); };
  }

  setActive(on: boolean): void {
    this.active = on;
    this.paint();
  }

  text(node: HTMLElement, english: Say): void {
    setText(node, said(english));
    this.keys.set(node, english);
  }

  head(english: Say): void {
    const h = document.createElement('div');
    h.className = 'ffz-head';
    this.text(h, english);
    this.panel.appendChild(h);
  }

  item(english: Say, run: () => void, iconName?: string, key?: string): HTMLButtonElement {
    const b = document.createElement('button');
    b.type = 'button';
    b.className = 'ffz-item';
    b.innerHTML = `${iconName ? icon(iconName, 14) : ''}<span class="ffz-grow"></span>${key ? '<kbd></kbd>' : ''}`;
    this.text(b.querySelector('.ffz-grow') as HTMLElement, english);
    if (key) (b.querySelector('kbd') as HTMLElement).textContent = key;
    b.addEventListener('click', (e) => { run(); if (e.detail > 0) b.blur(); });
    this.panel.appendChild(b);
    return b;
  }

  separator(): void {
    const s = document.createElement('div');
    s.className = 'ffz-sep';
    this.panel.appendChild(s);
  }

  note(english: Say): HTMLDivElement {
    const n = document.createElement('div');
    n.className = 'ffz-note';
    this.text(n, english);
    this.panel.appendChild(n);
    return n;
  }

  private relabel(): void {
    const name = said(this.english);
    if (!this.label.classList.contains('is-choice')) setText(this.label, name);
    if (this.button.title === this.named) this.button.title = name;
    this.named = name;
    for (const [node, english] of this.keys) setText(node, said(english));
  }
}
