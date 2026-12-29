import '@fontsource-variable/hanken-grotesk';
import './site.css';
import { applyTable, PRESETS } from '../src/look';
import { nextTheme, type Theme } from '../src/model';
import { Painter } from '../src/paint';
import { glide } from '../src/view';
import { placeOf, tableAt } from './demo';
import { drawDesk } from './desk';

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

// The demo: the app's own drawing code and preset tables, on a drawn picture.
const desk = document.createElement('canvas');
drawDesk(desk);
const small = new OffscreenCanvas(160, 90).getContext('2d')!;
small.drawImage(desk, 0, 0, 160, 90);
const tiny = small.getImageData(0, 0, 160, 90), still = matchMedia('(prefers-reduced-motion:reduce)');
const view = $<HTMLCanvasElement>('#scene'), painter = new Painter(view), glow = $<HTMLCanvasElement>('#ambient').getContext('2d')!;
let zoom = 1, mirror = false, plain = false, at = placeOf(1, false), looks: Uint8Array | null = null, queued = false;
function draw() {
  queued = false;
  const to = placeOf(zoom, mirror), before = at;
  at = still.matches ? to : glide(at, to);
  painter.draw(desk, desk.width, desk.height, plain, 0, at);
  glow.drawImage(view, 0, 0, 64, 36);
  if (at !== to && at !== before) ask();
}
function ask() { if (!queued) { queued = true; requestAnimationFrame(draw); } }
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
