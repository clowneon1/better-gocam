import { beforeEach, expect, test, vi } from 'vitest';
import { codecOf, Player } from './video';

test('reads the video kind the camera sends', () => {
  expect(codecOf(new Uint8Array([0, 0, 0, 1, 9, 16, 0, 0, 0, 1, 0x67, 0x64, 0, 0x2a, 0xac]))).toBe('avc1.64002a');
});
test('says nothing when the headers are missing or cut off', () => {
  expect(codecOf(new Uint8Array([0, 0, 1, 0x65, 0, 0, 1, 0x67, 1, 2, 3]))).toBeNull();
  expect(codecOf(new Uint8Array([0, 0, 1, 0x67, 0x64]))).toBeNull();
  expect(codecOf(new Uint8Array())).toBeNull();
});

const KEY = new Uint8Array([0, 0, 0, 1, 0x67, 0x64, 0, 0x2a, 0, 0, 1, 0x65, 1]), NEXT = new Uint8Array([0, 0, 1, 0x41, 1]);
/** Stands in for the browser's decoder, and can refuse the graphics card like the real one did. */
function fake(refuse: (c: VideoDecoderConfig) => boolean) {
  const all: any[] = [];
  const make = (i: VideoDecoderInit) => {
    const d: any = { state: 'unconfigured', decodeQueueSize: 0, got: 0, configure(c: VideoDecoderConfig) { d.config = c; d.state = 'configured'; }, close() { d.state = 'closed'; },
      fail() { d.state = 'closed'; i.error(new DOMException('Decoding error')); },
      decode() { d.got++; if (refuse(d.config)) d.fail(); else i.output({ close() {} } as VideoFrame); } };
    all.push(d);
    return d as VideoDecoder;
  };
  return { all, make };
}
beforeEach(() => { vi.stubGlobal('EncodedVideoChunk', class {}); });

test('moves to the processor when the graphics card refuses the video', () => {
  const f = fake(c => c.hardwareAcceleration !== 'prefer-software');
  let shown = 0;
  const p = new Player(() => shown++, f.make);
  p.push(true, 0, KEY); p.push(false, 1, NEXT);
  expect([shown, f.all.length]).toEqual([0, 1]);
  p.push(true, 2, KEY); p.push(false, 3, NEXT);
  expect(shown).toBe(2);
  p.close(); p.push(true, 4, KEY); // hidden and shown again: it remembers
  expect([shown, f.all.length, f.all[2].config.hardwareAcceleration]).toEqual([3, 3, 'prefer-software']);
});
test('one damaged picture does not give up the graphics card', () => {
  const f = fake(() => false), p = new Player(() => {}, f.make);
  p.push(true, 0, KEY); f.all[0].fail();
  p.push(false, 1, NEXT);
  expect(f.all.length).toBe(1);
  p.push(true, 2, KEY);
  expect(f.all[1].config.hardwareAcceleration).toBeUndefined();
});
test('waits for a key picture, and skips ahead when it falls behind', () => {
  const f = fake(() => false), p = new Player(() => {}, f.make);
  p.push(false, 0, NEXT);
  expect(f.all.length).toBe(0);
  p.push(true, 1, KEY); f.all[0].decodeQueueSize = 9;
  p.push(false, 2, NEXT); p.push(false, 3, NEXT);
  expect([f.all[0].state, f.all[0].got, f.all.length]).toEqual(['closed', 1, 1]);
});
test('follows the graphics card setting, and tries a failed card again when it is turned on', () => {
  let broken = true;
  const f = fake(c => broken && c.hardwareAcceleration !== 'prefer-software'), p = new Player(() => {}, f.make);
  const soft = () => f.all.at(-1).config.hardwareAcceleration === 'prefer-software';
  p.push(true, 0, KEY); p.push(true, 1, KEY);
  expect(soft()).toBe(true);
  broken = false;
  p.useCard(true); // no change, so nothing restarts
  expect(f.all.length).toBe(2);
  p.useCard(false); p.push(true, 2, KEY);
  expect([soft(), f.all.length]).toEqual([true, 3]);
  p.useCard(true); p.push(true, 3, KEY);
  expect([soft(), f.all.length]).toEqual([false, 4]);
});
