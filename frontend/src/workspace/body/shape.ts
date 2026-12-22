import { el, q, setDisabled, setHidden, setTitle } from '../../ui/dom';
import { t } from '../../ui/i18n';
import { icon } from '../../ui/icons';
import type { Ctx } from './ctx';
import { label, repaint, selectRow, slideRow, type SelectRow, type SlideRow } from './widgets';

export const BASES: ReadonlyArray<readonly [string, string]> = [['mpfb2', 'MPFB2'], ['mhr-lod1', 'MHR'], ['mhr-lod0', 'MHR, fine mesh']];

interface SliderView {
  id: string;
  value: number;
  limited_to?: number;
}

interface ShapeReply {
  id: number;
  sliders: SliderView[];
}

type Row = readonly [id: string, name: string, hint: string, min: number, max: number];

export const SHAPE_GROUPS: ReadonlyArray<readonly [string, ReadonlyArray<Row>]> = [
  ['Body', [
    ['height', 'Height', 'Standing height, crown to floor', 145, 210],
    ['age', 'Age', 'Adult age; never below 18', 18, 90],
    ['form', 'Body form', 'Skeletal and soft-tissue proportions', -100, 100],
    ['frame', 'Frame', 'Bone width and robustness', -100, 100],
    ['fullness', 'Body fat', 'Soft tissue over the whole body', -100, 100],
    ['muscle', 'Muscle', 'Muscle mass and definition', -100, 100],
  ]],
  ['Torso', [
    ['torsoLength', 'Torso length', 'Neck base to hip, with legs adjusted to keep height', -100, 100],
    ['shoulders', 'Shoulder width', 'Clavicle span', -100, 100],
    ['shoulderSlope', 'Shoulder slope', 'Angle from neck to shoulder', -100, 100],
    ['chest', 'Chest depth', 'Rib cage front to back', -100, 100],
    ['bust', 'Bust', 'Breast volume and projection', -100, 100],
    ['waist', 'Waist', 'Waist girth', -100, 100],
    ['hips', 'Hips', 'Pelvis width', -100, 100],
    ['belly', 'Belly', 'Abdomen projection', -100, 100],
  ]],
  ['Legs', [
    ['legLength', 'Leg length', 'Hip to floor, with torso adjusted to keep height', -100, 100],
    ['thighs', 'Thighs', 'Thigh girth', -100, 100],
    ['calves', 'Calves', 'Calf girth', -100, 100],
    ['glutes', 'Glutes', 'Buttock volume and projection', -100, 100],
    ['legShape', 'Leg alignment', 'Knee alignment', -100, 100],
    ['footLength', 'Foot length', 'Heel to toe', -100, 100],
  ]],
  ['Arms', [
    ['armLength', 'Arm length', 'Shoulder to wrist', -100, 100],
    ['upperArms', 'Upper arms', 'Upper-arm girth', -100, 100],
    ['forearms', 'Forearms', 'Forearm girth', -100, 100],
    ['handSize', 'Hand size', 'Palm and finger scale', -100, 100],
    ['fingerLength', 'Finger length', 'Finger length against the palm', -100, 100],
  ]],
  ['Head and neck', [
    ['headSize', 'Head size', 'Head scale against the body', -100, 100],
    ['neckLength', 'Neck length', 'Neck base to skull', -100, 100],
    ['neckGirth', 'Neck girth', 'Neck thickness', -100, 100],
    ['faceLength', 'Face length', 'Brow to chin', -100, 100],
    ['jaw', 'Jaw width', 'Jaw width at the angle', -100, 100],
  ]],
];

export class ShapeSection {
  private readonly rows = new Map<string, { row: SlideRow; hint: string }>();
  private readonly note: HTMLElement;
  private readonly reset: HTMLButtonElement;
  private readonly base: SelectRow;
  private bodyId: number | null = null;
  private ticket = 0;

  constructor(host: HTMLElement, private readonly ctx: Ctx) {
    host.innerHTML = '<p class="ff-bd-note" data-k="note"></p>';
    this.note = q(host, '[data-k="note"]');
    label(this.note, 'Shape sliders work on library bodies made from the body pack.');
    this.base = selectRow('Base', BASES, true, (v) => void this.setBase(v));
    this.base.disable(true);
    host.appendChild(this.base.el);
    for (const [group, rows] of SHAPE_GROUPS) {
      const box = el('<div class="ff-bd-group"><p class="ff-bd-sub"></p></div>');
      label(q(box, '.ff-bd-sub'), group);
      for (const [id, name, hint, min, max] of rows) {
        const row = slideRow(name, min, max, 1, (v) => this.send({ [id]: v }));
        row.disable(true);
        box.appendChild(row.el);
        this.rows.set(id, { row, hint });
      }
      host.appendChild(box);
    }
    const actions = el('<div class="ff-bd-actions"></div>');
    this.reset = el<HTMLButtonElement>(`<button class="ff-btn" type="button" disabled>${icon('undo', 14)}<span></span></button>`);
    label(this.reset.children[1] as HTMLElement, 'Reset sliders');
    this.reset.addEventListener('click', (e) => { void this.resetAll(); if (e.detail > 0) this.reset.blur(); });
    actions.appendChild(this.reset);
    host.appendChild(actions);
    repaint(() => { for (const { row, hint } of this.rows.values()) setTitle(row.el, t(hint)); });
  }

  private async send(sliders: Record<string, number>): Promise<void> {
    const body = this.ctx.selected();
    if (body?.shaped) await this.ctx.store.run('shape.set', { id: body.id, sliders });
  }

  private async setBase(model: string): Promise<void> {
    const body = this.ctx.selected();
    if (body?.shaped && body.model !== model) await this.ctx.store.run('shape.base', { id: body.id, model });
  }

  private async resetAll(): Promise<void> {
    const body = this.ctx.selected();
    if (body?.shaped) await this.ctx.store.run('shape.reset', { id: body.id, keep: ['height', 'form', 'age'] });
  }

  update(): void {
    const body = this.ctx.selected();
    const shaped = !!body?.shaped && body.sliders !== false && this.ctx.store.has('shape.get');
    setHidden(this.note, shaped);
    setDisabled(this.reset, !shaped);
    this.base.disable(!shaped || !this.ctx.store.has('shape.base'));
    this.base.set(body?.model ?? 'mpfb2');
    for (const { row } of this.rows.values()) row.disable(!shaped);
    if (!shaped || !body) {
      this.bodyId = null;
      for (const { row } of this.rows.values()) row.set(null);
      return;
    }
    this.bodyId = body.id;
    const ticket = ++this.ticket;
    void this.ctx.store.read<ShapeReply>('shape.get', { id: body.id }).then((r) => {
      if (!r || ticket !== this.ticket || this.bodyId !== r.id) return;
      for (const s of r.sliders) this.rows.get(s.id)?.row.set(Math.round((s.limited_to ?? s.value) * 10) / 10);
    });
  }
}
