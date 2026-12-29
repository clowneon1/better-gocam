import { describe, expect, it } from 'vitest';
import { set } from './color';
import * as L from './look';

const picture = (f: (x: number, y: number) => number[], width = 40, height = 20): ImageData => {
  const data = new Uint8ClampedArray(width * height * 4);
  for (let i = 0; i < width * height; i++) data.set([...f(i % width, Math.floor(i / width)).map(v => v * 255), 255], i * 4);
  return { data, width, height, colorSpace: 'srgb' } as ImageData;
};
const table = (n: number, f: (r: number, g: number, b: number) => number[]) => {
  const half = (v: number) => { if (v <= 0) return 0; const e = Math.max(-14, Math.floor(Math.log2(v))); return ((e + 15) << 10) + Math.round((v / 2 ** e - 1) * 1024); };
  const t = new Uint16Array(n ** 3 * 4), s = n - 1;
  for (let i = 0; i < n ** 3; i++) t.set([...f(i % n / s, Math.floor(i / n) % n / s, Math.floor(i / n / n) / s).map(half), half(1)], i * 4);
  return t;
};

describe('words', () => {
  it('shows short values on the tiles', () => {
    const l = { ...L.plain(), exp: .25, sharp: .4, filter: 'file:Mine', c: [.1, .5, .75] as L.Three };
    expect(['light', 'warm', 'sharp', 'filter', 'curve', 'w0'].map(t => L.value(l, t))).toEqual(['+25', '0', '40', 'Mine', 'Custom', 'Neutral']);
    expect(L.value({ ...L.plain(), con: .3 }, 'light')).toBe('Custom');
    expect(L.value({ ...L.plain(), w: [[0, 0, -.2], [.6, 0, 0], [0, 0, 0]] }, 'w0')).toBe('-20');
    expect(L.filterName('gone')).toBe('None');
  });
  it('knows when something was changed', () => {
    expect(L.changed({ ...L.plain(), mix: .4 })).toBe(false);
    expect(L.changed(set(L.plain(), 'l1', .2))).toBe(true);
  });
  it('sets values without touching the old look', () => {
    const l = L.plain();
    expect(set(l, 'c2', .9).c).toEqual([.25, .5, .9]);
    expect(set(l, 'warm', -.5).warm).toBe(-.5);
    expect(l).toEqual(L.plain());
  });
  it('gives wheel positions the color they sit on', () => { expect(L.hue([1, 0, 0])).toBe(0); expect(L.hue([0, -1, 0])).toBe(90); expect(L.hue([-1, 0, 0])).toBe(180); });
});
it('draws a straight curve by default and passes through moved points', () => {
  for (const x of [0, .1, .5, .9, 1]) expect(L.curveAt([.25, .5, .75], x)).toBeCloseTo(x);
  expect(L.curveAt([.1, .6, .8], .5)).toBeCloseTo(.6);
});
describe('white picker', () => {
  const fixed = (c: L.Three) => { const { warm, tint } = L.white(c); return [c[0] * (1 + warm * .32), c[1] * (1 - tint * .14), c[2] * (1 - warm * .36)]; };
  it('turns the clicked color grey', () => { for (const c of [[.8, .7, .6], [.6, .68, .72], [.5, .5, .5]] as L.Three[]) { const [r, g, b] = fixed(c); expect(r).toBeCloseTo(g, 2); expect(b).toBeCloseTo(g, 2); } });
  it('stays in range for strong colors', () => { const w = L.white([1, .1, .01]); expect(Math.abs(w.warm)).toBeLessThanOrEqual(1); expect(Math.abs(w.tint)).toBeLessThanOrEqual(1); });
  it('reads the color around the click, also at the edge', () => {
    const p = picture(x => x < 20 ? [1, 0, 0] : [0, 0, 1]);
    expect(L.colorAt(p, 0, 0)).toEqual([1, 0, 0]);
    expect(L.colorAt(p, 1, 1)).toEqual([0, 0, 1]);
  });
});
describe('fix automatically', () => {
  it('brightens a dark, yellow room and keeps filters', () => {
    const l = L.auto(picture(x => [.1 + x / 120, .09 + x / 130, .07 + x / 150]), { ...L.plain(), filter: 'natural' });
    expect(l.exp).toBeGreaterThan(.1); expect(l.warm).toBeLessThan(-.1); expect(l.filter).toBe('natural');
  });
  it('hardly touches a good picture', () => {
    const l = L.auto(picture(x => [x / 39, x / 39, x / 39]), L.plain());
    for (const v of [l.exp, l.con, l.sh, l.warm, l.tint]) expect(Math.abs(v)).toBeLessThan(.12);
  });
  it('leaves a black picture alone', () => expect(L.auto(picture(() => [0, 0, 0]), L.plain())).toEqual(L.plain()));
});
it('applies a table to a thumbnail', () => {
  const p = picture(() => [.2, .6, 1], 2, 1);
  expect([...L.applyTable(p, table(17, (r, g, b) => [r, g, b])).data.slice(0, 4)]).toEqual([51, 153, 255, 255]);
  expect([...L.applyTable(p, table(5, (r, g, b) => [b, g, r])).data.slice(0, 3)]).toEqual([255, 153, 51]);
});

describe('presets', () => {
  const mine = { ...L.plain(), exp: .3, warm: -.2, tint: .1, sharp: .5 };
  it('change the style and keep what fits the room', () => {
    for (const [id, name] of L.PRESETS) {
      const p = L.preset({ ...mine, sat: 1, c: [.1, .2, .3], filter: 'crisp' }, id);
      expect([p.exp, p.warm, p.tint, p.sharp], name).toEqual([.3, -.2, .1, .5]);
      expect(L.presetOf(p), name).toBe(id);
      expect(L.FILTERS.some(f => f[0] === p.filter)).toBe(true);
    }
    expect(L.preset(L.preset(mine, 'cinematic'), 'original')).toEqual(mine);
  });
  it('are no longer marked after a change by hand', () => {
    expect(L.presetOf({ ...L.preset(mine, 'golden'), sat: .5 })).toBeUndefined();
    expect(L.presetOf({ ...L.plain(), mix: .4 })).toBe('original');
  });
});
