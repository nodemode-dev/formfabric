import { el } from '../../ui/dom';
import { titled } from './widgets';
import { OrbitCamera } from '../view3d/camera';
import { Frame } from '../view3d/frame';
import { SolidGL } from '../view3d/solidgl';
import type { SolidMesh } from './solids';

const AT = new Float32Array([1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0]);

/** A small view of one accessory that turns as it is dragged. Its size is fixed, so nothing moves when it is drawn. */
export class AccessoryPreview {
  readonly canvas = el<HTMLCanvasElement>('<canvas class="ff-tr-preview" width="640" height="360" tabindex="0"></canvas>');
  private gl: WebGL2RenderingContext | null = null;
  private solids: SolidGL | null = null;
  private readonly cam = new OrbitCamera();
  private readonly frame = new Frame();
  private mesh: SolidMesh | null = null;
  private queued = false;

  constructor() {
    this.cam.yaw = -0.5;
    this.cam.pitch = 0.55;
    titled(this.canvas, 'Drag to turn');
    this.canvas.addEventListener('pointerdown', (e) => { this.canvas.setPointerCapture(e.pointerId); });
    this.canvas.addEventListener('pointermove', (e) => {
      if (!this.canvas.hasPointerCapture(e.pointerId)) return;
      this.spin(e.movementX * 0.01, e.movementY * 0.01);
    });
    this.canvas.addEventListener('keydown', (e) => {
      const d = ({ ArrowLeft: [-0.2, 0], ArrowRight: [0.2, 0], ArrowUp: [0, -0.2], ArrowDown: [0, 0.2] } as Record<string, [number, number]>)[e.key];
      if (!d) return;
      e.preventDefault();
      this.spin(d[0], d[1]);
    });
  }

  private spin(yaw: number, pitch: number): void {
    this.cam.yaw -= yaw;
    this.cam.pitch = Math.max(-1.5, Math.min(1.5, this.cam.pitch + pitch));
    this.redraw();
  }

  show(mesh: SolidMesh, size: number, high: number): void {
    this.mesh = mesh;
    this.cam.target = [0, 0, high / 2];
    this.cam.distance = Math.max(size, 2) * 1.9;
    this.redraw();
  }

  private redraw(): void {
    if (this.queued) return;
    this.queued = true;
    requestAnimationFrame(() => { this.queued = false; this.draw(); });
  }

  private draw(): void {
    if (!this.mesh) return;
    if (!this.gl) {
      this.gl = this.canvas.getContext('webgl2', { alpha: true, antialias: true, premultipliedAlpha: false });
      if (!this.gl) return;
      this.solids = new SolidGL(this.gl);
    }
    const gl = this.gl;
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    this.frame.update(this.cam, this.canvas.width, this.canvas.height);
    this.solids?.sync({ draws: [{ mesh: this.mesh, at: AT, count: 1 }], ribbons: [] });
    this.solids?.draw(this.frame);
  }
}
