import { sizeOf } from './look';
import { WHOLE, type Place } from './view';

const FS = `#version 300 es
precision highp float;precision highp sampler3D;in vec2 v;out vec4 o;uniform sampler2D t;uniform sampler3D lut;uniform float n,sharp;uniform vec2 px;uniform vec3 mx,my;
float Y(vec2 p){return dot(texture(t,p).rgb,vec3(.2126,.7152,.0722));}
void main(){vec2 q=vec2(dot(mx,vec3(v,1)),dot(my,vec3(v,1)));vec3 c=texture(t,q).rgb;
if(sharp>0.)c+=(Y(q)-(Y(q+vec2(px.x,0))+Y(q-vec2(px.x,0))+Y(q+vec2(0,px.y))+Y(q-vec2(0,px.y)))/4.)*sharp*1.6;
if(n>0.)c=texture(lut,clamp(c,0.,1.)*(n-1.)/n+.5/n).rgb;o=vec4(c,1);}`;
const VS = '#version 300 es\nin vec2 a;out vec2 v;void main(){v=vec2(a.x*.5+.5,.5-a.y*.5);gl_Position=vec4(a,0,1);}';

/** Draws the live picture with the same color table that other apps get. Without graphics support it shows the plain picture. */
export class Painter {
  private gl: WebGL2RenderingContext | null;
  private flat: CanvasRenderingContext2D | null = null;
  private at: Record<string, WebGLUniformLocation | null> = {};
  private table: Uint16Array | null = null;
  constructor(private canvas: HTMLCanvasElement) {
    this.gl = canvas.getContext('webgl2', { alpha: false, antialias: false, powerPreference: 'low-power' });
    if (!this.gl) { this.flat = canvas.getContext('2d', { alpha: false }); return; }
    this.setup();
    canvas.addEventListener('webglcontextlost', e => e.preventDefault());
    canvas.addEventListener('webglcontextrestored', () => { this.setup(); this.setTable(this.table); });
  }
  /** False when color changes cannot be shown in this window. */
  get colors() { return !!this.gl; }
  setTable(t: Uint16Array | null) {
    this.table = t;
    const gl = this.gl;
    if (!gl || !t) return;
    const n = sizeOf(t);
    gl.activeTexture(gl.TEXTURE1);
    gl.texImage3D(gl.TEXTURE_3D, 0, gl.RGBA16F, n, n, n, 0, gl.RGBA, gl.HALF_FLOAT, t);
  }
  draw(f: TexImageSource & CanvasImageSource, w: number, h: number, original: boolean, sharp: number, at: Place = WHOLE) {
    const c = this.canvas, gl = this.gl;
    if (c.width !== w || c.height !== h) { c.width = w; c.height = h; }
    if (!gl) { this.flat?.drawImage(f, 0, 0); return; }
    gl.viewport(0, 0, w, h);
    gl.activeTexture(gl.TEXTURE0);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, f);
    gl.uniform1f(this.at.n, original || !this.table ? 0 : sizeOf(this.table));
    gl.uniform1f(this.at.sharp, original ? 0 : sharp);
    gl.uniform3f(this.at.mx, at[0], at[1], at[2]);
    gl.uniform3f(this.at.my, at[3], at[4], at[5]);
    gl.uniform2f(this.at.px, 1 / w, 1 / h);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }
  private setup() {
    const gl = this.gl!, p = gl.createProgram()!;
    for (const [kind, src] of [[gl.VERTEX_SHADER, VS], [gl.FRAGMENT_SHADER, FS]] as const) { const s = gl.createShader(kind)!; gl.shaderSource(s, src); gl.compileShader(s); gl.attachShader(p, s); }
    gl.linkProgram(p);
    gl.useProgram(p);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    const a = gl.getAttribLocation(p, 'a');
    gl.enableVertexAttribArray(a);
    gl.vertexAttribPointer(a, 2, gl.FLOAT, false, 0, 0);
    [gl.TEXTURE_2D, gl.TEXTURE_3D].forEach((kind, i) => {
      gl.activeTexture(gl.TEXTURE0 + i);
      gl.bindTexture(kind, gl.createTexture());
      for (const k of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T, gl.TEXTURE_WRAP_R]) if (i || k !== gl.TEXTURE_WRAP_R) gl.texParameteri(kind, k, gl.CLAMP_TO_EDGE);
      for (const k of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(kind, k, gl.LINEAR);
    });
    for (const n of ['t', 'lut', 'n', 'sharp', 'px', 'mx', 'my']) this.at[n] = gl.getUniformLocation(p, n);
    gl.uniform1i(this.at.t, 0);
    gl.uniform1i(this.at.lut, 1);
  }
}
