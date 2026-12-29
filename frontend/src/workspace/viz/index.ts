import type { ScalarsFrame } from '../../engine/stream';
import { onEngineChanged } from '../../engine/service';
import { promptName } from '../../ui/dialogs';
import { setDisabled, setText, setTitle } from '../../ui/dom';
import { icon } from '../../ui/icons';
import { onLanguage, t } from '../../ui/i18n';
import type { Frame } from '../view3d/frame';
import type { Scene } from '../view3d/scene';
import type { Section, Toolbar } from '../view3d/toolbar';
import { hasCommand, missing, onCommands, refreshCommands, run } from './api';
import { Capture } from './capture';
import { FormShot } from './formshot';
import type { VizHost, WorldHit } from './host';
import { Maps } from './maps';
import { Measure } from './measure';
import { StageDrawer } from './stage';
import { Views } from './views';
import './viz.css';

export type { VizHost, WorldHit } from './host';

const SCHEMATIC_KEY = 'formfabric.schematic.path';

function button(bar: Toolbar, section: Section, id: string, iconName: string, english: string): HTMLButtonElement {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = 'ff3-btn';
  b.innerHTML = `${icon(iconName, 14)}<span class="ff3-l"></span>`;
  const span = b.querySelector('.ff3-l');
  const paint = (): void => setText(span, t(english));
  paint();
  onLanguage(paint);
  bar.button(section, id, b, iconName, english);
  return b;
}

export class VizUi {
  readonly maps: Maps;
  readonly views: Views;
  readonly measure: Measure;
  private readonly capture: Capture;
  private readonly stage: StageDrawer;
  private readonly stageButton: HTMLButtonElement;
  private readonly captureButton: HTMLButtonElement;
  private readonly schematic: HTMLButtonElement;
  private readonly formshot: FormShot;

  constructor(private readonly host: VizHost) {
    const bar = host.toolbar;
    this.views = new Views(host, host.viewsMenu);
    this.maps = new Maps(host, bar.menu('view', 'maps', 'layers', 'Maps'));
    this.measure = new Measure(host, bar.menu('view', 'measure', 'ruler', 'Measure'));
    this.stageButton = button(bar, 'view', 'stage', 'sun', 'Stage');
    this.captureButton = button(bar, 'output', 'capture', 'image', 'Capture');
    const out = bar.menu('output', 'export', 'exportFile', 'Export');
    this.schematic = out.item('Schematic', () => { out.close(); void this.exportSchematic(); }, 'download');
    out.separator();
    out.head('FormShot');
    this.formshot = new FormShot(host, out);
    this.stage = new StageDrawer(host, this.stageButton);
    this.capture = new Capture(host);
    this.captureButton.addEventListener('click', (e) => { this.capture.open(); if (e.detail > 0) this.captureButton.blur(); });
    setTitle(this.stageButton, t('Lights, environment and ground'));
    setTitle(this.captureButton, t('Snapshot, video and turntable'));
    onCommands(() => this.available());
    onEngineChanged((e) => {
      this.measure.changed(e.name);
      if (e.name === 'file.new' || e.name === 'file.open') this.maps.sync('none');
    });
    void refreshCommands();
    void this.measure.pull();
    this.docChanged();
  }

  private available(): void {
    this.maps.available();
    this.views.available();
    this.measure.available();
    this.stage.available();
    this.formshot.available();
    const ok = hasCommand('schematic.export');
    setDisabled(this.schematic, !ok);
    setTitle(this.schematic, ok ? t('Export a schematic drawing of the garment') : missing('schematic.export'));
    this.host.redraw();
  }

  docChanged(): void {
    const v = this.host.viz();
    this.maps.sync(v.map);
    this.views.update();
    this.stage.refresh();
  }

  hdriStatus(state: string): void {
    this.stage.setHdriStatus(state);
  }

  onScalars(f: ScalarsFrame): void {
    this.maps.onScalars(f);
  }

  click(hit: WorldHit | null): boolean {
    if (!this.measure.active) return false;
    this.measure.click(hit);
    return true;
  }

  draw(ctx: CanvasRenderingContext2D, f: Frame, scene: Scene, dpr: number, accent: string, ring: string): void {
    this.measure.draw(ctx, f, scene, dpr, accent, ring);
  }

  private async exportSchematic(): Promise<void> {
    const path = await promptName(t('Export a schematic drawing of the garment'), localStorage.getItem(SCHEMATIC_KEY) ?? '', t('Export'));
    if (!path) return;
    const lower = path.toLowerCase();
    const format = lower.endsWith('.pdf') ? 'pdf' : 'svg';
    if (!lower.endsWith(`.${format}`)) {
      await this.export(`${path}.svg`, 'svg');
      return;
    }
    await this.export(path, format);
  }

  private async export(path: string, format: 'svg' | 'pdf'): Promise<void> {
    localStorage.setItem(SCHEMATIC_KEY, path);
    await run('schematic.export', { path, format });
  }
}
