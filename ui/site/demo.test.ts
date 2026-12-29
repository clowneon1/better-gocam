import { expect, it } from 'vitest';
import { hasPicture } from '../src/lens';
import * as d from './demo';

it('lowers the frame rate when a bigger size cannot keep up', () => {
  const s = { size: '1080p', fps: 240, lens: 'Wide' };
  expect(d.pickSize(s, '4K')).toEqual({ size: '4K', fps: 120, lens: 'Wide' });
  expect(d.pickSize(s, '5.3K').fps).toBe(60);
  expect(d.pickSize({ ...s, fps: 24 }, '5.3K').fps).toBe(24);
});
it('plays high frame rates slower', () => {
  expect([24, 30, 60, 240].map(d.speed)).toEqual([1, 1, .5, .125]);
  expect(d.note(120)).toBe('4× slow motion');
});
it('can draw every lens it offers', () => expect(d.LENSES.every(hasPicture)).toBe(true));
