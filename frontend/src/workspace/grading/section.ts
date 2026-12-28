import '../trims/trims.css';
import type { GradeNews } from '../../engine/events';
import { el } from '../../ui/dom';
import { language, onLanguage, t } from '../../ui/i18n';
import type { DocStore } from '../doc';
import { label } from '../fabric/widgets';
import type { Selection } from '../state';
import { action, numRow, outRow, selRow, toggleRow } from '../trims/widgets';
import type { GradeRule } from '../types';

const MEASURES: Array<[string, string]> = [
  ['waist', 'Waist girth'], ['hip', 'Hip girth'], ['chest', 'Chest girth'], ['thigh', 'Thigh girth'], ['neck', 'Neck girth'],
  ['shoulder_width', 'Shoulder width'], ['arm_length', 'Arm length'], ['inseam', 'Inseam'], ['height', 'Height'],
];

const measureName = (m: string): string => t(MEASURES.find(([k]) => k === m)?.[1] ?? m);

export function gradeNotices(news: GradeNews[]): string[] {
  const named = (state: GradeNews['state']): string => news.filter((r) => r.state === state).map((r) => `${measureName(r.measure)} (${r.panel_name ?? r.panel})`).join(', ');
  const unfit = named('unfit'), removed = named('removed');
  return [
    unfit && t('These grade rules no longer fit their panel and are left out: {rules}').replace('{rules}', () => unfit),
    removed && t('Grade rules removed with their panel: {rules}').replace('{rules}', () => removed),
  ].filter((x) => x !== '');
}

export class GradeSection {
  private readonly host = el<HTMLElement>('<div class="ff-tr-host"></div>');
  private readonly head = el<HTMLElement>('<header class="ff-ins-sub"><span></span></header>');
  private readonly body = el<HTMLElement>('<div class="ff-tr-col"></div>');
  private readonly measure;
  private readonly fraction;
  private readonly add;
  private readonly rules;
  private readonly remove;
  private readonly apply;
  private readonly auto;
  private shown = '';

  constructor(root: HTMLElement, private readonly doc: DocStore, private readonly sel: Selection) {
    label(this.head.firstElementChild as HTMLElement, 'Grading');
    this.measure = selRow('Measurement', MEASURES, true, () => undefined);
    this.fraction = numRow('Fraction', '', { min: -4, max: 4, step: 0.05 }, () => undefined);
    this.add = action('Add rule from selected points', 'add', () => void this.addRule());
    this.rules = outRow('Rules on this panel');
    this.rules.el.classList.add('ff-tr-stack');
    this.remove = action('Remove rule', 'delete', () => void this.removeRule());
    this.apply = action('Grade to body', null, () => void this.doc.run('grade.apply', {}));
    this.auto = toggleRow('Regrade automatically', (on) => void this.doc.run('grade.auto', { on }));
    this.fraction.set(0.25);
    this.body.append(this.measure.el, this.fraction.el, this.add.el, this.rules.el, this.remove.el, this.apply.el, this.auto.el);
    this.host.append(this.head, this.body);
    root.appendChild(this.host);
    doc.onChange(() => this.update());
    onLanguage(() => { this.shown = ''; this.update(); });
    this.update();
  }

  private panel(): number | null {
    if (this.sel.pts) return this.sel.pts.panel;
    return this.sel.panels.size === 1 ? [...this.sel.panels][0] : null;
  }

  private async addRule(): Promise<void> {
    const pts = this.sel.pts;
    if (!pts || pts.idx.length === 0) return;
    const fraction = Number(this.fraction.input.value);
    await this.doc.run('grade.rule_add', { panel: pts.panel, points: pts.idx, measure: this.measure.select.value, fraction: Number.isFinite(fraction) ? fraction : 0.25 });
  }

  private async removeRule(): Promise<void> {
    const mine = this.mine();
    const last = mine.find((r) => r.unfit) ?? mine[mine.length - 1];
    if (last) await this.doc.run('grade.rule_remove', { id: last.id });
  }

  private mine(): GradeRule[] {
    const id = this.panel();
    return (this.doc.garment.grade?.rules ?? []).filter((r) => r.panel === id);
  }

  update(): void {
    const grade = this.doc.garment.grade;
    const id = this.panel();
    const key = JSON.stringify([grade, id, this.sel.pts?.idx.length ?? 0]);
    if (key === this.shown) return;
    this.shown = key;
    const mine = this.mine();
    const lang = language();
    const num = (v: number): string => { try { return new Intl.NumberFormat(lang, { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(v); } catch { return v.toFixed(2); } };
    const axis = (a: string): string => t(a === 'y' ? 'lengthwise' : 'across');
    this.rules.set(mine.length ? mine.map((r) => `${measureName(r.measure)}, ${axis(r.axis)}, ${num(r.fraction)} (${r.unfit ? t('no longer fits') : r.points.join(', ')})`).join('; ') : '-');
    this.measure.disable(id === null);
    this.fraction.disable(id === null);
    this.add.set(!this.sel.pts || this.sel.pts.idx.length === 0);
    this.remove.set(mine.length === 0);
    const any = (grade?.rules.length ?? 0) > 0;
    this.apply.set(!any);
    this.auto.disable(!any);
    this.auto.set(grade?.auto === true);
  }
}
