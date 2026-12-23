import { downloadPack, fetchPacks } from '../../engine/packs';
import { el, q, setDisabled, setText } from '../../ui/dom';
import { t } from '../../ui/i18n';
import { icon } from '../../ui/icons';
import type { Ctx } from './ctx';
import { label, PACK_BODY_NOTE, selectRow, type SelectRow } from './widgets';

const CATEGORIES: ReadonlyArray<readonly [string, string]> = [
  ['walk', 'Walking'], ['run', 'Running'], ['idle', 'Idle'], ['sit', 'Sitting'], ['stand', 'Standing'], ['turn', 'Turning'],
  ['gesture', 'Gestures'], ['talk', 'Talking'], ['react', 'Reactions'], ['pick', 'Picking up'], ['other', 'Other'],
];

const VERDICTS: Record<string, string> = {
  hair_inside: "Some hair ends up inside the garment or the body; the garment's collar or the hair length may need a change.",
  hair_clear: 'The hair stays outside the garment and the body.',
  motion_through: 'The garment passes into the body during the clip; try a finer simulation preset, more ease or a lower skin offset.',
  motion_slides: 'The garment stays outside the body but slides more than 40 mm over the skin (95th percentile); it rides up or twists in this motion.',
  motion_holds: 'The garment stays outside the body and on its place through the clip.',
};

type Verdict = { verdict?: string; verdict_code?: string };
type Clips = { clips?: Array<{ name: string; category: string }> };

export function clipLabel(name: string): string {
  const words = name.replace(/^[fm]_/, '').split('_').filter((w) => w.length > 0);
  const text = words.join(' ');
  return text ? text[0].toUpperCase() + text.slice(1) : name;
}

export class ChecksSection {
  private readonly category: SelectRow;
  private readonly clip: SelectRow;
  private readonly note: HTMLElement;
  private readonly get: HTMLButtonElement;
  private readonly buttons: HTMLButtonElement[] = [];
  private motion = false;
  private verdict: string | null = null;
  private listed: Array<{ name: string; category: string }> = [];

  constructor(host: HTMLElement, private readonly ctx: Ctx) {
    this.category = selectRow('Category', CATEGORIES, true, () => this.fillClips());
    this.clip = selectRow('Clip', [], false, () => undefined);
    host.append(this.category.el, this.clip.el);
    const actions = el('<div class="ff-bd-actions"></div>');
    const make = (key: string, ico: string, run: () => void): HTMLButtonElement => {
      const b = el<HTMLButtonElement>(`<button class="ff-btn" type="button" disabled>${icon(ico, 14)}<span></span></button>`);
      label(q(b, 'span:not(.icon)'), key);
      b.addEventListener('click', (e) => { run(); if (e.detail > 0) b.blur(); });
      actions.appendChild(b);
      return b;
    };
    this.buttons.push(make('Motion check', 'simPlay', () => void this.check('motion.check', { clip: this.clip.select.value })));
    this.buttons.push(make('Hair check', 'body', () => void this.check('hair.check', {})));
    this.buttons.push(make('Clear hair', 'close', () => void this.check('hair.clear', {})));
    this.get = make('Download motion pack', 'download', () => void this.download());
    host.appendChild(actions);
    this.note = el('<p class="ff-bd-note"></p>');
    setText(this.note, t('The motion check needs the motion pack.'));
    host.appendChild(this.note);
    void this.refreshPack();
  }

  private shaped(): number | null {
    const b = this.ctx.selected();
    return b?.shaped && this.ctx.store.has('motion.check') ? b.id : null;
  }

  private async refreshPack(): Promise<void> {
    try {
      const p = (await fetchPacks()).packs.find((x) => x.id === 'motion');
      this.motion = !!p?.present;
      if (p?.download.state === 'running') window.setTimeout(() => void this.refreshPack(), 700);
    } catch { this.motion = false; }
    if (this.motion && this.listed.length === 0 && this.ctx.store.has('motion.list')) {
      const r = await this.ctx.store.read<Clips>('motion.list', { limit: 1000 });
      this.listed = r?.clips ?? [];
      this.fillClips();
    }
    this.update();
  }

  private fillClips(): void {
    const cat = this.category.select.value;
    const items = this.listed.filter((c) => c.category === cat).map((c) => [c.name, clipLabel(c.name)] as const);
    this.clip.options(items, false);
    if (!items.some(([v]) => v === this.clip.select.value) && items.length) this.clip.set((items.find(([v]) => v.endsWith('_neutral')) ?? items[0])[0]);
  }

  private async download(): Promise<void> {
    try {
      await downloadPack('motion');
    } catch (err) { setText(this.note, err instanceof Error ? err.message : String(err)); }
    void this.refreshPack();
  }

  private async check(name: string, args: Record<string, unknown>): Promise<void> {
    const id = this.shaped();
    if (id === null) return;
    const r = await this.ctx.store.run<Verdict>(name, { id, ...args });
    const text = r?.verdict_code ? VERDICTS[r.verdict_code] : r?.verdict;
    if (text) {
      this.verdict = text;
      setText(this.note, t(text));
    }
  }

  update(): void {
    const off = this.shaped() === null;
    this.category.disable(off || !this.motion);
    this.clip.disable(off || !this.motion || this.clip.select.options.length === 0);
    setDisabled(this.buttons[0], off || !this.motion);
    setDisabled(this.buttons[1], off);
    setDisabled(this.buttons[2], off);
    setDisabled(this.get, this.motion);
    setText(this.note, off ? t(PACK_BODY_NOTE) : t(this.verdict ?? (this.motion ? 'Runs a clip on the body while the garment simulates.' : 'The motion check needs the motion pack.')));
  }
}
