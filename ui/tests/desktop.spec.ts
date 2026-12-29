import { chromium, expect, test } from '@playwright/test';
import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import { mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { begin } from './app';
import { github } from './github';

/** Drives the real desktop window (release build) against the simulated camera. */
test('desktop window records, remembers choices, stays in the tray and releases the camera on quit', async () => {
  test.skip(process.platform !== 'win32', 'The Mac window cannot be driven this way');
  // The first start of the window's browser part can take long on a cloud computer.
  const slow = !!process.env.CI;
  test.setTimeout(slow ? 240_000 : 60_000);
  const dir = mkdtempSync(join(tmpdir(), 'studio-desktop-')), save = join(dir, 'files'), sim = begin('sim', ['0']), cam = await sim.url, hub = await github();
  const usb = async () => (await fetch(`${cam}/gopro/camera/state`).then(r => r.json())).status['116'];
  const exe = resolve(import.meta.dirname, '../../target/release/better-gocam.exe'), data = join(dir, 'data');
  // Its own ports and name (set by STUDIO_CAMERA), so it can run beside the user's copy.
  const env = { ...process.env, STUDIO_CAMERA: cam, STUDIO_SAVE_DIR: save, STUDIO_DATA_DIR: data, STUDIO_UPDATES: hub.url, STUDIO_PORT: '47712', STUDIO_PREVIEW_PORT: '8656', WEBVIEW2_USER_DATA_FOLDER: join(dir, 'web'), WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9433' };
  const attach = async (p: ChildProcess) => {
    let browser = null;
    for (const end = Date.now() + (slow ? 90_000 : 15_000); !browser && p.exitCode === null && Date.now() < end;) browser = await chromium.connectOverCDP('http://127.0.0.1:9433').catch(() => new Promise<null>(r => setTimeout(() => r(null), 250)));
    if (!browser) {
      const service = await fetch('http://127.0.0.1:47712/').then(r => `answers ${r.status}`, () => 'does not answer');
      // Did the browser part get the port this test needs, and does anything listen there?
      const parts = spawnSync('powershell', ['-NoProfile', '-Command', "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | Where-Object { $_.CommandLine -match 'better-gocam.exe' -and $_.CommandLine -notmatch '--type=' } | ForEach-Object { 'port: ' + [regex]::Match($_.CommandLine, '--remote-debugging-port=[0-9]+').Value }; netstat -ano | Select-String ':9433'; 'Administrator: ' + ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators')"], { encoding: 'utf8' }).stdout.trim();
      throw new Error(`The window did not open. App: ${p.exitCode === null ? 'still running' : `ended with ${p.exitCode}`}. Its service ${service}. Browser parts:\n${parts}`);
    }
    let page = browser!.contexts()[0].pages()[0];
    for (let i = 0; !page && i < 20; i++) { await new Promise(r => setTimeout(r, 250)); page = browser!.contexts()[0].pages()[0]; }
    await expect(page.getByText('HERO12 Black')).toBeVisible();
    return page;
  };
  /** Starting it again only passes a message to the copy that runs. */
  const again = (...args: string[]) => new Promise<number | null>(r => spawn(exe, args, { env }).once('exit', r));
  const press = (k: string) => new Promise(r => spawn('powershell', ['-NoProfile', '-Command', `Add-Type -Namespace W -Name K -MemberDefinition '[DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, System.IntPtr e);'; $k = 17,18,16,${k.charCodeAt(0)}; foreach ($x in $k) { [W.K]::keybd_event($x, 0, 0, 0) }; [array]::Reverse($k); foreach ($x in $k) { [W.K]::keybd_event($x, 0, 2, 0) }`]).once('exit', r));
  const noWindow = () => fetch('http://127.0.0.1:9433/json').then(() => false, () => true);
  const launch = async () => {
    const p = spawn(exe, [], { env }), exited = new Promise<number | null>(r => p.once('exit', r)), page = await attach(p);
    // Asks the window to close, as the user would. Never forces it.
    const close = () => spawn('taskkill', ['/PID', String(p.pid)]);
    const quit = async () => { await again('--quit'); expect(await Promise.race([exited, new Promise(r => setTimeout(() => r('still running'), 10_000))])).toBe(0); };
    return { page, close, quit, p, exited };
  };
  let app = await launch();
  try {
    await expect(app.page.getByRole('button', { name: 'Webcam' })).toHaveAttribute('aria-pressed', 'true');
    await app.page.getByRole('button', { name: 'Recording', exact: true }).click();
    await expect(app.page.getByRole('button', { name: 'Record', exact: true })).toBeVisible();
    expect(await usb()).toBe(1);
    await app.page.getByRole('button', { name: 'Record', exact: true }).click();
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
    // Closing the window keeps the camera available from the tray.
    await app.page.getByRole('button', { name: 'Color', exact: true }).click();
    await app.page.locator('[data-color="filter"]').click();
    await app.page.locator('[data-filter="grayscale"]').click();
    app.close();
    await expect.poll(noWindow, { timeout: 10_000 }).toBe(true);
    await new Promise(r => setTimeout(r, 1500));
    expect(app.p.exitCode, 'still running in the tray').toBeNull();
    expect((await fetch('http://127.0.0.1:47712/')).status, 'still working').toBe(200);
    // Starting the app again brings the window back, with everything as it was.
    expect(await again()).toBe(0);
    const page = await attach(app.p);
    await page.getByRole('button', { name: 'Color', exact: true }).click();
    await expect(page.locator('[data-color="filter"]')).toContainText('Grayscale');
    // Hotkeys work while another window is in front. The test uses Ctrl+Alt+Shift, so it cannot meet the user's own.
    await page.getByRole('button', { name: 'Save current as preset' }).click();
    await page.getByLabel('Name of the preset').fill('Grey');
    await page.keyboard.press('Enter');
    await expect(page.locator('[data-own]')).toHaveCount(1);
    await page.getByLabel('Hotkeys').check();
    await page.locator('[data-look="original"]').click();
    await expect(page.locator('[data-color="filter"]')).toContainText('None');
    await expect(page.getByText('Already used by another app')).toHaveCount(0);
    await press('1');
    await expect(page.locator('[data-color="filter"]')).toContainText('Grayscale');
    await press('F');
    await expect(page.locator('#pic')).toHaveClass(/still/);
    await app.quit();
    expect(JSON.parse(readFileSync(join(data, 'settings.json'), 'utf8')).look.filter).toBe('grayscale');
    expect(await again('--quit'), 'nothing to quit is fine too').toBe(0);
    // An update closes the app properly, so the installer finds nothing running. The test server's installer is never started.
    app = await launch();
    await app.page.getByRole('button', { name: 'Version 9.1.0 is here' }).click();
    await app.page.getByRole('button', { name: 'Update now' }).click();
    expect(await Promise.race([app.exited, new Promise(r => setTimeout(() => r('still running'), 15_000))])).toBe(0);
    expect(await usb(), 'the camera is released').toBe(0);
  } finally {
    hub.close();
    app.p.kill();
    sim.p.removeAllListeners('exit');
    sim.p.kill();
    await new Promise(r => setTimeout(r, 1000));
    try { rmSync(dir, { recursive: true, force: true }); } catch { /* the browser part may hold files a little longer */ }
  }
});
