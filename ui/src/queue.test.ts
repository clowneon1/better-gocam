import { expect, it } from 'vitest';
import { Queue } from './queue';

const wait = (ms = 5) => new Promise<void>(r => setTimeout(r, ms));
function setup() {
  const log: string[] = [], busy: boolean[] = [], q = new Queue(b => busy.push(b));
  return { log, busy, q, add: (k: string, fail = false) => q.add(k, async () => { log.push(`start ${k}`); await wait(); log.push(`end ${k}`); if (fail) throw new Error(k); }) };
}
it('keeps a click made while another change is running, in order', async () => {
  const t = setup();
  t.add('a'); t.add('b');
  await wait(60);
  expect(t.log).toEqual(['start a', 'end a', 'start b', 'end b']);
  expect(t.busy.at(-1)).toBe(false);
});
it('ignores a double click, running or waiting', async () => {
  const t = setup();
  t.add('a'); t.add('a'); t.add('b'); t.add('b');
  await wait(60);
  expect(t.log.filter(x => x.startsWith('start'))).toEqual(['start a', 'start b']);
});
it('allows the same action again later, and carries on after a failure', async () => {
  const t = setup();
  t.add('a', true); t.add('b');
  await wait(60);
  t.add('a');
  await wait(30);
  expect(t.log.filter(x => x.startsWith('end'))).toEqual(['end a', 'end b', 'end a']);
});
