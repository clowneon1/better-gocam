/** Zoom, position, turning and mirroring. The app works out the numbers for drawing; this holds the controls. */
export interface View { zoom: number; x: number; y: number; tilt: number; turn: number; mirror: boolean }
export const flat = (): View => ({ zoom: 1, x: 0, y: 0, tilt: 0, turn: 0, mirror: false });
/** Where each shown point comes from: `x = p[0] * u + p[1] * v + p[2]`, `y = p[3] * u + p[4] * v + p[5]`. */
export type Place = number[];
export const WHOLE: Place = [1, 0, 0, 0, 1, 0];

/** One step towards the wanted place, for a smooth zoom. A quarter turn or a mirror happens at once. The app does the same for other apps. */
export function glide(now: Place, to: Place): Place {
  const dir = (p: Place) => [p[0], p[3] * 9 / 16], side = (p: Place) => p[0] * p[4] - p[1] * p[3], [n, t] = [dir(now), dir(to)];
  const same = n[0] * t[0] + n[1] * t[1] > .8 * Math.hypot(...n) * Math.hypot(...t) && side(now) * side(to) > 0;
  return !same || now.every((v, i) => Math.abs(v - to[i]) < .0005) ? to : now.map((v, i) => v + (to[i] - v) * .35);
}
const clamp = (v: number, a: number, b: number) => Math.max(a, Math.min(b, v)), r2 = (v: number) => Math.round(v * 1000) / 1000;
/** Dragging the picture by a part of its width and height. */
export function drag(v: View, p: Place, dx: number, dy: number): View {
  const w = Math.abs(p[0]) + Math.abs(p[1]), h = Math.abs(p[3]) + Math.abs(p[4]), [a, b] = v.turn % 2 ? [h, w] : [w, h];
  const go = (at: number, d: number, seen: number) => seen > .995 ? at : r2(clamp(at - 2 * d * seen / (1 - seen), -1, 1));
  return { ...v, x: go(v.x, dx, a), y: go(v.y, dy, b) };
}
export const wheel = (v: View, delta: number): View => ({ ...v, zoom: r2(clamp(v.zoom * Math.exp(-delta * .0012), 1, 4)) });

export const TILES: [string, string][] = [['zoom', 'Zoom'], ['turn', 'Rotate']];
export const value = (v: View, tile: string) => tile === 'zoom' ? `${v.zoom.toFixed(1)}×`
  : [v.turn ? `${v.turn * 90}°` : Math.abs(v.tilt) >= .1 ? `${v.tilt > 0 ? '+' : ''}${v.tilt.toFixed(1)}°` : '', v.mirror ? 'Mirrored' : ''].filter(Boolean).join(', ') || 'Off';
export const tiles = (open: string | number | null) => TILES.map(([id, n]) => `<button class="tile" data-color="${id}" aria-expanded="${open === id}"><span>${n}</span><b data-vtile="${id}"></b></button>`).join('');
export const isPop = (id: string) => TILES.some(t => t[0] === id);
const NAMES: Record<string, [string, number, number, number]> = { zoom: ['Zoom', 1, 4, .01], x: ['Left or right', -1, 1, .01], y: ['Up or down', -1, 1, .01], tilt: ['Straighten', -15, 15, .1] };
const slide = (k: string) => { const [n, a, b, step] = NAMES[k]; return `<label class="s"><span>${n}</span><i data-vout="${k}"></i><input type="range" aria-label="${n}" data-v="${k}" min="${a}" max="${b}" step="${step}"></label>`; };
const act = (d: string, text: string) => `<button class="act" data-do="${d}">${text}</button>`;
export const pop = (id: string) => `<div class="pop color" role="group" aria-label="${TILES.find(t => t[0] === id)![1]}"><div class="ctl">${id === 'zoom'
  ? `${slide('zoom')}${slide('x')}${slide('y')}<p class="tip">You can also scroll on the picture, and drag it.</p>`
  : `<div class="pair">${act('quarter', 'Turn 90°')}${act('mirror', 'Mirror')}</div>${slide('tilt')}`}${act('reset-view', 'Reset')}</div></div>`;
export const set = (v: View, k: string, n: number): View => ({ ...v, [k]: n });
export function sync(root: ParentNode, v: View) {
  const text = (e: Element, t: string) => { if (e.textContent !== t) e.textContent = t; };
  root.querySelectorAll<HTMLElement>('[data-vtile]').forEach(e => text(e, value(v, e.dataset.vtile!)));
  root.querySelectorAll<HTMLInputElement>('[data-v]').forEach(e => {
    const n = v[e.dataset.v as 'zoom'], at = (x: number) => (x - +e.min) / (+e.max - +e.min) * 100, [a, b] = [at(Math.max(0, +e.min)), at(n)].sort((a, b) => a - b);
    if (+e.value !== n) e.value = String(n);
    e.style.setProperty('--a', `${a}%`); e.style.setProperty('--b', `${b}%`);
  });
  root.querySelectorAll<HTMLElement>('[data-vout]').forEach(e => { const k = e.dataset.vout!, n = v[k as 'x']; text(e, k === 'zoom' ? `${n.toFixed(1)}×` : k === 'tilt' ? `${n.toFixed(1)}°` : String(Math.round(n * 100))); });
  root.querySelector('[data-do="mirror"]')?.setAttribute('aria-pressed', String(v.mirror));
}
