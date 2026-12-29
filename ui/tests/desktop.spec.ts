import { chromium, expect, test } from '@playwright/test';
import { spawn } from 'node:child_process';
import { mkdtempSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { begin } from './app';

/** Drives the real desktop window (release build) against the simulated camera. */
test('desktop window records, remembers the theme and releases the camera on exit', async () => {
  test.skip(process.platform !== 'win32', 'The Mac window cannot be driven this way');
  test.setTimeout(60_000);
  const dir = mkdtempSync(join(tmpdir(), 'studio-desktop-')), save = join(dir, 'files'), sim = begin('sim', ['0']), cam = await sim.url;
  const usb = async () => (await fetch(`${cam}/gopro/camera/state`).then(r => r.json())).status['116'];
  const launch = async () => {
    const p = spawn(resolve(import.meta.dirname, '../../target/release/studio.exe'), [], {
      env: { ...process.env, STUDIO_CAMERA: cam, STUDIO_SAVE_DIR: save, WEBVIEW2_USER_DATA_FOLDER: join(dir, 'web'), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9333' },
    });
    const exited = new Promise<number | null>(r => p.once('exit', r));
    let browser = null;
    for (let i = 0; !browser && i < 60; i++) browser = await chromium.connectOverCDP('http://127.0.0.1:9333').catch(() => new Promise<null>(r => setTimeout(() => r(null), 250)));
    expect(browser, 'the window opened').toBeTruthy();
    const page = browser!.contexts()[0].pages()[0];
    await expect(page.getByText('HERO12 Black')).toBeVisible();
    const quit = async () => {
      // Ask the window to close, as the user would. Never force it.
      spawn('taskkill', ['/PID', String(p.pid)]);
      expect(await Promise.race([exited, new Promise(r => setTimeout(() => r('still running'), 10_000))])).toBe(0);
    };
    return { page, quit, p };
  };
  let app = await launch();
  try {
    expect(await usb()).toBe(1);
    await app.page.getByRole('button', { name: 'Record' }).click();
    await app.page.getByRole('button', { name: 'Stop recording' }).click();
    await expect(app.page.getByText('Saved to this computer')).toBeVisible();
    expect(readdirSync(save)).toEqual(['GX011984.MP4']);
    await app.page.getByRole('button', { name: /^Theme/ }).click();
    await expect(app.page.locator('html')).toHaveAttribute('data-theme', 'light');
    await app.page.waitForTimeout(1500); // let the browser part write it to disk
    await app.quit();
    expect(await usb()).toBe(0);
    app = await launch();
    await expect(app.page.locator('html')).toHaveAttribute('data-theme', 'light');
    await app.quit();
  } finally {
    app.p.kill();
    sim.p.removeAllListeners('exit');
    sim.p.kill();
    await new Promise(r => setTimeout(r, 1000));
    try { rmSync(dir, { recursive: true, force: true }); } catch { /* the browser part may hold files a little longer */ }
  }
});
