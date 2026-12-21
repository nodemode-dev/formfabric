import { el, q, setDisabled } from '../../ui/dom';
import { icon } from '../../ui/icons';
import type { Ctx } from './ctx';
import { label, selectRow, slideRow, type SelectRow, type SlideRow } from './widgets';

export const TIGHT_REGIONS: ReadonlyArray<readonly [string, string]> = [
  ['leg_left', 'Left leg'], ['leg_right', 'Right leg'], ['arm_left', 'Left arm'], ['arm_right', 'Right arm'], ['torso', 'Torso'],
];

export class TightSection {
  private readonly region: SelectRow;
  private readonly ease: SlideRow;
  private readonly go: HTMLButtonElement;

  constructor(host: HTMLElement, private readonly ctx: Ctx) {
    this.region = selectRow('Region', TIGHT_REGIONS, true, () => this.syncEase());
    this.ease = slideRow('Ease', -40, 10, 1, () => undefined);
    this.ease.set(-20);
    host.append(this.region.el, this.ease.el);
    const actions = el('<div class="ff-bd-actions"></div>');
    this.go = el<HTMLButtonElement>(`<button class="ff-btn" type="button" disabled>${icon('split', 14)}<span></span></button>`);
    label(q(this.go, 'span:not(.icon)'), 'Cut tight panel');
    this.go.addEventListener('click', (e) => { void this.cut(); if (e.detail > 0) this.go.blur(); });
    actions.appendChild(this.go);
    host.appendChild(actions);
  }

  private syncEase(): void {
    this.ease.set(this.region.select.value === 'torso' ? -10 : -20);
  }

  private async cut(): Promise<void> {
    const body = this.ctx.selected();
    if (!body || !this.ctx.store.has('tight.cut')) return;
    const pct = Number(this.ease.input.value);
    const ease = Number.isFinite(pct) ? Math.min(10, Math.max(-40, pct)) / 100 : -0.2;
    await this.ctx.store.run('tight.cut', { body: body.id, region: this.region.select.value, ease });
  }

  update(): void {
    const off = !this.ctx.selected() || !this.ctx.store.has('tight.cut');
    this.region.disable(off);
    this.ease.disable(off);
    setDisabled(this.go, off);
  }
}
