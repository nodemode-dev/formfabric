import type { SolidFrame, SolidMesh } from '../trims/solids';
import type { Frame } from './frame';

const VS = `#version 300 es
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aNrm;
layout(location = 2) in vec2 aMat;
layout(location = 3) in vec3 aCol;
layout(location = 4) in vec3 aX;
layout(location = 5) in vec3 aY;
layout(location = 6) in vec3 aZ;
layout(location = 7) in vec3 aAt;
uniform mat4 uVP;
uniform mat4 uView;
uniform vec4 uTape;
out vec3 vN;
out vec3 vP;
out vec3 vC;
out vec2 vM;
void main() {
  bool tape = uTape.a > 0.5;
  vec3 p = tape ? aPos : aAt + aX * aPos.x + aY * aPos.y + aZ * aPos.z;
  vec3 n = tape ? aNrm : aX * aNrm.x + aY * aNrm.y + aZ * aNrm.z;
  gl_Position = uVP * vec4(p, 1.0);
  gl_Position.z -= 0.0004 * gl_Position.w;
  vN = mat3(uView) * n;
  vP = (uView * vec4(p, 1.0)).xyz;
  vC = tape ? uTape.rgb : aCol;
  vM = tape ? vec2(0.0, 0.9) : aMat;
}`;

const FS = `#version 300 es
precision highp float;
in vec3 vN;
in vec3 vP;
in vec3 vC;
in vec2 vM;
out vec4 outColor;
vec3 room(vec3 d, float rough) {
  float up = smoothstep(-0.45 - rough, 0.5 + rough, d.y);
  vec3 c = mix(vec3(0.2, 0.19, 0.18), vec3(0.95, 0.98, 1.02), up);
  float window = smoothstep(0.93 - rough * 0.35, 0.985, dot(d, normalize(vec3(-0.45, 0.62, 0.64))));
  float second = smoothstep(0.9 - rough * 0.35, 0.99, dot(d, normalize(vec3(0.7, 0.25, 0.55))));
  return c + window * (1.7 - rough) + second * (0.6 - rough * 0.4);
}
void main() {
  vec3 v = normalize(-vP);
  vec3 n = normalize(vN);
  if (dot(n, v) < 0.0) n = -n;
  vec3 key = normalize(vec3(-0.45, 0.65, 0.62));
  float metal = vM.x;
  float rough = vM.y;
  vec3 base = pow(vC, vec3(2.2));
  vec3 f0 = mix(vec3(0.04), base, metal);
  vec3 f = f0 + (1.0 - f0) * pow(1.0 - max(dot(n, v), 0.0), 5.0) * (1.0 - rough * 0.8);
  vec3 diffuse = base * (1.0 - metal) * (0.34 + 0.72 * max(dot(n, key), 0.0));
  vec3 lit = diffuse + f * room(reflect(-v, n), rough * 0.6);
  outColor = vec4(pow(clamp(lit, 0.0, 1.0), vec3(1.0 / 2.2)), 1.0);
}`;

interface Gpu { vao: WebGLVertexArrayObject | null; at: WebGLBuffer | null; buffers: (WebGLBuffer | null)[]; count: number; bytes: number; copies: number; used: boolean }

/** Draws solid hardware on the cloth: one mesh a shape, one set of directions a copy. */
export class SolidGL {
  private readonly prog: WebGLProgram;
  private readonly uVP: WebGLUniformLocation | null;
  private readonly uView: WebGLUniformLocation | null;
  private readonly uTape: WebGLUniformLocation | null;
  private readonly meshes = new Map<SolidMesh, Gpu[]>();
  private readonly tape: { vao: WebGLVertexArrayObject | null; buf: WebGLBuffer | null; count: number; color: [number, number, number]; bytes: number }[] = [];
  private tapes = 0;

  constructor(private readonly gl: WebGL2RenderingContext) {
    const prog = gl.createProgram() as WebGLProgram;
    for (const [type, src] of [[gl.VERTEX_SHADER, VS], [gl.FRAGMENT_SHADER, FS]] as const) {
      const sh = gl.createShader(type) as WebGLShader;
      gl.shaderSource(sh, src);
      gl.compileShader(sh);
      if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(sh) ?? 'shader');
      gl.attachShader(prog, sh);
    }
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(prog) ?? 'link');
    this.prog = prog;
    this.uVP = gl.getUniformLocation(prog, 'uVP');
    this.uView = gl.getUniformLocation(prog, 'uView');
    this.uTape = gl.getUniformLocation(prog, 'uTape');
  }

  private attribute(at: number, size: number, stride: number, offset: number, divisor: number): void {
    const gl = this.gl;
    gl.enableVertexAttribArray(at);
    gl.vertexAttribPointer(at, size, gl.FLOAT, false, stride, offset);
    gl.vertexAttribDivisor(at, divisor);
  }

  private upload(mesh: SolidMesh): Gpu {
    const gl = this.gl;
    const vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
    const corners = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, corners);
    gl.bufferData(gl.ARRAY_BUFFER, mesh.corners, gl.STATIC_DRAW);
    this.attribute(0, 3, 32, 0, 0);
    this.attribute(1, 3, 32, 12, 0);
    this.attribute(2, 2, 32, 24, 0);
    const colors = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, colors);
    gl.bufferData(gl.ARRAY_BUFFER, mesh.colors, gl.STATIC_DRAW);
    this.attribute(3, 3, 0, 0, 0);
    const at = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, at);
    for (let k = 0; k < 4; k++) this.attribute(4 + k, 3, 48, k * 12, 1);
    const indices = gl.createBuffer();
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, indices);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, mesh.indices, gl.STATIC_DRAW);
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    return { vao, at, buffers: [corners, colors, at, indices], count: mesh.indices.length, bytes: 0, copies: 0, used: false };
  }

  private fill(buf: WebGLBuffer | null, data: Float32Array, bytes: number): number {
    const gl = this.gl;
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    if (data.byteLength > bytes) gl.bufferData(gl.ARRAY_BUFFER, data, gl.DYNAMIC_DRAW);
    else gl.bufferSubData(gl.ARRAY_BUFFER, 0, data);
    gl.bindBuffer(gl.ARRAY_BUFFER, null);
    return Math.max(bytes, data.byteLength);
  }

  sync(frame: SolidFrame): void {
    for (const list of this.meshes.values()) for (const g of list) g.used = false;
    for (const d of frame.draws) {
      let list = this.meshes.get(d.mesh);
      if (!list) { list = []; this.meshes.set(d.mesh, list); }
      let g = list.find((x) => !x.used);
      if (!g) { g = this.upload(d.mesh); list.push(g); }
      g.used = true;
      g.copies = d.count;
      g.bytes = this.fill(g.at, d.at, g.bytes);
    }
    for (const [mesh, list] of this.meshes) {
      if (list.some((g) => g.used)) continue;
      for (const g of list) { g.buffers.forEach((b) => this.gl.deleteBuffer(b)); this.gl.deleteVertexArray(g.vao); }
      this.meshes.delete(mesh);
    }
    this.tapes = frame.ribbons.length;
    frame.ribbons.forEach((r, i) => {
      const gl = this.gl;
      if (!this.tape[i]) {
        const t = { vao: gl.createVertexArray(), buf: gl.createBuffer(), count: 0, color: r.color, bytes: 0 };
        gl.bindVertexArray(t.vao);
        gl.bindBuffer(gl.ARRAY_BUFFER, t.buf);
        this.attribute(0, 3, 24, 0, 0);
        this.attribute(1, 3, 24, 12, 0);
        gl.bindVertexArray(null);
        this.tape[i] = t;
      }
      const t = this.tape[i];
      t.count = r.count;
      t.color = r.color;
      t.bytes = this.fill(t.buf, r.at, t.bytes);
    });
  }

  draw(f: Frame): void {
    if (this.meshes.size === 0 && this.tapes === 0) return;
    const gl = this.gl;
    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    gl.disable(gl.CULL_FACE);
    gl.useProgram(this.prog);
    gl.uniformMatrix4fv(this.uVP, false, f.vp);
    gl.uniformMatrix4fv(this.uView, false, f.view);
    for (const t of this.tape.slice(0, this.tapes)) {
      gl.uniform4f(this.uTape, t.color[0], t.color[1], t.color[2], 1);
      gl.bindVertexArray(t.vao);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, t.count);
    }
    gl.uniform4f(this.uTape, 0, 0, 0, 0);
    for (const list of this.meshes.values()) {
      for (const g of list) {
        if (!g.used) continue;
        gl.bindVertexArray(g.vao);
        gl.drawElementsInstanced(gl.TRIANGLES, g.count, gl.UNSIGNED_INT, 0, g.copies);
      }
    }
    gl.bindVertexArray(null);
    gl.disable(gl.DEPTH_TEST);
  }
}
