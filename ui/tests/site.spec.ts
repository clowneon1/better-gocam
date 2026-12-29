import { expect, test, type Page } from '@playwright/test';
import { preview, type PreviewServer } from 'vite';

// The built website, served under a sub-path-safe address like GitHub Pages does.
let server: PreviewServer, url = '';
test.beforeAll(async () => {
  server = await preview({ configFile: 'vite.site.config.ts', preview: { port: 0, host: '127.0.0.1' }, logLevel: 'silent' });
  const a = server.httpServer.address();
  url = `http://127.0.0.1:${typeof a === 'object' ? a!.port : a}/`;
});
test.afterAll(() => server.close());
// The demo moves all the time, which leaves a computer without a graphics card no time for anything else.
test.use({ contextOptions: { reducedMotion: 'reduce' } });
let errors: string[];
test.beforeEach(async ({ page }) => {
  errors = [];
  page.on('pageerror', e => errors.push(e.message));
  page.on('response', r => { if (r.status() >= 400) errors.push(`${r.status()} ${r.url()}`); });
  page.on('request', r => { if (!r.url().startsWith(url) && !/^(data|blob):/.test(r.url())) errors.push(`outside request ${r.url()}`); });
  await page.goto(url);
});
test.afterEach(() => expect(errors).toEqual([]));

const pixels = (page: Page) => page.locator('#scene').evaluate(async (c: HTMLCanvasElement) => {
  const o = new OffscreenCanvas(64, 36).getContext('2d')!;
  // The picture can only be read while it is being drawn, so ask for a new one.
  const z = document.querySelector<HTMLInputElement>('#zoom')!;
  return new Promise<number[]>(ok => { z.dispatchEvent(new Event('input')); requestAnimationFrame(() => { o.drawImage(c, 0, 0, 64, 36); ok([...o.getImageData(0, 0, 64, 36).data]); }); });
});
const colorful = (d: number[]) => { let s = 0; for (let i = 0; i < d.length; i += 4) s += Math.max(d[i], d[i + 1], d[i + 2]) - Math.min(d[i], d[i + 1], d[i + 2]); return s / (d.length / 4); };
test('the lake moves, and stands still for people who ask for less motion', async ({ page }) => {
  const now = () => page.locator('#ambient').evaluate((c: HTMLCanvasElement) => c.toDataURL());
  await expect(page.getByRole('button', { name: 'Cinematic' })).toHaveAttribute('aria-pressed', 'true');
  await page.waitForTimeout(300);
  const before = await now();
  await page.waitForTimeout(500);
  expect(await now()).toBe(before);
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  await expect.poll(now).not.toBe(before);
});
test('the demo shows the presets on the picture', async ({ page }) => {
  await expect(page.locator('#looks button')).toHaveCount(12);
  await expect(page.getByRole('button', { name: 'Cinematic' })).toHaveAttribute('aria-pressed', 'true');
  expect(colorful(await pixels(page))).toBeGreaterThan(10);
  await page.getByRole('button', { name: 'Grayscale' }).click();
  await expect.poll(async () => colorful(await pixels(page))).toBeLessThan(2);
  await page.getByRole('button', { name: 'Hold to see original' }).hover();
  await page.mouse.down();
  await expect.poll(async () => colorful(await pixels(page))).toBeGreaterThan(10);
  await page.mouse.up();
  await expect.poll(async () => colorful(await pixels(page))).toBeLessThan(2);
});
test('the demo zooms and mirrors, by keyboard too', async ({ page }) => {
  await expect(page.getByRole('button', { name: 'Cinematic' })).toHaveAttribute('aria-pressed', 'true');
  const before = await pixels(page);
  await page.getByRole('slider', { name: 'Zoom' }).focus();
  await page.keyboard.press('End');
  await expect(page.locator('#zoomed')).toHaveText('4.0×');
  expect(await pixels(page)).not.toEqual(before);
  await page.keyboard.press('Home');
  await page.getByRole('button', { name: 'Mirror' }).press('Enter');
  await expect(page.getByRole('button', { name: 'Mirror' })).toHaveAttribute('aria-pressed', 'true');
  const now = await pixels(page);
  let off = 0;
  for (let y = 0; y < 36; y++) for (let x = 0; x < 64; x++) off += Math.abs(now[(y * 64 + x) * 4] - before[(y * 64 + 63 - x) * 4]);
  expect(off / (64 * 36), 'left and right changed places').toBeLessThan(6);
});
test('the comparison is fair: it names its source, its limits and what GoPro does better', async ({ page }) => {
  const c = page.locator('#compare');
  await expect(c.getByRole('listitem')).toHaveCount(14);
  await expect(c.getByRole('link', { name: "GoPro's support page" })).toHaveAttribute('href', /^https:\/\/community\.gopro\.com\//);
  await expect(c).toContainText('Both stop at 1080p');
  await expect(c.locator('.ahead')).toContainText('Zoom');
});
test('the demo changes the lens', async ({ page }) => {
  await expect(page.getByRole('button', { name: 'Cinematic' })).toHaveAttribute('aria-pressed', 'true');
  const wide = await pixels(page);
  await page.getByRole('button', { name: 'Narrow' }).click();
  await expect(page.getByRole('button', { name: 'Narrow' })).toHaveAttribute('aria-pressed', 'true');
  expect(await pixels(page)).not.toEqual(wide);
});
test('offers the installer from the newest release, and says what to expect', async ({ page }) => {
  const get = page.locator('#get');
  await expect(get.getByRole('link', { name: 'Download for Windows 11' })).toHaveAttribute('href', 'https://github.com/clowneon1/better-gocam/releases/latest/download/better-gocam-setup.exe');
  await expect(get).toContainText('not signed');
  await expect(page.getByText('asks GitHub whether there is a newer version')).toBeVisible();
});
test('theme choice is remembered', async ({ page }) => {
  const b = page.getByRole('button', { name: /^Theme/ });
  await b.click(); await b.click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
});
test('fits a phone and links to real sections', async ({ page }) => {
  for (const width of [360, 768, 1360]) {
    await page.setViewportSize({ width, height: 800 });
    expect(await page.evaluate(() => [...document.querySelectorAll('main *')].filter(e => !e.closest('#looks,#ambient,pre') && e.getBoundingClientRect().right > innerWidth + 1).length), `${width}px`).toBe(0);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth), `no sideways scrolling at ${width}px`).toBe(0);
  }
  expect(await page.evaluate(() => [...document.querySelectorAll('a[href^="#"]')].every(a => document.querySelector(a.getAttribute('href')!)))).toBe(true);
});
