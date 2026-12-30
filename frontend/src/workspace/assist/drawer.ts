import type { ShellDeps } from '../../shell/deps';
import { delayedIndicator, el, q, setClass, setDisabled, setHidden, setText, setValue } from '../../ui/dom';
import { icon } from '../../ui/icons';
import { language, onLanguage, t } from '../../ui/i18n';
import { label, patchKeyed, titled } from '../fabric/widgets';
import { hasCommand, onCommands } from '../viz/api';
import { AssistError, ask, cleanArgs, draftCalls, loadCatalogue, type AssistCatalogue, type ChartAnswer, type FabricAnswer, type PatternAnswer, type SizeAnswer, type ToolId } from './api';
import './icons';
import './assist.css';

const OPEN_KEY = 'formfabric.assist.open';
const TAB_KEY = 'formfabric.assist.tab';
const TABS: ReadonlyArray<readonly [ToolId, string]> = [['size', 'Size'], ['chart', 'Size chart'], ['fabric', 'Fabric'], ['pattern', 'Pattern']];
const FITS: ReadonlyArray<readonly [string, string]> = [['regular', 'Regular'], ['slim', 'Slim'], ['relaxed', 'Relaxed']];
const BUDGETS: ReadonlyArray<readonly [string, string]> = [['', 'Any'], ['low', 'Low'], ['medium', 'Medium'], ['high', 'High']];
const LETTERS = ['M', 'XXS', 'XS', 'S', 'L', 'XL', 'XXL', '3XL', '4XL', '5XL'];

type Row = { key: string; a: string; b: string };

function read(key: string): string | null {
  try { return localStorage.getItem(key); } catch { return null; }
}

function write(key: string, value: string): void {
  try { localStorage.setItem(key, value); } catch { return; }
}

function select(options: ReadonlyArray<readonly [string, string]>, translate: boolean): HTMLSelectElement {
  const s = el<HTMLSelectElement>('<select class="cv-input ff-as-input"></select>');
  for (const [value, text] of options) {
    const o = document.createElement('option');
    o.value = value;
    if (translate) label(o, text); else o.textContent = text;
    s.appendChild(o);
  }
  return s;
}

function row(key: string, control: HTMLElement, wide = false): HTMLElement {
  const r = el(`<label class="ff-as-row${wide ? ' is-wide' : ''}"><span></span></label>`);
  label(q(r, 'span'), key);
  r.appendChild(control);
  return r;
}

function num(step = '0.1'): HTMLInputElement {
  return el<HTMLInputElement>(`<input class="cv-input ff-as-input" type="number" min="0" step="${step}" inputmode="decimal">`);
}

function text(max: number): HTMLInputElement {
  return el<HTMLInputElement>(`<input class="cv-input ff-as-input" type="text" maxlength="${max}" spellcheck="false">`);
}

function button(key: string, primary = false): HTMLButtonElement {
  const b = el<HTMLButtonElement>(`<button class="cv-btn${primary ? ' cv-btn-primary' : ''} ff-as-go" type="button"></button>`);
  label(b, key);
  return b;
}

function pairs(list: HTMLElement, rows: Row[]): void {
  patchKeyed(list, rows, {
    key: (r) => r.key,
    create: () => el('<li class="ff-as-pair"><span></span><span></span></li>'),
    update: (node, r) => { setText(node.children[0], r.a); setText(node.children[1], r.b); },
  });
}

function lines(list: HTMLElement, items: readonly string[]): void {
  patchKeyed(list, items.map((s, i) => ({ key: String(i), s })), {
    key: (x) => x.key,
    create: () => el('<li></li>'),
    update: (node, x) => setText(node, x.s),
  });
}

interface Pane { form: HTMLElement; out: HTMLElement; err: HTMLElement; seq: number }

export class AssistDrawer {
  readonly drawer: HTMLElement;
  private readonly toggle: HTMLButtonElement;
  private readonly tabs = new Map<ToolId, HTMLButtonElement>();
  private readonly panes = new Map<ToolId, Pane>();
  private readonly f: Record<string, HTMLInputElement | HTMLSelectElement> = {};
  private readonly draftBtn: HTMLButtonElement;
  private readonly english: HTMLElement;
  private tab: ToolId = 'size';
  private isOpen = false;
  private yielding = false;
  private lastPattern: PatternAnswer | null = null;
  private filled = false;

  constructor(root: HTMLElement, private readonly deps: ShellDeps) {
    this.toggle = el<HTMLButtonElement>(`<button class="cv-icon-btn ff-as-toggle" type="button" aria-expanded="false">${icon('assist', 18)}</button>`);
    titled(this.toggle, 'Assistant');
    const zoom = q(root, '[data-k="zoom"]');
    zoom.parentElement?.insertBefore(this.toggle, zoom);

    this.drawer = el('<aside class="ff-as" data-k="assist" hidden></aside>');
    this.drawer.innerHTML =
      '<header class="ff-as-head"><span class="ff-as-title" data-k="title"></span><button class="cv-icon-btn" type="button" data-k="close"></button></header>' +
      `<div class="ff-as-tabs" role="tablist">${TABS.map(([id]) => `<button class="ff-as-tab" type="button" role="tab" data-tab="${id}"></button>`).join('')}</div>` +
      '<div class="ff-as-body" data-k="body"></div><p class="ff-as-foot" data-k="english"></p>';
    q(root, '.ff-body').appendChild(this.drawer);
    label(q(this.drawer, '[data-k="title"]'), 'Assistant');
    this.english = q(this.drawer, '[data-k="english"]');
    label(this.english, 'Answers are in English');
    const close = q<HTMLButtonElement>(this.drawer, '[data-k="close"]');
    close.innerHTML = icon('close', 16);
    titled(close, 'Close');
    close.addEventListener('click', () => this.setOpen(false));
    this.toggle.addEventListener('click', (e) => { this.setOpen(!this.isOpen); if (e.detail > 0) this.toggle.blur(); });
    for (const [id, key] of TABS) {
      const b = q<HTMLButtonElement>(this.drawer, `[data-tab="${id}"]`);
      label(b, key);
      this.tabs.set(id, b);
      b.addEventListener('click', () => { this.setTab(id); b.blur(); });
    }

    const body = q(this.drawer, '[data-k="body"]');
    this.draftBtn = button('Draft into garment');
    this.buildSize(body);
    this.buildChart(body);
    this.buildFabric(body);
    this.buildPattern(body);

    document.addEventListener('click', (e) => {
      if (!this.isOpen || this.yielding || !(e.target instanceof Element)) return;
      const other = e.target.closest<HTMLElement>('.ff-fb-toggle, .ff-bd-toggle, .ff-tr-toggle, .ou-toggle-btn, .ff-lib-toggle, .ff-ob-toggle');
      if (other && other !== this.toggle) this.setOpen(false);
    }, true);
    onCommands(() => this.gate());
    onLanguage(() => setHidden(this.english, language() === 'en'));
    setHidden(this.english, language() === 'en');
    deps.commands.add({ id: 'app.assist', label: 'Assistant', group: 'Window', icon: 'assist', run: () => this.setOpen(!this.isOpen), checked: () => this.isOpen });

    const saved = read(TAB_KEY);
    if (TABS.some(([id]) => id === saved)) this.tab = saved as ToolId;
    this.paintTabs();
    this.gate();
    if (read(OPEN_KEY) === '1') this.setOpen(true);
  }

  private pane(id: ToolId, parent: HTMLElement, controls: HTMLElement[], go: HTMLButtonElement, out: string, extra: HTMLElement[] = []): Pane {
    const form = el(`<section class="ff-as-pane" data-pane="${id}" role="tabpanel" hidden><div class="ff-as-form"></div><div class="ff-as-actions"></div><p class="ff-as-err" role="alert"></p><div class="ff-as-out" data-empty="1">${out}</div></section>`);
    const box = q(form, '.ff-as-form');
    for (const c of controls) box.appendChild(c);
    const actions = q(form, '.ff-as-actions');
    actions.appendChild(go);
    for (const x of extra) actions.appendChild(x);
    parent.appendChild(form);
    const p: Pane = { form, out: q(form, '.ff-as-out'), err: q(form, '.ff-as-err'), seq: 0 };
    this.panes.set(id, p);
    go.addEventListener('click', () => void this.submit(id));
    form.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target instanceof HTMLInputElement) { e.preventDefault(); void this.submit(id); } });
    return p;
  }

  private buildSize(parent: HTMLElement): void {
    const f = this.f;
    f.sizeCategory = select([['women_tops', 'women_tops']], false);
    f.sizeUnit = select([['cm', 'cm'], ['in', 'in']], false);
    f.height = num(); f.chest = num(); f.waist = num(); f.hip = num(); f.weight = num();
    f.sizeFit = select(FITS, true);
    f.sizeSystem = select([['', 'INT']], false);
    this.pane('size', parent, [row('Category', f.sizeCategory), row('Unit', f.sizeUnit), row('Height', f.height), row('Chest or bust', f.chest), row('Waist', f.waist), row('Hip', f.hip), row('Weight (kg)', f.weight), row('Garment fit', f.sizeFit), row('Size system', f.sizeSystem)], button('Find my size', true),
      '<div class="ff-as-big" data-k="big"></div><p class="ff-as-sub" data-k="sub"></p><ul class="ff-as-grid" data-k="labels"></ul><ul class="ff-as-pairs" data-k="body"></ul><ul class="ff-as-notes" data-k="notes"></ul>');
  }

  private buildChart(parent: HTMLElement): void {
    const f = this.f;
    f.chartCategory = select([['women_tops', 'women_tops']], false);
    f.chartSystem = select([['INT', 'INT']], false);
    f.chartUnit = select([['cm', 'cm'], ['in', 'in']], false);
    this.pane('chart', parent, [row('Category', f.chartCategory), row('Size system', f.chartSystem), row('Unit', f.chartUnit)], button('Show chart', true),
      '<p class="ff-as-sub" data-k="sub"></p><ul class="ff-as-chart" data-k="rows"></ul>');
  }

  private buildFabric(parent: HTMLElement): void {
    const f = this.f;
    f.fabricText = text(500);
    f.fabricText.setAttribute('list', 'ff-as-uses');
    f.budget = select(BUDGETS, true);
    const uses = el('<datalist id="ff-as-uses"></datalist>');
    const p = this.pane('fabric', parent, [row('What is it for?', f.fabricText, true), row('Budget', f.budget), uses], button('Recommend fabrics', true),
      '<p class="ff-as-sub" data-k="sub"></p><ol class="ff-as-picks" data-k="picks"></ol><ul class="ff-as-notes" data-k="notes"></ul>');
    p.form.dataset.k = 'fabric';
  }

  private buildPattern(parent: HTMLElement): void {
    const f = this.f;
    f.garment = text(300);
    f.garment.setAttribute('list', 'ff-as-garments');
    f.patSize = select(LETTERS.map((s) => [s, s] as const), false);
    f.patFit = select(FITS, true);
    f.width = num('1');
    f.width.placeholder = '150';
    f.patUnit = select([['cm', 'cm'], ['in', 'in']], false);
    const list = el('<datalist id="ff-as-garments"></datalist>');
    this.draftBtn.addEventListener('click', () => void this.draft());
    this.pane('pattern', parent, [row('What do you want to make?', f.garment, true), row('Size', f.patSize), row('Garment fit', f.patFit), row('Fabric width', f.width), row('Unit', f.patUnit), list], button('Plan it', true),
      '<div class="ff-as-sub" data-k="sub"></div><p class="ff-as-line" data-k="buy"></p><h4 class="ff-as-h" data-k="h-pieces"></h4><ul class="ff-as-pairs" data-k="pieces"></ul><h4 class="ff-as-h" data-k="h-notions"></h4><ul class="ff-as-notes" data-k="notions"></ul><h4 class="ff-as-h" data-k="h-steps"></h4><ol class="ff-as-steps" data-k="steps"></ol><ul class="ff-as-notes" data-k="notes"></ul>',
      [this.draftBtn]);
    const out = this.panes.get('pattern')!.out;
    label(q(out, '[data-k="h-pieces"]'), 'Pieces');
    label(q(out, '[data-k="h-notions"]'), 'Notions');
    label(q(out, '[data-k="h-steps"]'), 'Steps');
  }

  private async fill(): Promise<void> {
    if (this.filled) return;
    const c = await loadCatalogue();
    if (!c || this.filled) return;
    this.filled = true;
    this.options(c);
  }

  private options(c: AssistCatalogue): void {
    const put = (s: HTMLSelectElement, items: Array<[string, string]>, keep: string): void => {
      const value = s.value || keep;
      s.replaceChildren(...items.map(([v, txt]) => { const o = document.createElement('option'); o.value = v; o.textContent = txt; return o; }));
      setValue(s, items.some(([v]) => v === value) ? value : items[0]?.[0] ?? '');
    };
    const cats = c.categories.map((x) => [x.id, t(x.name ?? x.id)] as [string, string]);
    const systems = c.systems.map((x) => [x.id, `${x.id} · ${t(x.name ?? '')}`] as [string, string]);
    put(this.f.sizeCategory as HTMLSelectElement, cats, 'women_tops');
    put(this.f.chartCategory as HTMLSelectElement, cats, 'women_tops');
    put(this.f.sizeSystem as HTMLSelectElement, systems, 'INT');
    put(this.f.chartSystem as HTMLSelectElement, systems, 'INT');
    const fill = (id: string, items: Named2[]): void => {
      const dl = q(this.drawer, `#${id}`);
      dl.replaceChildren(...items.map((x) => { const o = document.createElement('option'); o.value = x.v; o.label = x.l; return o; }));
    };
    fill('ff-as-uses', c.uses.map((u) => ({ v: u.label ?? u.id, l: u.id })));
    fill('ff-as-garments', c.garments.map((g) => ({ v: g.name ?? g.id, l: `${g.category ?? ''} · ${g.difficulty ?? ''}` })));
  }

  private gate(): void {
    setDisabled(this.draftBtn, !(this.lastPattern?.draft?.length && hasCommand('pattern.rectangle')));
  }

  private paintTabs(): void {
    for (const [id, b] of this.tabs) {
      setClass(b, 'is-on', id === this.tab);
      if (b.getAttribute('aria-selected') !== String(id === this.tab)) b.setAttribute('aria-selected', String(id === this.tab));
    }
    for (const [id, p] of this.panes) setHidden(p.form, id !== this.tab);
  }

  private setTab(id: ToolId): void {
    if (id === this.tab) return;
    this.tab = id;
    write(TAB_KEY, id);
    this.paintTabs();
  }

  setOpen(on: boolean): void {
    if (on === this.isOpen) return;
    this.isOpen = on;
    write(OPEN_KEY, on ? '1' : '0');
    setClass(this.toggle, 'is-active', on);
    this.toggle.setAttribute('aria-expanded', String(on));
    if (on) {
      this.yielding = true;
      for (const other of document.querySelectorAll<HTMLElement>('.ff-body > aside[data-k]:not([hidden])')) {
        if (other !== this.drawer) other.querySelector<HTMLButtonElement>('[data-k="close"]')?.click();
      }
      this.yielding = false;
      void this.fill();
    }
    setHidden(this.drawer, !on);
  }

  private args(id: ToolId): Record<string, unknown> {
    const v = (k: string): string => this.f[k].value;
    if (id === 'size') return cleanArgs({ category: v('sizeCategory'), unit: v('sizeUnit'), height: v('height'), chest: v('chest'), waist: v('waist'), hip: v('hip'), weight: v('weight'), fit: v('sizeFit'), system: v('sizeSystem') }, ['height', 'chest', 'waist', 'hip', 'weight']);
    if (id === 'chart') return cleanArgs({ category: v('chartCategory'), system: v('chartSystem'), unit: v('chartUnit') }, []);
    if (id === 'fabric') return cleanArgs({ text: v('fabricText'), budget: v('budget') }, []);
    return cleanArgs({ garment: v('garment'), size: v('patSize'), fit: v('patFit'), fabric_width: v('width'), unit: v('patUnit') }, ['fabric_width']);
  }

  private async submit(id: ToolId): Promise<void> {
    const p = this.panes.get(id)!;
    const seq = ++p.seq;
    let args: Record<string, unknown>;
    try { args = this.args(id); } catch (err) { setText(p.err, err instanceof Error ? err.message : String(err)); return; }
    const done = delayedIndicator(() => setClass(p.out, 'is-busy', true), () => setClass(p.out, 'is-busy', false));
    try {
      const answer = await ask<unknown>(id, args);
      if (seq !== p.seq) return;
      setText(p.err, '');
      if (id === 'size') this.showSize(p.out, answer as SizeAnswer);
      else if (id === 'chart') this.showChart(p.out, answer as ChartAnswer);
      else if (id === 'fabric') this.showFabric(p.out, answer as FabricAnswer);
      else this.showPattern(p.out, answer as PatternAnswer);
      if (p.out.dataset.empty !== '0') p.out.dataset.empty = '0';
    } catch (err) {
      if (seq !== p.seq) return;
      setText(p.err, err instanceof AssistError && err.status ? err.message : `${t('The assistant could not answer')}: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      done();
    }
  }

  private showSize(out: HTMLElement, r: SizeAnswer): void {
    setText(q(out, '[data-k="big"]'), r.system && r.label && r.system !== 'INT' ? `${r.size} · ${r.system} ${r.label}` : r.size);
    setText(q(out, '[data-k="sub"]'), `${r.category_name}; ${r.decided_by} (${r.basis})${r.between ? `; ${r.size} / ${r.between}` : ''}`);
    pairs(q(out, '[data-k="labels"]'), Object.entries(r.labels).map(([k, v]) => ({ key: k, a: k, b: v })));
    pairs(q(out, '[data-k="body"]'), Object.entries(r.body).map(([k, v]) => ({ key: k, a: k, b: v })));
    lines(q(out, '[data-k="notes"]'), r.notes);
  }

  private showChart(out: HTMLElement, r: ChartAnswer): void {
    setText(q(out, '[data-k="sub"]'), `${r.category_name}; ${r.system_name}`);
    pairs(q(out, '[data-k="rows"]'), r.rows.map((x) => ({ key: x.size, a: `${x.size}  ${x.label}`, b: Object.values(x.body).join(' · ') })));
  }

  private showFabric(out: HTMLElement, r: FabricAnswer): void {
    setText(q(out, '[data-k="sub"]'), r.picks.length ? r.matched.map((m) => m.label).join(', ') : `${r.note ?? ''} ${(r.suggestions ?? []).join(', ')}`);
    patchKeyed(q(out, '[data-k="picks"]'), r.picks, {
      key: (x) => x.id,
      create: () => el('<li class="ff-as-pick"><strong></strong><span class="ff-as-why"></span><span class="ff-as-meta"></span></li>'),
      update: (node, x) => {
        setText(node.children[0], `${x.name} (${x.weight})`);
        setText(node.children[1], x.why);
        setText(node.children[2], `${x.fibre}; stretch ${x.stretch}; drape ${x.drape}; breathability ${x.breathability}/5; warmth ${x.warmth}/5; ${x.care}; cost ${x.cost}; preset ${x.preset}`);
      },
    });
    lines(q(out, '[data-k="notes"]'), [...r.matched.map((m) => `${m.label}: ${m.note}`), ...(r.also_consider?.length ? [`Also consider: ${r.also_consider.join(', ')}`] : [])]);
  }

  private showPattern(out: HTMLElement, r: PatternAnswer): void {
    this.lastPattern = r.garment ? r : null;
    const u = r.unit ?? 'cm';
    setText(q(out, '[data-k="sub"]'), r.garment ? `${r.name}; ${r.category}; ${r.difficulty}; ${r.hours} h; ${r.who} ${r.size}, ${r.fit}` : `${r.note ?? ''} ${(r.suggestions ?? []).join(', ')}`);
    setText(q(out, '[data-k="buy"]'), r.yardage ? `${r.fabric?.name ?? ''}: ${r.yardage.buy} @ ${r.yardage.fabric_width}${r.yardage.lining ? `; lining ${r.yardage.lining}` : ''}` : '');
    pairs(q(out, '[data-k="pieces"]'), (r.pieces ?? []).map((x) => ({ key: x.name, a: `${x.name} x${x.count}${x.fold ? ' (fold)' : ''}${x.grain === 'bias' ? ' (bias)' : ''}`, b: `${x.cut_width} x ${x.cut_height} ${u}` })));
    lines(q(out, '[data-k="notions"]'), [...(r.notions ?? []), ...(r.stitches ?? [])]);
    lines(q(out, '[data-k="steps"]'), r.steps ?? []);
    lines(q(out, '[data-k="notes"]'), r.notes ?? []);
    this.gate();
  }

  private async draft(): Promise<void> {
    const r = this.lastPattern;
    if (!r?.draft?.length) return;
    setDisabled(this.draftBtn, true);
    let made = 0;
    try {
      for (const c of draftCalls(r.draft)) {
        await this.deps.engine.call(c.name, c.args);
        made += 1;
      }
      this.deps.toast(t('Drafted {n} panels').replace('{n}', String(made)), 'info');
    } catch (err) {
      this.deps.toast(err instanceof Error ? err.message : String(err), 'error');
    } finally {
      this.gate();
    }
  }
}

interface Named2 { v: string; l: string }
