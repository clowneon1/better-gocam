import '@fontsource-variable/hanken-grotesk';
import './site.css';
import { SCENE, VIEW } from '../src/lens';
import { applyTable, PRESETS } from '../src/look';
import { nextTheme, type Theme } from '../src/model';
import { Painter } from '../src/paint';
import { glide } from '../src/view';
import { LENSES, placeOf, tableAt } from './demo';

const $ = <T extends HTMLElement = HTMLElement>(s: string) => document.querySelector<T>(s)!;

// Theme: follows the system until the visitor chooses.
const dark = matchMedia('(prefers-color-scheme:dark)');
let theme = (localStorage.getItem('site-theme') ?? 'system') as Theme;
function paint() {
  document.documentElement.dataset.theme = theme === 'system' ? (dark.matches ? 'dark' : 'light') : theme;
  $('#theme').textContent = { system: 'Auto', light: 'Light', dark: 'Dark' }[theme];
  $('#theme').setAttribute('aria-label', `Theme: ${theme}. Change`);
}
$('#theme').onclick = () => { theme = nextTheme(theme); localStorage.setItem('site-theme', theme); paint(); };
dark.addEventListener('change', paint);
paint();

// The demo: the app's own drawing code and preset tables, on a lake drawn live.
const still = matchMedia('(prefers-reduced-motion:reduce)');
const lake = document.createElement('canvas'), gl = lake.getContext('webgl', { preserveDrawingBuffer: true });
lake.width = 1280; lake.height = 720;
let lens = 'Wide', now = [...VIEW.Wide] as number[], time = 2, row = (_: number[]) => {};
if (gl) {
  const prog = gl.createProgram()!;
  for (const [type, src] of [[gl.VERTEX_SHADER, 'attribute vec2 a;void main(){gl_Position=vec4(a,0,1);}'], [gl.FRAGMENT_SHADER, SCENE]] as const) {
    const s = gl.createShader(type)!; gl.shaderSource(s, src); gl.compileShader(s); gl.attachShader(prog, s);
  }
  gl.linkProgram(prog);
  if (gl.getProgramParameter(prog, gl.LINK_STATUS)) {
    gl.useProgram(prog);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    const a = gl.getAttribLocation(prog, 'a');
    gl.enableVertexAttribArray(a); gl.vertexAttribPointer(a, 2, gl.FLOAT, false, 0, 0);
    const u = ['R', 'T', 'fov', 'fish', 'roll', 'sx'].map(n => gl.getUniformLocation(prog, n));
    gl.viewport(0, 0, lake.width, lake.height);
    gl.uniform2f(u[0], lake.width, lake.height);
    row = v => { [time, ...v].forEach((x, i) => gl.uniform1f(u[i + 1], x)); gl.drawArrays(gl.TRIANGLES, 0, 3); };
  }
}
row(now);
const small = new OffscreenCanvas(160, 90).getContext('2d', { willReadFrequently: true })!;
small.drawImage(lake, 0, 0, 160, 90);
const tiny = small.getImageData(0, 0, 160, 90);
const view = $<HTMLCanvasElement>('#scene'), painter = new Painter(view), glow = $<HTMLCanvasElement>('#ambient').getContext('2d')!;
let zoom = 1, mirror = false, plain = false, at = placeOf(1, false), looks: Uint8Array | null = null, queued = false, seen = true, last = 0;
function draw(dt = 0) {
  const to = placeOf(zoom, mirror), jump = still.matches;
  time += dt;
  now = now.map((x, i) => jump ? VIEW[lens][i] : x + (VIEW[lens][i] - x) * Math.min(1, dt * 6)); // glide to the new lens
  at = jump ? to : glide(at, to);
  row(now);
  painter.draw(lake, lake.width, lake.height, plain, 0, at);
  glow.drawImage(view, 0, 0, 64, 36);
}
/** With reduced motion the picture stands still, and is drawn again only after a change. */
function ask() { if (still.matches && !queued) { queued = true; requestAnimationFrame(() => { queued = false; draw(); }); } }
new IntersectionObserver(e => (seen = e[e.length - 1].isIntersecting)).observe(view);
const frame = (t: number) => {
  requestAnimationFrame(frame);
  if (still.matches || !seen || t - last < 32) return;
  const dt = Math.min(.1, (t - last) / 1000);
  last = t;
  draw(dt);
};
draw();
requestAnimationFrame(frame);
const lenses = $('#lenses');
lenses.innerHTML = LENSES.map(n => `<button type="button" data-lens="${n}" aria-pressed="${n === lens}">${n}</button>`).join('');
lenses.addEventListener('click', e => {
  const n = (e.target as HTMLElement).closest('button')?.dataset.lens;
  if (!n) return;
  lens = n;
  lenses.querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.lens === n)));
  ask();
});
const strip = $('#looks');
strip.innerHTML = PRESETS.map(([id, n]) => `<button type="button" data-look="${id}" aria-pressed="false"><canvas width="160" height="90"></canvas><b>${n}</b></button>`).join('');
function choose(id: string) {
  if (!looks) return;
  painter.setTable(tableAt(looks, PRESETS.findIndex(p => p[0] === id)));
  strip.querySelectorAll('button').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.look === id)));
  ask();
}
strip.addEventListener('click', e => { const id = (e.target as HTMLElement).closest('button')?.dataset.look; if (id) choose(id); });
const slider = $<HTMLInputElement>('#zoom');
const setZoom = (z: number) => { zoom = Math.max(1, Math.min(4, z)); slider.value = String(zoom); slider.style.setProperty('--b', `${(zoom - 1) / 3 * 100}%`); $('#zoomed').textContent = `${zoom.toFixed(1)}×`; ask(); };
slider.oninput = () => setZoom(+slider.value);
$('#mirror').onclick = () => { mirror = !mirror; $('#mirror').setAttribute('aria-pressed', String(mirror)); ask(); };
const hold = (on: boolean) => { if (plain !== on) { plain = on; ask(); } };
$('#cmp').addEventListener('pointerdown', () => hold(true));
$('#cmp').addEventListener('keydown', e => { if (e.key === ' ' || e.key === 'Enter') hold(true); });
for (const n of ['pointerup', 'pointercancel', 'keyup', 'blur']) addEventListener(n, () => hold(false));
setZoom(1);
void fetch('./looks.bin').then(r => { if (!r.ok) throw new Error(); return r.arrayBuffer(); }).then(b => {
  looks = new Uint8Array(b);
  PRESETS.forEach(([id], i) => { const p = applyTable(tiny, tableAt(looks!, i)); strip.querySelector<HTMLCanvasElement>(`[data-look="${id}"] canvas`)!.getContext('2d')!.putImageData(new ImageData(p.data as Uint8ClampedArray<ArrayBuffer>, 160, 90), 0, 0); });
  choose('cinematic');
}).catch(() => { strip.hidden = true; }); // the plain picture stays

$('#copy').onclick = async () => {
  try { await navigator.clipboard.writeText($('#cmd').textContent!); $('#copy').textContent = 'Copied'; }
  catch { getSelection()!.selectAllChildren($('#cmd')); $('#copy').textContent = 'Selected'; }
  setTimeout(() => ($('#copy').textContent = 'Copy'), 2000);
};
