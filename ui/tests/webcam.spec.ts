import { readdirSync } from 'node:fs';
import { expect, test } from './app';

const live = (page: import('@playwright/test').Page) => expect(page.locator('#nopic')).toHaveText('', { timeout: 20_000 });
const tab = (page: import('@playwright/test').Page, name: string) => page.getByRole('group', { name: 'Tabs' }).getByRole('button', { name });

test('opens on the Webcam tab with the live picture', async ({ app: { page, camera } }) => {
  await expect(tab(page, 'Webcam')).toHaveAttribute('aria-pressed', 'true');
  await live(page);
  await expect(page.locator('.tile b')).toHaveText(['Linear', '1080p', '50 Hz', '1.0×', 'Off']);
  await expect(page.getByRole('button', { name: 'Record', exact: true })).toHaveCount(0);
  expect((await camera('/gopro/webcam/status')).status).toBe(2);
});

test('changes lens, quality and light flicker', async ({ app: { page, camera } }) => {
  await live(page);
  await page.locator('[data-open="43"]').click();
  await expect(page.locator('.lens')).toHaveText(['Wide', 'Linear', 'Narrow', 'SuperView']);
  await page.locator('.lens', { hasText: 'Narrow' }).click();
  await expect(page.locator('[data-open="43"]')).toContainText('Narrow');
  await page.locator('[data-open="-1"]').click();
  await page.getByRole('button', { name: '720p' }).click();
  await expect(page.locator('[data-open="-1"]')).toContainText('720p');
  await page.locator('[data-open="134"]').click();
  await page.getByRole('button', { name: /60 Hz/ }).click();
  await expect(page.locator('[data-open="134"]')).toContainText('60 Hz');
  await live(page);
  const s = (await camera('/gopro/camera/state')).settings;
  expect([s['43'], s['134']]).toEqual([2, 2]);
});

test('switches between the tabs, and locks them while recording', async ({ app: { page } }) => {
  await live(page);
  await tab(page, 'Recording').click();
  await expect(page.locator('.preset')).toHaveCount(4);
  await live(page);
  await page.getByRole('button', { name: 'Record', exact: true }).click();
  await expect(page.getByRole('timer')).toBeVisible();
  await expect(tab(page, 'Webcam')).toBeDisabled();
  await page.getByRole('button', { name: 'Stop recording' }).click();
  await tab(page, 'Webcam').click();
  await expect(page.locator('[data-open="43"]')).toBeVisible();
  await expect(page.locator('.preset').first()).not.toBeVisible();
  await live(page);
});

test('says why there is no picture', async ({ app: { page, fault } }) => {
  await fault('refuse_webcam=1');
  await page.locator('[data-open="-1"]').click();
  await page.getByRole('button', { name: '720p' }).click();
  await expect(page.locator('#nopic')).toContainText('did not start its webcam picture');
  await fault('refuse_webcam=0');
  await live(page);
});

test('stops the camera while the window is hidden', async ({ app: { page, camera } }) => {
  await live(page);
  const hide = (v: boolean) => page.evaluate(h => { Object.defineProperty(document, 'hidden', { value: h, configurable: true }); document.dispatchEvent(new Event('visibilitychange')); }, v);
  await hide(true);
  await expect.poll(async () => (await camera('/gopro/webcam/status')).status, { timeout: 10_000 }).toBe(1);
  await hide(false);
  await expect.poll(async () => (await camera('/gopro/webcam/status')).status, { timeout: 10_000 }).toBe(2);
});

test('fits small windows', async ({ app: { page } }) => {
  for (const width of [960, 700]) {
    await page.setViewportSize({ width, height: 640 });
    await page.locator('[data-open="43"]').click();
    expect(await page.evaluate(() => { const b = document.querySelector('.pop')!.getBoundingClientRect(); return b.left >= 0 && b.right <= innerWidth && document.documentElement.scrollWidth <= innerWidth; }), `${width}px`).toBe(true);
    await page.keyboard.press('Escape');
  }
});

test('records the webcam picture to this computer', async ({ app: { page, dir } }) => {
  await live(page);
  await tab(page, 'Recording').click();
  await page.getByRole('button', { name: 'This computer', exact: true }).click();
  await expect(page.locator('.tile b')).toHaveText(['Linear', '1080p', '50 Hz']);
  await live(page);
  await page.getByRole('button', { name: 'Record', exact: true }).click();
  await expect(page.getByRole('timer')).toHaveText('0:02');
  await expect(page.getByRole('button', { name: /Mark highlight/ })).toHaveCount(0);
  await page.getByRole('button', { name: 'Stop recording' }).click();
  await expect(page.getByText('Saved to this computer')).toBeVisible();
  expect(readdirSync(dir)).toEqual([expect.stringMatching(/^GoCam .*\.mp4$/)]);
  // The tab remembers where to record.
  await tab(page, 'Webcam').click();
  await expect(page.getByRole('button', { name: 'Record', exact: true })).toHaveCount(0);
  await tab(page, 'Recording').click();
  await expect(page.getByRole('button', { name: 'This computer', exact: true })).toHaveAttribute('aria-pressed', 'true');
  await page.getByRole('button', { name: 'Memory card', exact: true }).click();
  await expect(page.locator('.preset')).toHaveCount(4);
});

test('says whether other apps can use the camera', async ({ app: { page } }) => {
  await expect(page.locator('.tools .left')).toHaveText(process.platform === 'win32' ? 'Ready for Zoom and OBS' : 'Not in Zoom or OBS on this system');
  await tab(page, 'Recording').click();
  await expect(page.locator('.tools .left')).not.toContainText('Zoom');
});
