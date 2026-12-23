import { el, q, setDisabled, setHidden } from '../../ui/dom';
import { icon } from '../../ui/icons';
import type { Ctx } from './ctx';
import { label, packNote, selectRow, slideRow, type SelectRow, type SlideRow } from './widgets';

export const STANCES: ReadonlyArray<readonly [string, string]> = [
  ['none', 'None'], ['a_pose', 'A-pose'], ['t_pose', 'T-pose'], ['relaxed', 'Relaxed'], ['attention', 'Attention'], ['contrapposto', 'Contrapposto'],
  ['hands_on_hips', 'Hands on hips'], ['arms_crossed', 'Arms crossed'], ['hands_clasped_front', 'Hands clasped in front'], ['hands_behind_back', 'Hands behind the back'],
  ['walk_contact', 'Walk: contact'], ['walk_down', 'Walk: down'], ['walk_passing', 'Walk: passing'], ['walk_up', 'Walk: up'], ['stride', 'Stride'],
  ['seated_chair', 'Seated on a chair'], ['seated_floor', 'Seated on the floor'], ['seated_cross_legged', 'Seated cross-legged'], ['kneeling', 'Kneeling'],
  ['kneeling_one_knee', 'Kneeling on one knee'], ['squat', 'Squat'], ['reach_up', 'Reaching up'], ['arms_up', 'Arms raised'], ['wave', 'Waving'], ['thinking', 'Thinking'],
];

const HIP_STEP_MM = 20;

export class StanceSection {
  private readonly pick: SelectRow;
  private readonly amount: SlideRow;
  private readonly buttons: HTMLButtonElement[] = [];

  constructor(host: HTMLElement, private readonly ctx: Ctx) {
    this.pick = selectRow('Stance', STANCES, true, () => void this.send());
    this.amount = slideRow('Amount', 0, 1.5, 0.05, () => void this.send());
    this.amount.set(1);
    host.append(this.pick.el, this.amount.el);
    const actions = el('<div class="ff-bd-actions"></div>');
    const make = (key: string, ico: string, run: () => void): void => {
      const b = el<HTMLButtonElement>(`<button class="ff-btn" type="button" disabled>${icon(ico, 14)}<span></span></button>`);
      label(q(b, 'span:not(.icon)'), key);
      b.addEventListener('click', (e) => { run(); if (e.detail > 0) b.blur(); });
      actions.appendChild(b);
      this.buttons.push(b);
    };
    make('Plant feet', 'body', () => void this.run('body.plant', {}));
    make('Lower hips', 'chevronDown', () => void this.run('body.hip_drag', { by: [0, -HIP_STEP_MM, 0] }));
    make('Raise hips', 'chevronUp', () => void this.run('body.hip_drag', { by: [0, HIP_STEP_MM, 0] }));
    host.appendChild(actions);
    this.note = packNote(host);
  }

  private readonly note: HTMLElement;

  private shaped(): number | null {
    const b = this.ctx.selected();
    return b?.shaped && this.ctx.store.has('body.stance') ? b.id : null;
  }

  private async run(name: string, args: Record<string, unknown>): Promise<void> {
    const id = this.shaped();
    if (id !== null) await this.ctx.store.run(name, { id, ...args });
  }

  private async send(): Promise<void> {
    const amount = Number(this.amount.input.value);
    await this.run('body.stance', { name: this.pick.select.value, amount: Number.isFinite(amount) ? Math.min(1.5, Math.max(0, amount)) : 1 });
  }

  update(): void {
    const id = this.shaped();
    this.pick.disable(id === null);
    this.amount.disable(id === null);
    for (const b of this.buttons) setDisabled(b, id === null);
    setHidden(this.note, id !== null);
    const stance = this.ctx.selected()?.stance;
    this.pick.set(stance?.name ?? 'none');
    if (stance) this.amount.set(stance.amount);
  }
}
