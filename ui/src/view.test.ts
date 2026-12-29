import { describe, expect, it } from 'vitest';
import * as V from './view';

const z = (zoom: number, m = 1): V.Place => [m / zoom, 0, .5 - m / zoom / 2, 0, 1 / zoom, .5 - 1 / zoom / 2];
describe('position', () => {
  it('names what it does', () => {
    expect([V.value(V.flat(), 'zoom'), V.value(V.flat(), 'turn')]).toEqual(['1.0×', 'Off']);
    expect(V.value({ ...V.flat(), turn: 1, mirror: true }, 'turn')).toBe('90°, Mirrored');
    expect(V.value({ ...V.flat(), tilt: -2 }, 'turn')).toBe('-2.0°');
  });
  it('drags the picture with the pointer, and stops at the edge', () => {
    const v = { ...V.flat(), zoom: 2 };
    expect(V.drag(v, z(2), .25, 0)).toMatchObject({ x: -.5, y: 0 }); // half the room there is
    expect(V.drag(v, z(2), 0, -5).y).toBe(1);
    expect(V.drag(V.flat(), V.WHOLE, .5, .5)).toEqual(V.flat());
  });
  it('zooms with the wheel between 1 and 4', () => {
    expect(V.wheel(V.flat(), -100).zoom).toBeGreaterThan(1);
    expect(V.wheel(V.flat(), 100).zoom).toBe(1);
    expect(V.wheel({ ...V.flat(), zoom: 3.9 }, -900).zoom).toBe(4);
  });
  it('zooms smoothly but mirrors at once', () => {
    let p = V.glide(V.WHOLE, z(3)), n = 1;
    expect(p[0]).toBeLessThan(1);
    expect(p[0]).toBeGreaterThan(1 / 3);
    for (; p !== z(3) && n < 40 && Math.abs(p[0] - 1 / 3) > 1e-9; n++) p = V.glide(p, z(3));
    expect(n).toBeLessThan(30);
    expect(V.glide(V.WHOLE, z(1, -1))).toEqual(z(1, -1));
  });
});
