import { test as base, expect, type Page } from '@playwright/test';
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

/** Each test gets its own simulated camera, its own copy of the real app service and an empty folder. */
export interface App { page: Page; dir: string; fault(q: string): Promise<unknown>; camera(path: string): Promise<any> }
const exe = (n: string) => resolve(import.meta.dirname, `../../target/debug/${n}${process.platform === 'win32' ? '.exe' : ''}`);
export function begin(name: string, args: string[]) {
  const p = spawn(exe(name), args, { stdio: ['ignore', 'pipe', 'inherit'] });
  const url = new Promise<string>((ok, no) => { p.stdout.on('data', d => { const u = /http:\S+/.exec(String(d)); if (u) ok(u[0]); }); p.on('exit', c => no(new Error(`${name} exited: ${c}`))); });
  return { p, url };
}
export const test = base.extend<{ app: App; tab: 'webcam' | 'record'; updates: string }>({
  tab: ['webcam', { option: true }],
  /** Address of a stand-in for GitHub. Without one the app never looks for updates. */
  updates: ['', { option: true }],
  app: async ({ page, tab, updates }, use, info) => {
    const dir = mkdtempSync(join(tmpdir(), 'studio-')), sim = begin('sim', ['0']), cam = await sim.url;
    const app = begin('service', [...(tab === 'record' ? ['--record'] : []), ...(updates ? ['--updates', updates] : []), '--camera', cam, '--save', dir, '--data', `${dir}-data`, '--preview-port', String(18600 + info.parallelIndex), '--output', `Local\\GoCamUi-${process.pid}-${info.testId}`]);
    const errors: string[] = [];
    page.on('pageerror', e => errors.push(e.message));
    await page.goto(await app.url);
    await expect(page.getByText('HERO12 Black')).toBeVisible();
    await use({ page, dir, fault: q => fetch(`${cam}/sim/fault?${q}`), camera: p => fetch(cam + p).then(r => r.json()) });
    for (const x of [app.p, sim.p]) { const gone = new Promise(r => x.once('exit', r)); x.removeAllListeners('exit'); const g = new Promise(r => x.once('exit', r)); x.kill(); await Promise.race([gone, g]); }
    for (const d of [dir, `${dir}-data`]) rmSync(d, { recursive: true, force: true });
    expect(errors).toEqual([]);
  },
});
export { expect };
