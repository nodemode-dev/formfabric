import { el, q, setDisabled, setHidden, setText } from '../../ui/dom';
import { t } from '../../ui/i18n';
import { icon } from '../../ui/icons';
import type { Ctx } from './ctx';
import type { AccessoryInfo } from './types';
import { label, packNote, patchKeyed, selectRow, titled, type SelectRow } from './widgets';

const KINDS: ReadonlyArray<readonly [string, string]> = [
  ['bracelet', 'Bracelet'], ['necklace', 'Necklace'], ['belt', 'Belt'], ['hat', 'Hat'], ['glasses', 'Glasses'],
];
const SIDES: ReadonlyArray<readonly [string, string]> = [['left', 'Left'], ['right', 'Right']];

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
    host.appendChild(actions);
    this.list = el('<div class="ff-bd-list ff-bd-list-s" data-k="worn"><p class="ff-bd-empty" data-k="empty"></p></div>');
    this.empty = q(this.list, '[data-k="empty"]');
    label(this.empty, 'No accessories.');
    host.appendChild(this.list);
    this.note = packNote(host);
  }

  private readonly list: HTMLElement;
  private readonly empty: HTMLElement;
  private readonly note: HTMLElement;

  private row(): HTMLElement {
    const node = el('<div class="ff-bd-item"><span class="ff-bd-name"></span><span class="ff-bd-tag"></span></div>');
    const del = el<HTMLButtonElement>(`<button class="cv-icon-btn ff-bd-del" type="button">${icon('delete', 16)}</button>`);
    titled(del, 'Remove');
    node.appendChild(del);
    del.addEventListener('click', (e) => {
      const id = this.shaped();
      if (id !== null) void this.ctx.store.run('attach.remove', { id, accessory: Number(node.dataset.key) });
      if (e.detail > 0) del.blur();
    });
    return node;
  }

  private paint(node: HTMLElement, a: AccessoryInfo): void {
    const kind = KINDS.find(([k]) => k === a.kind)?.[1];
    const side = /\((left|right)\)$/.exec(a.name)?.[1];
    const plain = kind && (a.name === a.kind || (side && a.name === `${a.kind} (${side})`));
    const text = plain ? (side ? `${t(kind)} (${t(side === 'left' ? 'Left' : 'Right')})` : t(kind)) : a.name;
    setText(q(node, '.ff-bd-name'), text);
    setText(q(node, '.ff-bd-tag'), a.collide ? t('Collides') : '');
  }

  private shaped(): number | null {
    const b = this.ctx.selected();
    return b?.shaped && this.ctx.store.has('attach.add') ? b.id : null;
  }

  private async add(): Promise<void> {
    const id = this.shaped();
    if (id !== null) await this.ctx.store.run('attach.add', { id, kind: this.kind.select.value, side: this.side.select.value });
  }

  update(): void {
    const off = this.shaped() === null;
    this.kind.disable(off);
    this.side.disable(off);
    for (const b of this.buttons) setDisabled(b, off);
    setHidden(this.note, !off);
    setHidden(this.list, off);
    const worn = off ? [] : this.ctx.selected()?.accessories ?? [];
    patchKeyed<AccessoryInfo>(this.list, worn, { key: (a) => String(a.accessory), create: () => this.row(), update: (n, a) => this.paint(n, a) });
    setHidden(this.empty, worn.length > 0);
  }
}
