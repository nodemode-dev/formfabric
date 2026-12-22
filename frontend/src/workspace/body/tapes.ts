import { el, q, setAttr, setClass, setDisabled, setText, setValue } from '../../ui/dom';
import { t } from '../../ui/i18n';
import { icon } from '../../ui/icons';
import type { Ctx } from './ctx';
import { setTapeMarks, type TapeLine } from './tapemarks';
import { label, titled } from './widgets';

interface TapeView {
  name: string;
  label: string;
  value: number;
  pinned?: number;
  residual?: number;
  points?: Array<[number, number, number]>;
}

interface TapesReply {
  id: number;
  posed: boolean;
  tapes: TapeView[];
}

const TAPES: ReadonlyArray<readonly [string, string]> = [
  ['height', 'Height'],
  ['shoulder_width', 'Shoulder width'],
  ['inseam', 'Inseam'],
  ['shoulder_height', 'Shoulder height'],
  ['neck', 'Neck girth'],
  ['chest', 'Chest girth'],
  ['waist', 'Waist girth'],
  ['hip', 'Hip girth'],
  ['arm_length', 'Arm length'],
  ['upper_arm', 'Upper arm girth'],
  ['thigh', 'Thigh girth'],
  ['calf', 'Calf girth'],
  ['wrist', 'Wrist girth'],
  ['head', 'Head girth'],
];

const head = '<div class="ff-bd-mrow ff-bd-mhead"><span data-k="h-t"></span><span data-k="h-now"></span><span data-k="h-target"></span><span></span></div>';

export class TapesSection {
  private readonly rows = new Map<string, { now: HTMLElement; input: HTMLInputElement; pin: HTMLButtonElement }>();
  private readonly note: HTMLElement;
  private readonly show: HTMLButtonElement;
  private readonly clear: HTMLButtonElement;
  private showing = false;
  private ticket = 0;
  private last: TapesReply | null = null;

  constructor(host: HTMLElement, private readonly ctx: Ctx) {
    host.innerHTML = `<p class="ff-bd-note" data-k="note"></p><div class="ff-bd-table" data-k="table">${head}</div><div class="ff-bd-actions"></div>`;
    this.note = q(host, '[data-k="note"]');
    label(this.note, 'Pinned tapes hold while the sliders move.');
    label(q(host, '[data-k="h-t"]'), 'Tape measures');
    label(q(host, '[data-k="h-now"]'), 'Current');
    label(q(host, '[data-k="h-target"]'), 'Target');
    const table = q(host, '[data-k="table"]');
    for (const [key, text] of TAPES) {
      const row = el(`<label class="ff-bd-mrow"><span data-k="n"></span><span class="ff-bd-now" data-k="now"></span><input class="cv-input ff-bd-num" type="number" min="50" max="5000" step="1" disabled><button class="cv-icon-btn ff-bd-pin" type="button" aria-pressed="false" disabled>${icon('lock', 14)}</button></label>`);
      label(q(row, '[data-k="n"]'), text);
      const input = q<HTMLInputElement>(row, 'input');
      const pin = q<HTMLButtonElement>(row, 'button');
      titled(pin, 'Pin');
      input.addEventListener('change', () => {
        const v = Number(input.value);
        if (input.value.trim() !== '' && Number.isFinite(v)) void this.pin({ [key]: v });
      });
      pin.addEventListener('click', (e) => {
        e.preventDefault();
        const tape = this.last?.tapes.find((x) => x.name === key);
        if (!tape) return;
        if (tape.pinned !== undefined) void this.unpin([key]); else void this.pin({ [key]: Math.round(tape.value * 10) / 10 });
        if (e.detail > 0) pin.blur();
      });
      this.rows.set(key, { now: q(row, '[data-k="now"]'), input, pin });
      table.appendChild(row);
    }
    const actions = q(host, '.ff-bd-actions');
    this.show = el<HTMLButtonElement>(`<button class="ff-btn ff-bd-toggle" type="button" aria-pressed="false" disabled>${icon('ruler', 14)}<span></span></button>`);
    label(this.show.children[1] as HTMLElement, 'Show tapes');
    this.clear = el<HTMLButtonElement>(`<button class="ff-btn" type="button" disabled>${icon('unlock', 14)}<span></span></button>`);
    label(this.clear.children[1] as HTMLElement, 'Unpin all');
    this.show.addEventListener('click', (e) => { this.showing = !this.showing; this.paintShow(); if (e.detail > 0) this.show.blur(); });
    this.clear.addEventListener('click', (e) => { void this.unpin([]); if (e.detail > 0) this.clear.blur(); });
    actions.append(this.show, this.clear);
  }

  private body(): number | null {
    const b = this.ctx.selected();
    return b?.shaped && b.sliders !== false && this.ctx.store.has('shape.tapes') ? b.id : null;
  }

  private async pin(tapes: Record<string, number>): Promise<void> {
    const id = this.body();
    if (id !== null) await this.ctx.store.run('shape.pin', { id, tapes });
  }

  private async unpin(tapes: string[]): Promise<void> {
    const id = this.body();
    if (id !== null) await this.ctx.store.run('shape.unpin', tapes.length ? { id, tapes } : { id });
  }

  private paintShow(): void {
    setClass(this.show, 'is-on', this.showing);
    setAttr(this.show, 'aria-pressed', String(this.showing));
    const r = this.last;
    if (!this.showing || !r) { setTapeMarks([]); return; }
    const lines: TapeLine[] = r.tapes.map((x) => ({ name: x.name, label: t(TAPES.find(([k]) => k === x.name)?.[1] ?? x.label), value: x.value, pinned: x.pinned !== undefined, points: x.points ?? [] }));
    setTapeMarks(lines);
  }

  update(): void {
    const id = this.body();
    setDisabled(this.show, id === null);
    for (const r of this.rows.values()) { r.input.disabled = id === null; setDisabled(r.pin, id === null); }
    if (id === null) {
      this.last = null;
      setDisabled(this.clear, true);
      for (const r of this.rows.values()) { setText(r.now, '-'); setValue(r.input, ''); }
      this.paintShow();
      return;
    }
    const ticket = ++this.ticket;
    void this.ctx.store.read<TapesReply>('shape.tapes', { id, lines: true }).then((r) => {
      if (!r || ticket !== this.ticket) return;
      this.last = r;
      let any = false;
      for (const tape of r.tapes) {
        const row = this.rows.get(tape.name);
        if (!row) continue;
        const pinned = tape.pinned !== undefined;
        any ||= pinned;
        setText(row.now, tape.value.toFixed(1));
        setValue(row.input, pinned ? (tape.pinned as number).toFixed(1) : '');
        setClass(row.pin, 'is-on', pinned);
        setAttr(row.pin, 'aria-pressed', String(pinned));
        const tip = pinned && tape.residual !== undefined ? `${t('Pinned')} (${tape.residual >= 0 ? '+' : ''}${tape.residual.toFixed(1)} mm)` : t('Pin');
        if (row.pin.title !== tip) row.pin.title = tip;
      }
      setDisabled(this.clear, !any);
      this.paintShow();
    });
  }
}
