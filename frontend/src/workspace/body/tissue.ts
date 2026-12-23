import { el, q, setDisabled, setHidden, setText } from '../../ui/dom';
import { t } from '../../ui/i18n';
import { icon } from '../../ui/icons';
import type { Ctx } from './ctx';
import { label, packNote, selectRow, slideRow, type SelectRow, type SlideRow } from './widgets';

const GROUPS: ReadonlyArray<readonly [string, string]> = [
  ['all', 'All regions'], ['breast', 'Breasts'], ['glute', 'Glutes'], ['belly', 'Belly'], ['thigh', 'Thighs'], ['upperarm', 'Upper arms'],
];

function regions(group: string): string[] | 'all' {
  if (group === 'all') return 'all';
  if (group === 'belly') return ['belly'];
  return [`${group}_l`, `${group}_r`];
}

export class TissueSection {
  private readonly group: SelectRow;
  private readonly gravity: SlideRow;
  private readonly buttons: HTMLButtonElement[] = [];

  constructor(host: HTMLElement, private readonly ctx: Ctx) {
    this.group = selectRow('Region', GROUPS, true, () => undefined);
    this.gravity = slideRow('Gravity', 0, 2, 0.1, () => undefined);
    this.gravity.set(1);
    host.append(this.group.el, this.gravity.el);
    const actions = el('<div class="ff-bd-actions"></div>');
    const make = (key: string, ico: string, run: () => void): void => {
      const b = el<HTMLButtonElement>(`<button class="ff-btn" type="button" disabled>${icon(ico, 14)}<span></span></button>`);
      label(q(b, 'span:not(.icon)'), key);
      b.addEventListener('click', (e) => { run(); if (e.detail > 0) b.blur(); });
      actions.appendChild(b);
      this.buttons.push(b);
    };
    make('Add tissue', 'body', () => void this.add());
    make('Remove tissue', 'close', () => void this.run({ enabled: false }));
    host.appendChild(actions);
    this.state = el('<p class="ff-bd-note ff-bd-state"></p>');
    host.appendChild(this.state);
    this.note = packNote(host);
  }

  private readonly state: HTMLElement;
  private readonly note: HTMLElement;

  private stateText(): string {
    const on = this.ctx.selected()?.tissue;
    if (!on || on.length === 0) return t('No soft tissue.');
    const names = GROUPS.filter(([g]) => g !== 'all' && on.some((r) => r === g || r.startsWith(`${g}_`))).map(([, text]) => t(text));
    return t('Soft tissue on: {regions}').replace('{regions}', names.join(', '));
  }

  private shaped(): number | null {
    const b = this.ctx.selected();
    return b?.shaped && b.sliders !== false && this.ctx.store.has('tissue.set') ? b.id : null;
  }

  private async run(args: Record<string, unknown>): Promise<void> {
    const id = this.shaped();
    if (id !== null) await this.ctx.store.run('tissue.set', { id, ...args });
  }

  private async add(): Promise<void> {
    const g = Number(this.gravity.input.value);
    await this.run({ regions: regions(this.group.select.value), gravity: Number.isFinite(g) ? Math.min(2, Math.max(0, g)) : 1 });
  }

  update(): void {
    const off = this.shaped() === null;
    this.group.disable(off);
    this.gravity.disable(off);
    for (const b of this.buttons) setDisabled(b, off);
    setHidden(this.note, !off);
    setHidden(this.state, off);
    if (!off) setText(this.state, this.stateText());
  }
}
