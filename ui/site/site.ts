import '@fontsource-variable/hanken-grotesk';
import './site.css';
import { SCENE, VIEW } from '../src/lens';
import { nextTheme, timer, type Theme } from '../src/model';
import { allowed, LENSES, note, pickSize, RATES, SIZES, speed, type Shot } from './demo';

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

// The controls.
let shot: Shot = { size: '4K', fps: 30, lens: 'Wide' }, open = '', since = 0, tick = 0;
const TILES = [['size', 'Resolution'], ['fps', 'Frame rate'], ['lens', 'Lens']] as const;
const value = (k: string) => (k === 'fps' ? `${shot.fps} fps` : shot[k as 'size' | 'lens']);
function choices(k: string) {
  if (k === 'fps') return RATES.map(f => [String(f), `${f} fps`, note(f), !allowed(shot.size, f)] as const);
  return (k === 'size' ? Object.keys(SIZES) : LENSES).map(v => [v, v, '', false] as const);
}
function dock() {
  const rec = since > 0, focus = (document.activeElement as HTMLElement)?.dataset;
  const key = focus?.open ? `[data-open="${focus.open}"]` : focus?.shutter !== undefined ? '[data-shutter]' : '';
  $('#finder').classList.toggle('rec', rec);
  $('#dock').innerHTML = (rec ? `<div class="clock" role="timer">0:00</div><p>Recording ${shot.size}, ${shot.fps} fps, ${shot.lens}</p>`
    : TILES.map(([k, n]) => `<div class="slot"><button class="tile" type="button" data-open="${k}" aria-expanded="${open === k}"><span>${n}</span><b>${value(k)}</b></button>${open === k
      ? `<div class="pop" role="group" aria-label="${n}">${choices(k).map(([v, t, s, off]) => `<button type="button" data-v="${v}" aria-pressed="${v === String(shot[k])}" ${off ? 'disabled' : ''}>${t}${s ? `<small>${s}</small>` : ''}</button>`).join('')}${choices(k).some(c => c[3]) ? `<p>${shot.size} can't go faster than ${SIZES[shot.size]} fps.</p>` : ''}</div>` : ''}</div>`).join(''))
    + `<button class="shutter" type="button" data-shutter aria-label="${rec ? 'Stop recording' : 'Record'}"><i></i></button>`;
  if (key) $(key)?.focus();
}
$('#dock').addEventListener('click', e => {
  const d = (e.target as HTMLElement).closest('button')?.dataset;
  if (!d) return;
  if (d.open) { open = open === d.open ? '' : d.open; return dock(); }
  if (d.v) {
    const was = open;
    shot = open === 'size' ? pickSize(shot, d.v) : open === 'fps' ? { ...shot, fps: +d.v } : { ...shot, lens: d.v };
    open = ''; dock(); $(`[data-open="${was}"]`).focus();
    return draw();
  }
  open = '';
  clearInterval(tick);
  if (since) { since = 0; $('#say').textContent = 'In the app, the original file is now on your computer.'; }
  else { since = Date.now(); $('#say').textContent = ''; tick = window.setInterval(() => ($('.clock').textContent = timer(Math.floor((Date.now() - since) / 1000))), 250); }
  dock();
});
document.addEventListener('click', e => { if (open && !(e.target as Node).isConnected) return; if (open && !(e.target as HTMLElement).closest('#dock')) { open = ''; dock(); } });
document.addEventListener('keydown', e => { if (e.key === 'Escape' && open) { const k = open; open = ''; dock(); $(`[data-open="${k}"]`).focus(); } });
dock();

$('#copy').onclick = async () => {
  try { await navigator.clipboard.writeText($('#cmd').textContent!); $('#copy').textContent = 'Copied'; }
  catch { getSelection()!.selectAllChildren($('#cmd')); $('#copy').textContent = 'Selected'; }
  setTimeout(() => ($('#copy').textContent = 'Copy'), 2000);
};

// The scene, drawn live. Without WebGL the plain backdrop stays and the controls still work.
const canvas = $<HTMLCanvasElement>('#scene'), gl = canvas.getContext('webgl', { preserveDrawingBuffer: true }), still = matchMedia('(prefers-reduced-motion:reduce)');
let now = [...VIEW.Wide] as number[], time = 2, last = 0, seen = true, draw = () => {};
function start(gl: WebGLRenderingContext) {
  const prog = gl.createProgram()!;
  for (const [type, src] of [[gl.VERTEX_SHADER, 'attribute vec2 a;void main(){gl_Position=vec4(a,0,1);}'], [gl.FRAGMENT_SHADER, SCENE]] as const) {
    const s = gl.createShader(type)!; gl.shaderSource(s, src); gl.compileShader(s); gl.attachShader(prog, s);
  }
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return;
  gl.useProgram(prog);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const a = gl.getAttribLocation(prog, 'a');
  gl.enableVertexAttribArray(a); gl.vertexAttribPointer(a, 2, gl.FLOAT, false, 0, 0);
  const u = ['R', 'T', 'fov', 'fish', 'roll', 'sx'].map(n => gl.getUniformLocation(prog, n)), glow = $<HTMLCanvasElement>('#ambient').getContext('2d')!;
  draw = () => {
    if (still.matches) now = [...VIEW[shot.lens]];
    gl.uniform2f(u[0], canvas.width, canvas.height);
    [time, ...now].forEach((x, i) => gl.uniform1f(u[i + 1], x));
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    glow.drawImage(canvas, 0, 0, 64, 36);
  };
  draw();
  new IntersectionObserver(e => (seen = e[0].isIntersecting)).observe(canvas);
  const frame = (t: number) => {
    requestAnimationFrame(frame);
    if (still.matches || !seen || t - last < 32) return;
    const dt = Math.min(.1, (t - last) / 1000);
    last = t;
    time += dt * speed(shot.fps);
    now = now.map((x, i) => x + (VIEW[shot.lens][i] - x) * Math.min(1, dt * 6)); // glide to the new lens
    draw();
  };
  requestAnimationFrame(frame);
}
if (gl) start(gl);
