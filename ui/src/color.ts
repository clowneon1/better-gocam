/** The color controls of the Webcam tab. Their markup never holds values, so moving a slider does not rebuild it. */
import * as L from './look';
import { esc, type Own } from './model';

const slide = (k: string, name: string, min = -1, kind = '') => `<label class="s"><span>${name}</span><i data-out="${k}"></i><input type="range" aria-label="${name}" class="${kind}" data-k="${k}" min="${min}" max="1" step=".01"></label>`;
const act = (d: string, text: string) => `<button class="act" data-do="${d}">${text}</button>`;
const NAMES = Object.fromEntries(Object.values(L.TILES).flat());

export const tiles = (part: 'Color' | 'Grading', open: string | number | null) => L.TILES[part].map(([id, n]) => `<button class="tile" data-color="${id}" aria-expanded="${open === id}"><span>${n}</span><b data-tile="${id}"></b></button>`).join('');
export const own = (list: Own[], naming: boolean, keys: boolean) => `${list.length ? `<div class="looks">${list.map((p, i) => `<div class="mine"><button class="look" data-own="${esc(p.name)}"><canvas width="160" height="90"></canvas><b>${esc(p.name)}</b>${keys && i < 9 ? `<small>Ctrl+Alt+${i + 1}</small>` : ''}</button><button class="bin" data-bin="${esc(p.name)}" aria-label="Delete ${esc(p.name)}" title="Delete">&times;</button></div>`).join('')}</div>` : ''}${naming
  ? '<form class="naming"><input name="name" maxlength="40" autocomplete="off" aria-label="Name of the preset" placeholder="Name, for example Evening stream"><button class="soft">Save</button></form>'
  : '<button class="soft wide" data-do="name">Save current as preset</button>'}`;
export const presets = () => `<div class="looks">${L.PRESETS.map(([id, n]) => `<button class="look" data-look="${id}"><canvas width="160" height="90"></canvas><b>${n}</b></button>`).join('')}</div>`;
export function pop(id: string, own: string[]): string {
  const ctl = (kind: string, h: string) => `<div class="ctl ${kind}">${h}</div>`;
  const one = (f: string, n: string) => `<button class="lens" data-filter="${esc(f)}"><canvas width="160" height="90"></canvas><span>${esc(n)}</span></button>`;
  const body = id === 'light' ? ctl('wide', slide('exp', 'Exposure') + slide('con', 'Contrast') + slide('hi', 'Highlights') + slide('sh', 'Shadows') + act('auto', 'Fix automatically'))
    : id === 'warm' ? ctl('wide', slide('warm', 'Warmth', -1, 'tone') + slide('tint', 'Tint', -1, 'tint') + act('white', 'Click something white'))
    : id === 'sat' ? ctl('', slide('sat', 'Saturation')) : id === 'sharp' ? ctl('', slide('sharp', 'Sharpness', 0))
    : id === 'filter' ? `<div class="filters">${L.FILTERS.map(([f, n]) => one(f, n)).join('')}${own.map(n => `<div class="mine">${one(`file:${n}`, n)}<button class="bin" data-drop="${esc(n)}" aria-label="Delete ${esc(n)}" title="Delete">&times;</button></div>`).join('')}</div>
      <div class="under">${slide('mix', 'Strength', 0)}<label class="act file"><input type="file" accept=".cube" data-do="cube">Add a filter file (.cube)</label></div>`
    : id === 'curve' ? ctl('beside', '<svg class="curve" viewBox="0 0 300 200" role="img" aria-label="Brightness curve"></svg><div class="col">' + ['Dark parts', 'Middle', 'Bright parts'].map((n, i) => slide(`c${i}`, n, 0)).join('') + act('reset-curve', 'Reset') + '</div>')
    : ctl('beside', `<div class="wheel" data-w="${id[1]}" tabindex="0" role="slider" aria-label="${NAMES[id]} color" aria-valuemin="0" aria-valuemax="100"><i></i></div><div class="col">${slide(`l${id[1]}`, 'Brightness')}${act('reset-wheel', 'Reset')}</div>`);
  return `<div class="pop color" role="group" aria-label="${NAMES[id]}">${body}</div>`;
}

const get = (l: L.Look, k: string) => /^l\d/.test(k) ? l.w[+k[1]][2] : /^c\d/.test(k) ? l.c[+k[1]] : l[k as L.Num];
export function set(l: L.Look, k: string, v: number): L.Look {
  const n = structuredClone(l);
  if (/^l\d/.test(k)) n.w[+k[1]][2] = v; else if (/^c\d/.test(k)) n.c[+k[1]] = v; else n[k as L.Num] = v;
  return n;
}
/** Shows the current values in whatever is on the page. */
export function sync(root: ParentNode, l: L.Look) {
  const text = (e: Element, t: string) => { if (e.textContent !== t) e.textContent = t; };
  root.querySelectorAll<HTMLElement>('[data-tile]').forEach(e => {
    const id = e.dataset.tile!, w = /^w\d/.test(id) ? l.w[+id[1]] : null, r = w ? Math.hypot(w[0], w[1]) : 0;
    text(e, L.value(l, id));
    e.style.setProperty('--dot', r < .03 ? 'transparent' : `hsl(${L.hue(w!)} ${40 + r * 60}% 55%)`);
    e.classList.toggle('dot', r >= .03);
  });
  root.querySelectorAll<HTMLInputElement>('[data-k]').forEach(e => {
    const v = get(l, e.dataset.k!), at = (x: number) => (x - +e.min) / (+e.max - +e.min) * 100, [a, b] = [at(Math.max(0, +e.min)), at(v)].sort((a, b) => a - b);
    if (+e.value !== v) e.value = String(v);
    e.style.setProperty('--a', `${a}%`);
    e.style.setProperty('--b', `${b}%`);
  });
  root.querySelectorAll<HTMLElement>('[data-out]').forEach(e => text(e, +(e.parentElement!.querySelector('input')!.min) < 0 ? L.signed(get(l, e.dataset.out!)) : String(Math.round(get(l, e.dataset.out!) * 100))));
  root.querySelectorAll<HTMLElement>('[data-filter]').forEach(e => e.setAttribute('aria-pressed', String(e.dataset.filter === l.filter)));
  const now = root.querySelector('[data-look]') ? L.presetOf(l) : '';
  root.querySelectorAll<HTMLElement>('[data-look]').forEach(e => e.setAttribute('aria-pressed', String(e.dataset.look === now)));
  const mix = root.querySelector<HTMLElement>('.under .s');
  if (mix) mix.style.visibility = l.filter === 'none' ? 'hidden' : '';
  const wheel = root.querySelector<HTMLElement>('.wheel');
  if (wheel) {
    const w = l.w[+wheel.dataset.w!], r = Math.round(Math.hypot(w[0], w[1]) * 100);
    Object.assign((wheel.firstElementChild as HTMLElement).style, { left: `${50 + w[0] * 42}%`, top: `${50 + w[1] * 42}%` });
    wheel.setAttribute('aria-valuenow', String(r));
    wheel.setAttribute('aria-valuetext', r < 3 ? 'Neutral' : `${r}, color ${Math.round(L.hue(w))} degrees`);
  }
  const curve = root.querySelector('.curve');
  if (curve) {
    const pt = (x: number, y: number) => `${(x * 300).toFixed(1)} ${(200 - y * 200).toFixed(1)}`;
    curve.innerHTML = `<g stroke="var(--press)">${[1, 2, 3].map(i => `<path d="M${i * 75} 0V200M0 ${i * 50}H300"/>`).join('')}</g><path d="M${Array.from({ length: 61 }, (_, i) => pt(i / 60, L.curveAt(l.c, i / 60))).join('L')}" fill="none" stroke="var(--blue)" stroke-width="3"/>${l.c.map((y, i) => `<circle cx="${(i + 1) * 75}" cy="${200 - y * 200}" r="8" fill="#fff" stroke="var(--blue)" stroke-width="3"/>`).join('')}`;
  }
}
/** Dragging on a wheel or on the curve. Gives false when the press was somewhere else. */
export function press(e: PointerEvent, now: () => L.Look, change: (l: L.Look) => void): boolean {
  const t = e.target as Element, wheel = t.closest<HTMLElement>('.wheel'), curve = t.closest('.curve');
  if (!wheel && !curve) return false;
  const box = (wheel ?? curve)!.getBoundingClientRect(), i = wheel ? +wheel.dataset.w! : Math.max(0, Math.min(2, Math.round((e.clientX - box.left) / box.width * 4) - 1));
  const move = (x: PointerEvent) => {
    const n = structuredClone(now());
    if (wheel) { const a = (x.clientX - box.left) / box.width * 2 - 1, b = (x.clientY - box.top) / box.height * 2 - 1, r = Math.max(1, Math.hypot(a, b)); n.w[i][0] = a / r; n.w[i][1] = b / r; }
    else n.c[i] = Math.max(.02, Math.min(.98, 1 - (x.clientY - box.top) / box.height));
    change(n);
  };
  const up = () => { removeEventListener('pointermove', move); removeEventListener('pointerup', up); removeEventListener('pointercancel', up); };
  addEventListener('pointermove', move); addEventListener('pointerup', up); addEventListener('pointercancel', up);
  move(e);
  return true;
}
/** Arrow keys move the point on a wheel. */
export function key(e: KeyboardEvent, l: L.Look): L.Look | null {
  const wheel = (e.target as Element).closest?.<HTMLElement>('.wheel'), d = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, [number, number]>)[e.key];
  if (!wheel || !d) return null;
  const n = structuredClone(l), w = n.w[+wheel.dataset.w!], a = w[0] + d[0] * .05, b = w[1] + d[1] * .05, r = Math.max(1, Math.hypot(a, b));
  w[0] = a / r; w[1] = b / r;
  return n;
}
