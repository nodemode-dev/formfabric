import { setClass } from '../../ui/dom';
import type { Pop } from '../viz/pop';
import type { ViewStyle } from './model';
import type { ViewLook } from './studio';
import { Toolbar } from './toolbar';

export type Preset = 'front' | 'back' | 'left' | 'right' | 'top' | 'all';

const STYLES: Array<[ViewStyle, string]> = [
  ['shaded', 'Shaded'],
  ['shaded-mesh', 'Shaded with mesh'],
  ['mesh', 'Mesh only'],
  ['panels', 'Panel colors'],
];

const PRESETS: Array<[Preset, string, string]> = [
  ['front', '1', 'Front'],
  ['back', '2', 'Back'],
  ['left', '3', 'Left'],
  ['right', '4', 'Right'],
  ['top', '5', 'Top'],
  ['all', '0', 'Frame all'],
];

const LOOKS: Array<[ViewLook, string]> = [
  ['studio', 'Studio'],
  ['hero', 'Dark studio'],
  ['outdoor', 'Outdoor'],
  ['flat', 'Plain'],
];

export interface HudHandlers {
  style(s: ViewStyle): void;
  preset(p: Preset): void;
  stats(on: boolean): void;
  look(l: ViewLook): void;
}

export class Hud {
  readonly overlay: HTMLCanvasElement;
  readonly toolbar: Toolbar;
  readonly views: Pop;
  readonly ctx: CanvasRenderingContext2D;
  private readonly styleButtons = new Map<ViewStyle, HTMLButtonElement>();
  private readonly statsButton: HTMLButtonElement;
  private readonly lookButtons = new Map<ViewLook, HTMLButtonElement>();

  constructor(pane: HTMLElement, handlers: HudHandlers, style: ViewStyle, stats: boolean, look: ViewLook) {
    this.overlay = document.createElement('canvas');
    this.overlay.className = 'ff3-overlay';
    this.ctx = this.overlay.getContext('2d') as CanvasRenderingContext2D;
    pane.append(this.overlay);
    this.toolbar = new Toolbar(pane);
    const display = this.toolbar.menu('view', 'display', 'viewDisplay', 'Display');
    display.head('Shading');
    for (const [i, [id, label]] of STYLES.entries()) this.styleButtons.set(id, display.item(label, () => handlers.style(id), undefined, `Alt+${i + 1}`));
    display.separator();
    display.head('Lighting');
    for (const [id, label] of LOOKS) this.lookButtons.set(id, display.item(label, () => handlers.look(id)));
    display.separator();
    this.statsButton = display.item('Statistics', () => handlers.stats(!this.statsButton.classList.contains('is-on')), undefined, 'Alt+0');
    this.views = this.toolbar.menu('view', 'views', 'eye', 'Views');
    for (const [id, key, label] of PRESETS) this.views.item(label, () => { this.views.close(); handlers.preset(id); }, undefined, key);
    this.views.separator();
    this.setStyle(style);
    this.setLook(look);
    this.setStats(stats);
  }

  setStyle(s: ViewStyle): void {
    for (const [id, b] of this.styleButtons) setClass(b, 'is-on', id === s);
  }

  setLook(l: ViewLook): void {
    for (const [id, b] of this.lookButtons) setClass(b, 'is-on', id === l);
  }

  setStats(on: boolean): void {
    setClass(this.statsButton, 'is-on', on);
  }

  resize(w: number, h: number, dpr: number): void {
    const bw = Math.round(w * dpr);
    const bh = Math.round(h * dpr);
    if (this.overlay.width !== bw) this.overlay.width = bw;
    if (this.overlay.height !== bh) this.overlay.height = bh;
    this.overlay.style.width = `${w}px`;
    this.overlay.style.height = `${h}px`;
  }
}
