import type { ShellDeps } from '../../shell/deps';
import { el, q, setClass, setHidden } from '../../ui/dom';
import { icon } from '../../ui/icons';
import type { DocStore } from '../doc';
import type { Selection } from '../state';
import { BodiesSection, ImportSection, LibrarySection } from './bodies';
import { CollisionSection } from './collide';
import type { Ctx } from './ctx';
import { EditorSection } from './editor';
import { LookSection, PoseLibrarySection } from './figure';
import { PlaceSection } from './place';
import { PoseSection } from './pose';
import { ShapeSection } from './shape';
import { StanceSection } from './stance';
import { setTapeMarks } from './tapemarks';
import { TapesSection } from './tapes';
import { TightSection } from './tight';
import { TissueSection } from './tissue';
import { AccessorySection } from './accessories';
import { ChecksSection } from './checks';
import { BodyStore } from './store';
import type { BodyInfo } from './types';
import { label, repaint, titled } from './widgets';

const OPEN_KEY = 'formfabric.body.open';

const SECTIONS: Array<[string, string, string]> = [
  ['bodies', 'Bodies', 'body'],
  ['library', 'Add from library', 'folder'],
  ['import', 'Import Body', 'fileIn'],
  ['editor', 'Body Editor', 'ruler'],
  ['shape', 'Body shape', 'body'],
  ['tapes', 'Tape measures', 'ruler'],
  ['pose', 'Poses', 'pose'],
  ['stance', 'Stances', 'pose'],
  ['poselib', 'Pose library', 'pose'],
  ['look', 'Hair and face', 'body'],
  ['tight', 'Tight panels', 'split'],
  ['tissue', 'Soft tissue', 'layers'],
  ['accessories', 'Accessories', 'bodyPin'],
  ['checks', 'Garment checks', 'seamCheck'],
  ['collision', 'Collision', 'layers'],
  ['place', 'Placement', 'bodyPin'],
];

const HTML =
  '<header class="ff-bd-head"><span class="ff-bd-title" data-k="title"></span><button class="cv-icon-btn" type="button" data-k="close"></button></header>' +
  '<div class="ff-bd-scroll">' +
  SECTIONS.map(([k, , ico]) => `<details class="ff-bd-sec" open data-s="${k}"><summary><span class="ff-bd-chev"></span>${icon(ico, 14)}<span data-k="h-${k}"></span></summary><div class="ff-bd-body" data-k="${k}"></div></details>`).join('') +
  '</div>';

export class BodyPanel implements Ctx {
  readonly store: BodyStore;
  private readonly drawer: HTMLElement;
  private readonly toggle: HTMLButtonElement;
  private readonly bodies: BodiesSection;
  private readonly library: LibrarySection;
  private readonly editor: EditorSection;
  private readonly shape: ShapeSection;
  private readonly tapes: TapesSection;
  private readonly pose: PoseSection;
  private readonly stance: StanceSection;
  private readonly poselib: PoseLibrarySection;
  private readonly look: LookSection;
  private readonly tight: TightSection;
  private readonly tissue: TissueSection;
  private readonly accessories: AccessorySection;
  private readonly checks: ChecksSection;
  private readonly collision: CollisionSection;
  private readonly place: PlaceSection;
  private readonly placeSec: HTMLElement;
  private isOpen = false;
  private touching = false;
  private yielding = false;

  constructor(root: HTMLElement, private readonly deps: ShellDeps, readonly doc: DocStore, readonly sel: Selection) {
    this.store = new BodyStore(deps.engine, (m) => deps.toast(m, 'error'));
    this.toggle = el<HTMLButtonElement>(`<button class="cv-icon-btn ff-bd-toggle" type="button" aria-expanded="false">${icon('body', 18)}</button>`);
    titled(this.toggle, 'Body');
    const zoom = q(root, '[data-k="zoom"]');
    zoom.parentElement?.insertBefore(this.toggle, zoom);

    this.drawer = el('<aside class="ff-body-drawer" data-k="body" hidden></aside>');
    this.drawer.innerHTML = HTML;
    q(root, '.ff-body').appendChild(this.drawer);
    for (const [k, text] of SECTIONS) label(q(this.drawer, `[data-k="h-${k}"]`), text);
    label(q(this.drawer, '[data-k="title"]'), 'Body');
    for (const c of this.drawer.querySelectorAll<HTMLElement>('.ff-bd-chev')) c.innerHTML = icon('chevronDown', 12);
    const close = q<HTMLButtonElement>(this.drawer, '[data-k="close"]');
    close.innerHTML = icon('close', 16);
    titled(close, 'Close');
    close.addEventListener('click', () => { void this.setOpen(false); });
    this.toggle.addEventListener('click', (e) => { void this.setOpen(!this.isOpen); if (e.detail > 0) this.toggle.blur(); });
    root.addEventListener('click', (e) => {
      if (this.isOpen && !this.yielding && e.target instanceof Element && e.target.closest('.ff-fb-toggle')) void this.setOpen(false);
    }, true);

    const part = (k: string): HTMLElement => q(this.drawer, `[data-k="${k}"].ff-bd-body`);
    this.bodies = new BodiesSection(part('bodies'), this);
    this.library = new LibrarySection(part('library'), this);
    new ImportSection(part('import'), this);
    this.editor = new EditorSection(part('editor'), this);
    this.shape = new ShapeSection(part('shape'), this);
    this.tapes = new TapesSection(part('tapes'), this);
    this.pose = new PoseSection(part('pose'), this);
    this.stance = new StanceSection(part('stance'), this);
    this.poselib = new PoseLibrarySection(part('poselib'), this);
    this.look = new LookSection(part('look'), this);
    this.tight = new TightSection(part('tight'), this);
    this.tissue = new TissueSection(part('tissue'), this);
    this.accessories = new AccessorySection(part('accessories'), this);
    this.checks = new ChecksSection(part('checks'), this);
    this.collision = new CollisionSection(part('collision'), this);
    this.place = new PlaceSection(part('place'), this);
    this.placeSec = q(this.drawer, '[data-s="place"]');
    setHidden(this.placeSec, true);

    this.store.onChange(() => this.render());
    doc.onChange(() => { if (this.isOpen) this.place.touch(); });
    deps.engine.onEngineChanged((e) => {
      if (e.name === 'view.units') return;
      if (e.name === 'file.new' || e.name === 'file.open' || e.name === 'sample.load') this.store.originals.clear();
      if (this.isOpen) void this.store.refresh(); else this.store.stale = true;
    });
    const touch = (): void => {
      if (this.touching || !this.isOpen) return;
      this.touching = true;
      requestAnimationFrame(() => { this.touching = false; this.place.touch(); });
    };
    document.addEventListener('pointerup', touch, true);
    document.addEventListener('keyup', touch, true);
    repaint(() => this.render());

    if (!deps.commands.get('app.body')) {
      deps.commands.add({ id: 'app.body', label: 'Body Panel', group: 'Body', icon: 'body', run: () => { void this.setOpen(!this.isOpen); }, checked: () => this.isOpen });
    }
    if (localStorage.getItem(OPEN_KEY) === '1') void this.setOpen(true);
    else setClass(this.toggle, 'is-active', false);
  }

  selected(): BodyInfo | undefined {
    return this.store.selected();
  }

  info(message: string): void {
    this.deps.toast(message, 'info');
  }

  fail(message: string): void {
    this.deps.toast(message, 'error');
  }

  async setOpen(on: boolean): Promise<void> {
    if (on === this.isOpen) return;
    this.isOpen = on;
    localStorage.setItem(OPEN_KEY, on ? '1' : '0');
    setClass(this.toggle, 'is-active', on);
    this.toggle.setAttribute('aria-expanded', String(on));
    if (on) {
      this.yielding = true;
      for (const other of document.querySelectorAll<HTMLElement>('.ff-body > aside[data-k]:not([hidden])')) {
        if (other !== this.drawer) other.querySelector<HTMLButtonElement>('[data-k="close"]')?.click();
      }
      this.yielding = false;
      if (this.store.stale || !this.store.loaded) await this.store.refresh();
      if (!this.isOpen) return;
      this.render();
    } else setTapeMarks([]);
    setHidden(this.drawer, !on);
  }

  render(): void {
    if (!this.isOpen) return;
    this.bodies.update();
    this.library.update();
    this.editor.update();
    this.shape.update();
    this.tapes.update();
    this.pose.update();
    this.stance.update();
    this.poselib.update();
    this.look.update();
    this.tight.update();
    this.tissue.update();
    this.accessories.update();
    this.checks.update();
    this.collision.update();
    setHidden(this.placeSec, !this.place.available());
    this.place.update();
  }
}
