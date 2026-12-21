import { downloadPack, fetchPacks } from '../../engine/packs';
import { el, q, setDisabled, setText } from '../../ui/dom';
import { t } from '../../ui/i18n';
import { icon } from '../../ui/icons';
import type { Ctx } from './ctx';
import { label, selectRow, type SelectRow } from './widgets';

const CLIPS: ReadonlyArray<readonly [string, string]> = [
  ['f_walk_neutral', 'f_walk_neutral'], ['f_run_neutral_01', 'f_run_neutral_01'], ['f_crouch_idle', 'f_crouch_idle'], ['f_idle_breathe_01', 'f_idle_breathe_01'],
];

type Verdict = { verdict?: string };

export class ChecksSection {
  private readonly clip: SelectRow;
  private readonly note: HTMLElement;
  private readonly get: HTMLButtonElement;
  private readonly buttons: HTMLButtonElement[] = [];
  private motion = false;
  private verdict: string | null = null;

  constructor(host: HTMLElement, private readonly ctx: Ctx) {
    this.clip = selectRow('Clip', CLIPS, false, () => undefined);
    host.appendChild(this.clip.el);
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
    this.update();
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
    if (r?.verdict) {
      this.verdict = r.verdict;
      setText(this.note, r.verdict);
    }
  }

  update(): void {
    const off = this.shaped() === null;
    this.clip.disable(off || !this.motion);
    setDisabled(this.buttons[0], off || !this.motion);
    setDisabled(this.buttons[1], off);
    setDisabled(this.buttons[2], off);
    setDisabled(this.get, this.motion);
    setText(this.note, this.verdict ?? t(this.motion ? 'Runs a clip on the body while the garment simulates.' : 'The motion check needs the motion pack.'));
  }
}
