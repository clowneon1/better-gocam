/** Color rules for the window: names, words and the two helpers that pick values. No page access, so all of it is unit tested. */
export type Three = [number, number, number];
export interface Look { exp: number; con: number; hi: number; sh: number; warm: number; tint: number; sat: number; sharp: number; w: [Three, Three, Three]; c: Three; filter: string; mix: number }
export const plain = (): Look => ({ exp: 0, con: 0, hi: 0, sh: 0, warm: 0, tint: 0, sat: 0, sharp: 0, w: [[0, 0, 0], [0, 0, 0], [0, 0, 0]], c: [.25, .5, .75], filter: 'none', mix: 1 });
export type Num = 'exp' | 'con' | 'hi' | 'sh' | 'warm' | 'tint' | 'sat' | 'sharp' | 'mix';

export const FILTERS: [string, string][] = [
  ['none', 'None'], ['natural', 'Natural'], ['portrait', 'Soft portrait'], ['daylight', 'Clean daylight'], ['golden', 'Golden hour'], ['muted', 'Soft film'],
  ['warm-film', 'Warm film'], ['teal-orange', 'Teal and orange'], ['crisp', 'Crisp'], ['cool-night', 'Cool night'], ['grayscale', 'Grayscale'], ['mono', 'Black and white'],
];
export const filterName = (id: string) => id.startsWith('file:') ? id.slice(5) : FILTERS.find(f => f[0] === id)?.[1] ?? 'None';

/** One click sets contrast, saturation, grading and filter. Exposure, white balance and sharpness fit the room, so they stay. */
const STYLE = ['con', 'hi', 'sh', 'sat', 'w', 'c', 'filter', 'mix'] as const;
type Style = Pick<Look, typeof STYLE[number]>;
const off: Three = [0, 0, 0];
/** A wheel position: a color in degrees and how strong. */
const tone = (deg: number, r: number): Three => [Math.cos(deg * Math.PI / 180) * r, -Math.sin(deg * Math.PI / 180) * r, 0];
export const PRESETS: [string, string, Partial<Style>][] = [
  ['original', 'Original', {}],
  ['natural', 'Natural', { filter: 'natural' }],
  ['portrait', 'Soft portrait', { filter: 'portrait', sh: .12, hi: -.12 }],
  ['daylight', 'Clean daylight', { filter: 'daylight', sh: .08 }],
  ['golden', 'Golden hour', { filter: 'golden', w: [off, off, tone(35, .15)] }],
  ['film', 'Soft film', { filter: 'muted', w: [tone(190, .1), off, tone(40, .08)] }],
  ['cinematic', 'Cinematic', { con: .1, sat: -.05, c: [.22, .5, .77], w: [tone(195, .3), off, tone(35, .25)] }],
  ['moody', 'Moody', { con: .08, hi: -.2, sat: -.25, c: [.2, .46, .74], w: [tone(215, .2), off, off] }],
  ['vivid', 'Vivid', { sat: .22, con: .1, c: [.23, .51, .77] }],
  ['cozy', 'Cozy', { sh: .15, hi: -.1, w: [off, tone(32, .18), tone(40, .15)] }],
  ['grayscale', 'Grayscale', { filter: 'grayscale' }],
  ['mono', 'Black and white', { filter: 'mono' }],
];
export function preset(l: Look, id: string): Look {
  const n = structuredClone(l), p = { ...plain(), ...PRESETS.find(p => p[0] === id)?.[2] };
  return Object.assign(n, Object.fromEntries(STYLE.map(k => [k, structuredClone(p[k])])));
}
/** The preset in use, or nothing once it was changed by hand. */
export const presetOf = (l: Look) => PRESETS.find(([id]) => { const p = preset(l, id); return STYLE.every(k => k === 'mix' && l.filter === 'none' || JSON.stringify(p[k]) === JSON.stringify(l[k])); })?.[0];

/** Whether two looks give the same picture. */
export const same = (a: Look, b: Look) => (Object.keys(plain()) as (keyof Look)[]).every(k => k === 'mix' && a.filter === 'none' && b.filter === 'none' || JSON.stringify(a[k]) === JSON.stringify(b[k]));

export type Part = 'Picture' | 'Color' | 'Grading';
export const PARTS: Part[] = ['Picture', 'Color', 'Grading'];
export const TILES: Record<Exclude<Part, 'Picture'>, [string, string][]> = {
  Color: [['light', 'Light'], ['warm', 'Warmth'], ['sat', 'Color'], ['sharp', 'Sharpness'], ['filter', 'Filter']],
  Grading: [['w0', 'Shadows'], ['w1', 'Midtones'], ['w2', 'Highlights'], ['curve', 'Curve']],
};
export const signed = (x: number) => { const n = Math.round(x * 100); return (n > 0 ? '+' : '') + n; };
/** Color a wheel position stands for, in degrees. */
export const hue = ([x, y]: Three) => (Math.atan2(-y, x) * 180 / Math.PI + 360) % 360;
export function value(l: Look, tile: string): string {
  if (tile === 'light') return [l.con, l.hi, l.sh].some(v => Math.round(v * 100)) && !Math.round(l.exp * 100) ? 'Custom' : signed(l.exp);
  if (tile === 'warm' || tile === 'sat') return signed(l[tile]);
  if (tile === 'sharp') return String(Math.round(l.sharp * 100));
  if (tile === 'filter') return filterName(l.filter);
  if (tile === 'curve') return l.c.some((y, i) => Math.abs(y - (i + 1) / 4) > .01) ? 'Custom' : 'Straight';
  const w = l.w[+tile[1]], r = Math.hypot(w[0], w[1]);
  return r < .03 ? Math.abs(w[2]) < .01 ? 'Neutral' : signed(w[2]) : String(Math.round(r * 100));
}
export const changed = (l: Look) => JSON.stringify({ ...l, mix: 1 }) !== JSON.stringify(plain());

/** The curve through the three points. The app uses the same one. */
export function curveAt(c: Three, x: number): number {
  const y = [0, ...c, 1], m = y.map((_, i) => i === 0 ? (y[1] - y[0]) * 4 : i === 4 ? (y[4] - y[3]) * 4 : (y[i + 1] - y[i - 1]) * 2);
  const i = Math.min(3, Math.floor(x * 4)), t = x * 4 - i, h = .25;
  return Math.max(0, Math.min(1, (2 * t ** 3 - 3 * t * t + 1) * y[i] + (t ** 3 - 2 * t * t + t) * h * m[i] + (3 * t * t - 2 * t ** 3) * y[i + 1] + (t ** 3 - t * t) * h * m[i + 1]));
}

const clamp = (v: number, a: number, b: number) => Math.max(a, Math.min(b, v));
/** Warmth and tint that turn this color grey. */
export function white([r, g, b]: Three): { warm: number; tint: number } {
  const warm = clamp((b - r) / (.32 * r + .36 * b), -1, 1), even = (r * (1 + .32 * warm) + b * (1 - .36 * warm)) / 2;
  return { warm, tint: clamp((1 - even / g) / .14, -1, 1) };
}
/** Average color around a point, 0 to 1. `x` and `y` run from 0 to 1. */
export function colorAt(p: ImageData, x: number, y: number): Three {
  const sum = [0, 0, 0], cx = Math.round(x * (p.width - 1)), cy = Math.round(y * (p.height - 1));
  let n = 0;
  for (let j = Math.max(0, cy - 2); j <= Math.min(p.height - 1, cy + 2); j++) for (let i = Math.max(0, cx - 2); i <= Math.min(p.width - 1, cx + 2); i++, n++) for (let k = 0; k < 3; k++) sum[k] += p.data[(j * p.width + i) * 4 + k];
  return sum.map(v => v / n / 255) as Three;
}
/** Picks light and white balance from the picture itself. Filters and grading stay. */
export function auto(p: ImageData, l: Look): Look {
  const light: number[] = [], grey = [0, 0, 0], all = [0, 0, 0];
  let greys = 0, burnt = 0;
  for (let i = 0; i < p.data.length; i += 4) {
    const c = [p.data[i] / 255, p.data[i + 1] / 255, p.data[i + 2] / 255], hi = Math.max(...c), lo = Math.min(...c);
    light.push(c[0] * .2126 + c[1] * .7152 + c[2] * .0722);
    if (hi > .98) burnt++;
    c.forEach((v, k) => all[k] += v);
    if (hi > .15 && hi < .95 && (hi - lo) / hi < .3) { greys++; c.forEach((v, k) => grey[k] += v); }
  }
  light.sort((a, b) => a - b);
  const at = (q: number) => light[Math.floor(q * (light.length - 1))], n = light.length, enough = greys > n * .03;
  if (at(.98) < .04) return l; // nothing to see, for example a covered lens
  // Rooms are lit warm for a reason, so part of it stays. With little grey in view, trust the guess less.
  const w = white((enough ? grey : all).map(v => Math.max(v, .001)) as Three), trust = enough ? .7 : .3;
  const gain = clamp(Math.min(.45 / Math.max(at(.5), .02), Math.max(1.05 / at(.98), .8)), .75, 1.7), range = (at(.98) - at(.05)) * gain;
  const r = (v: number) => Math.round(v * 100) / 100 + 0;
  return { ...l, exp: r(Math.log2(gain) / 1.6), con: r(clamp((.8 - range) * .5, 0, .25)), sh: r(clamp((.2 - at(.25) * gain) * 1.5, 0, .3)), hi: r(burnt > n * .03 ? -.25 : 0), warm: r(w.warm * trust), tint: r(w.tint * trust), sat: .05 };
}

const half = (h: number) => { const e = h >> 10; return e ? (1 + (h & 1023) / 1024) * 2 ** (e - 15) : (h & 1023) / 2 ** 24; };
export const sizeOf = (t: Uint16Array) => Math.round(Math.cbrt(t.length / 4));
/** Applies a table to a small picture, for the filter thumbnails. */
export function applyTable(p: ImageData, t: Uint16Array): ImageData {
  const n = sizeOf(t), f = Float32Array.from(t, half), d = p.data, out = new Uint8ClampedArray(d.length);
  for (let i = 0; i < d.length; i += 4) {
    const q = [d[i], d[i + 1], d[i + 2]].map(v => { const x = v / 255 * (n - 1), k = Math.min(n - 2, Math.floor(x)); return [k, x - k]; });
    for (let c = 0; c < 8; c++) {
      let part = 1, at = 0;
      for (let k = 2; k >= 0; k--) { const up = c >> k & 1; part *= up ? q[k][1] : 1 - q[k][1]; at = at * n + q[k][0] + up; }
      if (part) { sum[0] += f[at * 4] * part; sum[1] += f[at * 4 + 1] * part; sum[2] += f[at * 4 + 2] * part; }
    }
    for (let k = 0; k < 3; k++) { out[i + k] = sum[k] * 255; sum[k] = 0; }
    out[i + 3] = 255;
  }
  return { ...p, data: out, width: p.width, height: p.height } as ImageData;
}
const sum = [0, 0, 0];
