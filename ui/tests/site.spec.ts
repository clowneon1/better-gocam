import { expect, test } from '@playwright/test';
import { preview, type PreviewServer } from 'vite';

// The built website, served under a sub-path-safe address like GitHub Pages does.
let server: PreviewServer, url = '';
test.beforeAll(async () => {
  server = await preview({ configFile: 'vite.site.config.ts', preview: { port: 0, host: '127.0.0.1' }, logLevel: 'silent' });
  const a = server.httpServer.address();
  url = `http://127.0.0.1:${typeof a === 'object' ? a!.port : a}/`;
});
test.afterAll(() => server.close());
let errors: string[];
test.beforeEach(async ({ page }) => {
  errors = [];
  page.on('pageerror', e => errors.push(e.message));
  page.on('response', r => { if (r.status() >= 400) errors.push(`${r.status()} ${r.url()}`); });
  page.on('request', r => { if (!r.url().startsWith(url) && !/^(data|blob):/.test(r.url())) errors.push(`outside request ${r.url()}`); });
  await page.goto(url);
});
test.afterEach(() => expect(errors).toEqual([]));

test('the demo changes lens and really redraws the scene', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  const pixels = () => page.locator('#scene').evaluate((c: HTMLCanvasElement) => c.toDataURL());
  await page.waitForTimeout(300);
  const wide = await pixels();
  await page.getByRole('button', { name: /^Lens/ }).click();
  await page.getByRole('button', { name: 'HyperView' }).click();
  await expect(page.getByRole('button', { name: /^Lens/ })).toContainText('HyperView');
  expect(await pixels()).not.toBe(wide);
});
test('the demo follows the camera limits', async ({ page }) => {
  await page.getByRole('button', { name: /^Frame rate/ }).click();
  await expect(page.getByRole('button', { name: /240 fps/ })).toBeDisabled();
  await page.getByRole('button', { name: /120 fps/ }).click();
  await page.getByRole('button', { name: /^Resolution/ }).click();
  await page.getByRole('button', { name: '5.3K' }).click();
  await expect(page.getByRole('button', { name: /^Frame rate/ })).toContainText('60 fps');
});
test('the demo records and stops, by keyboard too', async ({ page }) => {
  await page.getByRole('button', { name: 'Record' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('timer')).toHaveText('0:01');
  await expect(page.getByRole('button', { name: 'Stop recording' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('status')).toContainText('original file');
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
    expect(await page.evaluate(() => [...document.querySelectorAll('main *')].filter(e => !e.closest('.finder,pre') && e.getBoundingClientRect().right > innerWidth + 1).length), `${width}px`).toBe(0);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth), `no sideways scrolling at ${width}px`).toBe(0);
  }
  expect(await page.evaluate(() => [...document.querySelectorAll('a[href^="#"]')].every(a => document.querySelector(a.getAttribute('href')!)))).toBe(true);
});
