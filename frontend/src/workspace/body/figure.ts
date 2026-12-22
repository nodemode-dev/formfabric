import { downloadPack, fetchPacks, removePack, type PackInfo } from '../../engine/packs';
import { el, q, setDisabled, setHidden, setText } from '../../ui/dom';
import { t } from '../../ui/i18n';
import { icon } from '../../ui/icons';
import type { Ctx } from './ctx';
import type { BodyLook, LibraryPoseInfo } from './types';
import { label, packNote, patchKeyed, repaint, selectRow, slideRow, toggleField, type SelectRow, type SlideRow, type ToggleField } from './widgets';

type Style = { id: string; name: string };
type Looks = { installed: boolean; styles?: { hair: Style[]; brows: Style[]; lashes: Style[] }; look?: BodyLook | null };
type Poses = { poses: Array<{ id: string; name: string; category: string; available: boolean | null }>; credit: string };

const KINDS = [['hair', 'Hair'], ['brows', 'Brows'], ['lashes', 'Lashes']] as const;
const TONES = [['depth', 'Depth'], ['red', 'Red'], ['grey', 'Grey']] as const;

const EXTRA: Record<string, string> = {
  basemeshes: 'Blender bodies',
  groom: 'Hair, brows and lashes',
  poses: 'Pose library',
};

/** Counts pack changes, so sections that list a pack's contents read them again. */
const packs = { version: 0 };

export class PackList {
  private readonly list: HTMLElement;
  private packs: PackInfo[] = [];
  private poll = 0;

  constructor(host: HTMLElement, private readonly ctx: Ctx) {
    this.list = el('<div class="ff-bd-list ff-bd-list-s"></div>');
    host.appendChild(this.list);
    repaint(() => this.paint());
    void this.refresh();
  }

  private async refresh(): Promise<void> {
    const before = this.packs.filter((p) => p.present).length;
    try {
      this.packs = (await fetchPacks()).packs.filter((p) => p.id in EXTRA);
    } catch { return; }
    this.paint();
    window.clearTimeout(this.poll);
    if (this.packs.some((p) => p.download.state === 'running')) this.poll = window.setTimeout(() => void this.refresh(), 700);
    else if (before !== this.packs.filter((p) => p.present).length) { packs.version++; void this.ctx.store.refresh(); }
  }

  private paint(): void {
    patchKeyed<PackInfo>(this.list, this.packs, {
      key: (p) => p.id,
      create: (p) => {
        const node = el(`<div class="ff-bd-item"><span class="ff-bd-name"></span><span class="ff-bd-tag"></span><button class="cv-icon-btn ff-bd-add" type="button"><span data-k="get">${icon('download', 16)}</span><span data-k="drop" hidden>${icon('delete', 16)}</span></button></div>`);
        q(node, 'button').addEventListener('click', (e) => { void this.toggle(p.id); if (e.detail > 0) (e.currentTarget as HTMLElement).blur(); });
        return node;
      },
      update: (n, p) => {
        const job = p.download;
        const running = job.state === 'running';
        setText(q(n, '.ff-bd-name'), t(EXTRA[p.id]));
        setText(q(n, '.ff-bd-tag'), running ? `${Math.floor((100 * job.done) / Math.max(1, job.total))}%` : job.state === 'failed' && job.error ? job.error : p.present ? t('Installed') : `${Math.max(1, Math.round(p.bytes / 1048576))} MB`);
        const go = q<HTMLButtonElement>(n, 'button');
        const s = t(p.present ? 'Remove' : 'Download');
        if (go.title !== s) go.title = s;
        go.setAttribute('aria-label', `${s}: ${t(EXTRA[p.id])}`);
        setHidden(q(go, '[data-k="get"]'), p.present);
        setHidden(q(go, '[data-k="drop"]'), !p.present);
        setDisabled(go, running);
      },
    });
  }

  private async toggle(id: string): Promise<void> {
    try {
      if (this.packs.find((p) => p.id === id)?.present) await removePack(id);
      else await downloadPack(id);
    } catch (err) { this.ctx.fail(err instanceof Error ? err.message : String(err)); }
    await this.refresh();
  }
}

export class LookSection {
  private readonly picks: SelectRow[];
  private readonly tones: SlideRow[];
  private readonly show: ToggleField;
  private readonly note: HTMLElement;
  private readonly need: HTMLElement;
  private asked = '';
  private installed = false;

  constructor(host: HTMLElement, private readonly ctx: Ctx) {
    this.show = toggleField('Show hair', (on) => void this.send({ show_hair: on }));
    this.picks = KINDS.map(([k, text]) => selectRow(text, [], false, (v) => void this.send({ [k]: v })));
    this.tones = TONES.map(([k, text]) => slideRow(text, 0, 100, 1, (v) => void this.send({ [k]: Math.min(100, Math.max(0, v)) })));
    host.append(this.show.el, ...this.picks.map((p) => p.el), ...this.tones.map((s) => s.el));
    this.need = el('<p class="ff-bd-note"></p>');
    label(this.need, 'Hairstyles come with the hair pack: add it under Add from library.');
    host.appendChild(this.need);
    this.note = packNote(host);
  }

  private id(): number | null {
    const b = this.ctx.selected();
    return b?.shaped && this.ctx.store.has('body.look') ? b.id : null;
  }

  private async send(args: Record<string, unknown>): Promise<void> {
    const id = this.id();
    if (id !== null) await this.ctx.store.run('body.look', { id, ...args });
  }

  private async load(id: number): Promise<void> {
    const r = await this.ctx.store.read<Looks>('body.looks', { id });
    this.installed = !!r?.installed;
    KINDS.forEach(([k], i) => this.picks[i].options([['', t('None')], ...(r?.styles?.[k] ?? []).map((s) => [s.id, s.name] as const)], false));
    this.update();
  }

  update(): void {
    const id = this.id();
    const key = id === null ? '' : `${id}:${packs.version}`;
    if (key !== this.asked) {
      this.asked = key;
      if (id !== null) void this.load(id);
    }
    const look = this.ctx.selected()?.look;
    const off = id === null;
    this.show.input.disabled = off;
    this.show.set(look?.show_hair ?? true);
    KINDS.forEach(([k], i) => { this.picks[i].disable(off || !this.installed); this.picks[i].set(look?.[k] ?? ''); });
    TONES.forEach(([k], i) => { this.tones[i].disable(off || !this.installed); this.tones[i].set(look ? Math.round(look[k] * 100) : null); });
    setHidden(this.need, off || this.installed);
    setHidden(this.note, !off);
  }
}

export class PoseLibrarySection {
  private readonly full: SelectRow;
  private readonly hands: SelectRow;
  private readonly amount: SlideRow;
  private readonly mirrored: ToggleField;
  private readonly credit: HTMLElement;
  private readonly note: HTMLElement;
  private asked = '';
  private installed = false;

  constructor(host: HTMLElement, private readonly ctx: Ctx) {
    this.full = selectRow('Full pose', [], false, (v) => void this.send('full', v));
    this.hands = selectRow('Hands', [], false, (v) => void this.send('hands', v));
    this.amount = slideRow('Amount', 0, 100, 1, () => void this.again());
    this.amount.set(100);
    this.mirrored = toggleField('Mirrored', () => void this.again());
    host.append(this.full.el, this.hands.el, this.amount.el, this.mirrored.el);
    this.credit = el('<p class="ff-bd-note ff-bd-credit"></p>');
    host.appendChild(this.credit);
    this.note = packNote(host);
  }

  private id(): number | null {
    const b = this.ctx.selected();
    return b?.shaped && this.ctx.store.has('body.library_pose') ? b.id : null;
  }

  private worn(kind: 'full' | 'hands'): LibraryPoseInfo | null {
    return this.ctx.selected()?.library_pose?.[kind] ?? null;
  }

  private async send(kind: 'full' | 'hands', pose: string): Promise<void> {
    const id = this.id();
    if (id === null) return;
    const old = this.worn(kind)?.id;
    if (!pose && !old) return;
    const v = Number(this.amount.input.value);
    const amount = pose ? (Number.isFinite(v) ? Math.min(100, Math.max(0, v)) : 100) : 0;
    await this.ctx.store.run('body.library_pose', { id, pose: pose || old, amount, mirrored: kind === 'full' && this.mirrored.input.checked });
  }

  private async again(): Promise<void> {
    if (this.full.select.value) await this.send('full', this.full.select.value);
    else if (this.hands.select.value) await this.send('hands', this.hands.select.value);
  }

  private async load(id: number): Promise<void> {
    const have = (await fetchPacks().catch(() => null))?.packs.some((p) => p.id === 'poses' && p.present) ?? false;
    const r = have ? await this.ctx.store.read<Poses>('body.library_poses', { id }) : null;
    this.installed = !!r;
    const of = (c: string): Array<readonly [string, string]> => [['', t('None')], ...(r?.poses ?? []).filter((p) => p.category === c && p.available !== false).map((p) => [p.id, p.name] as const)];
    this.full.options(of('full'), false);
    this.hands.options(of('hands'), false);
    setText(this.credit, r ? r.credit : t('The pose library is a pack of its own: add it under Add from library.'));
    this.update();
  }

  update(): void {
    const id = this.id();
    const key = id === null ? '' : `${id}:${packs.version}`;
    if (key !== this.asked) {
      this.asked = key;
      if (id !== null) void this.load(id);
    }
    const off = id === null || !this.installed;
    for (const c of [this.full, this.hands, this.amount]) c.disable(off);
    this.mirrored.input.disabled = off;
    const worn = this.worn('full') ?? this.worn('hands');
    this.full.set(this.worn('full')?.id ?? '');
    this.hands.set(this.worn('hands')?.id ?? '');
    if (worn) this.amount.set(Math.round(worn.amount * 100));
    this.mirrored.set(this.worn('full')?.mirrored ?? this.mirrored.input.checked);
    setHidden(this.credit, id === null);
    setHidden(this.note, id !== null);
  }
}
