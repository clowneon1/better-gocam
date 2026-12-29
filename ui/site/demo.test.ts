import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, it } from 'vitest';
import { hasPicture } from '../src/lens';
import { applyTable, PRESETS } from '../src/look';
import * as d from './demo';

const all = new Uint8Array(readFileSync(join(import.meta.dirname, 'public/looks.bin')));
const show = (n: number, c: number[]) => [...applyTable({ data: Uint8ClampedArray.from([...c, 255]), width: 1, height: 1 } as ImageData, d.tableAt(all, n)).data].slice(0, 3);
it('has a table for every preset of the app', () => {
  expect(all.length).toBe(PRESETS.length * d.SIZE ** 3 * 3);
  const grey = PRESETS.findIndex(p => p[0] === 'grayscale'), [r, g, b] = show(grey, [200, 90, 40]);
  expect(Math.max(r, g, b) - Math.min(r, g, b)).toBeLessThan(3);
  expect(show(PRESETS.findIndex(p => p[0] === 'vivid'), [200, 90, 40])).not.toEqual(show(0, [200, 90, 40]));
  expect(() => d.tableAt(all, PRESETS.length)).toThrow();
});
it('can draw every lens it offers', () => expect(d.LENSES.every(hasPicture)).toBe(true));
it('zooms into the middle and mirrors', () => {
  expect(d.placeOf(1, false)).toEqual([1, 0, 0, 0, 1, 0]);
  expect(d.placeOf(2, false)).toEqual([.5, 0, .25, 0, .5, .25]);
  expect(d.placeOf(1, true).slice(0, 3)).toEqual([-1, 0, 1]);
});
