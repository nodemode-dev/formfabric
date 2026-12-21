import { el, q, setDisabled } from '../../ui/dom';
import { icon } from '../../ui/icons';
import type { Ctx } from './ctx';
import { label, selectRow, type SelectRow } from './widgets';

const KINDS: ReadonlyArray<readonly [string, string]> = [
  ['bracelet', 'Bracelet'], ['necklace', 'Necklace'], ['belt', 'Belt'], ['hat', 'Hat'], ['glasses', 'Glasses'],
];
const SIDES: ReadonlyArray<readonly [string, string]> = [['left', 'Left'], ['right', 'Right']];

type Listed = { accessories?: Array<{ accessory: number }> };

export class AccessorySection {
  private readonly kind: SelectRow;
  private readonly side: SelectRow;
  private readonly buttons: HTMLButtonElement[] = [];

  constructor(host: HTMLElement, private readonly ctx: Ctx) {
    this.kind = selectRow('Kind', KINDS, true, () => undefined);
    this.side = selectRow('Side', SIDES, true, () => undefined);
    host.append(this.kind.el, this.side.el);
    const actions = el('<div class="ff-bd-actions"></div>');
    const make = (key: string, ico: string, run: () => void): void => {
      const b = el<HTMLButtonElement>(`<button class="ff-btn" type="button" disabled>${icon(ico, 14)}<span></span></button>`);
      label(q(b, 'span:not(.icon)'), key);
      b.addEventListener('click', (e) => { run(); if (e.detail > 0) b.blur(); });
      actions.appendChild(b);
      this.buttons.push(b);
    };
    make('Add accessory', 'bodyPin', () => void this.add());
    make('Remove accessory', 'close', () => void this.removeLast());
    host.appendChild(actions);
  }

  private shaped(): number | null {
    const b = this.ctx.selected();
    return b?.shaped && this.ctx.store.has('attach.add') ? b.id : null;
  }

  private async add(): Promise<void> {
    const id = this.shaped();
    if (id !== null) await this.ctx.store.run('attach.add', { id, kind: this.kind.select.value, side: this.side.select.value });
  }

  private async removeLast(): Promise<void> {
    const id = this.shaped();
    if (id === null) return;
    const list = await this.ctx.store.read<Listed>('attach.list', { id });
    const last = list?.accessories?.at(-1);
    if (last) await this.ctx.store.run('attach.remove', { id, accessory: last.accessory });
  }

  update(): void {
    const off = this.shaped() === null;
    this.kind.disable(off);
    this.side.disable(off);
    for (const b of this.buttons) setDisabled(b, off);
  }
}
