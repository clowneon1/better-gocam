/** The rules behind the demo on the website. The colors come from the app itself: `looks.bin` holds its preset tables. */
import type { Place } from '../src/view';

/** The four lenses the camera offers as a webcam. */
export const LENSES = ['Wide', 'SuperView', 'Linear', 'Narrow'];
export const SIZE = 17;
const bytes = SIZE ** 3 * 3;
/** Small numbers in the format graphics cards take, for 0 to 255. */
const HALF = Uint16Array.from({ length: 256 }, (_, i) => {
  if (!i) return 0;
  const v = i / 255, e = Math.floor(Math.log2(v));
  return ((e + 15) << 10) + Math.round((v / 2 ** e - 1) * 1024);
});
/** The table of one preset, ready for the same drawing code the app uses. */
export function tableAt(all: Uint8Array, n: number): Uint16Array {
  const from = all.subarray(n * bytes, (n + 1) * bytes), t = new Uint16Array(SIZE ** 3 * 4);
  if (from.length !== bytes) throw new Error('no such preset');
  for (let i = 0; i < SIZE ** 3; i++) { for (let k = 0; k < 3; k++) t[i * 4 + k] = HALF[from[i * 3 + k]]; t[i * 4 + 3] = HALF[255]; }
  return t;
}
export const placeOf = (zoom: number, mirror: boolean): Place => { const a = (mirror ? -1 : 1) / zoom, e = 1 / zoom; return [a, 0, .5 - a / 2, 0, e, .5 - e / 2]; };
