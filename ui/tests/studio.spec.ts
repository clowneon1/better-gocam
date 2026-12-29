import { readdirSync } from 'node:fs';
import { expect, test } from './app';
test.use({ tab: 'record' });

test('shows the camera, its presets and the live picture', async ({ app: { page } }) => {
  await expect(page.getByText('USB power, no battery')).toBeVisible();
  await expect(page.getByText('13 h 9 min left')).toBeVisible();
  await expect(page.locator('.preset')).toHaveCount(4);
  await expect(page.locator('[data-open="2"]')).toContainText('1080p');
  await expect(page.locator('#nopic')).toHaveText('', { timeout: 20_000 });
  const colours = await page.locator('#view').evaluate((c: HTMLCanvasElement) => createImageBitmap(c).then(b => new Promise<number>(done => {
    // The picture can only be read while it is being shown.
    const o = new OffscreenCanvas(b.width, b.height).getContext('2d')!, look = () => { o.drawImage(c, 0, 0); const n = new Set(o.getImageData(0, 0, b.width, b.height).data).size; if (n > 50) done(n); else requestAnimationFrame(look); };
    look();
  })));
  expect(colours).toBeGreaterThan(50);
});

test('records, marks a highlight, stops and saves the file', async ({ app: { page, dir } }) => {
  await page.getByRole('button', { name: 'Record', exact: true }).click();
  await expect(page.getByRole('timer')).toHaveText(/0:0\d/);
  await expect(page.locator('.preset').first()).not.toBeVisible();
  await page.getByRole('button', { name: 'Mark highlight' }).click();
  await expect(page.getByRole('button', { name: 'Mark highlight (1)' })).toBeVisible();
  await page.getByRole('button', { name: 'Stop recording' }).click();
  await expect(page.getByText('Saved to this computer')).toBeVisible();
  expect(readdirSync(dir)).toEqual(['GX011984.MP4']);
  await page.getByRole('button', { name: 'Close' }).click();
  await expect(page.getByText('Saved to this computer')).not.toBeVisible();
});

test('an older camera records and its file is saved', async ({ app: { page, dir, fault } }) => {
  await fault('offline=1&older=10');
  await expect(page.getByText('Connect your camera')).toBeVisible({ timeout: 20_000 });
  await fault('offline=0');
  await expect(page.locator('[data-open="2"]')).toContainText('1080p', { timeout: 20_000 });
  await expect(page.locator('[data-open="108"]')).toHaveCount(0); // it has no shapes to choose from
  await expect(page.getByText('Camera clock is wrong')).toHaveCount(0);
  await page.getByRole('button', { name: 'Record', exact: true }).click();
  await expect(page.getByRole('timer')).toHaveText(/0:0\d/);
  await page.getByRole('button', { name: 'Stop recording' }).click();
  await expect(page.getByText('Saved to this computer')).toBeVisible();
  expect(readdirSync(dir)).toEqual(['GX011984.MP4']);
});

test('switches to 5.3K and then dims frame rates it cannot do', async ({ app: { page, camera } }) => {
  await page.locator('[data-open="2"]').click();
  await expect(page.locator('.opt')).toHaveText(['5.3K', '4K', '2.7K', '1080p'], { useInnerText: true });
  await page.getByRole('button', { name: '5.3K', exact: true }).click();
  await expect(page.locator('[data-open="2"]')).toContainText('5.3K');
  expect((await camera('/gopro/camera/state')).settings['2']).toBe(100);
  await page.locator('[data-open="3"]').click();
  await expect(page.locator('.opt', { hasText: '100 fps' })).toBeDisabled();
  await expect(page.locator('.opt', { hasText: '50 fps' })).toBeEnabled();
  await page.keyboard.press('Escape');
  await expect(page.locator('.pop')).toHaveCount(0);
  await expect(page.locator('[data-open="3"]')).toBeFocused();
});

test('chooses a lens from pictures', async ({ app: { page } }) => {
  await page.locator('[data-open="121"]').click();
  await expect(page.locator('.lens')).toHaveCount(6);
  await page.locator('.lens', { hasText: 'HyperView' }).click();
  await expect(page.locator('[data-open="121"]')).toContainText('HyperView');
});

test('loads presets and changes panel settings', async ({ app: { page, camera } }) => {
  await page.locator('.preset', { hasText: 'Log' }).click();
  await expect(page.locator('[data-open="2"]')).toContainText('4K');
  await page.getByRole('group', { name: 'Color' }).getByRole('button', { name: 'HDR' }).click();
  await expect(page.getByRole('group', { name: 'Color' }).getByRole('button', { name: 'HDR' })).toHaveAttribute('aria-pressed', 'true');
  await page.getByLabel('Stop after').selectOption({ label: '30 seconds' });
  await expect.poll(async () => (await camera('/gopro/camera/state')).settings['156']).toBe(2);
});

test('keeps every click when settings are changed quickly', async ({ app: { page, camera } }) => {
  await page.evaluate(() => {
    const click = (s: string) => document.querySelector<HTMLElement>(s)!.click();
    click('[data-setting="184"][data-value="1"]'); click('[data-setting="135"][data-value="0"]'); click('[data-setting="183"][data-value="0"]');
  });
  await expect.poll(async () => { const s = (await camera('/gopro/camera/state')).settings; return [s['184'], s['135'], s['183']]; }).toEqual([1, 0, 0]);
});

test('takes a photo and returns to the same video preset', async ({ app: { page, dir } }) => {
  await page.getByRole('button', { name: 'Photo', exact: true }).click();
  await expect(page.getByText('Photo type')).toBeVisible();
  await page.getByRole('button', { name: 'Take photo' }).click();
  await expect(page.getByText('Saved to this computer')).toBeVisible();
  expect(readdirSync(dir)).toHaveLength(1);
  await page.getByRole('button', { name: 'Video', exact: true }).first().click();
  await expect(page.locator('.preset[aria-pressed=true]')).toContainText('Custom 2');
});

test('time lapse shows its own settings', async ({ app: { page } }) => {
  await page.getByRole('button', { name: 'Time lapse', exact: true }).first().click();
  await expect(page.locator('.preset', { hasText: 'Star trail' })).toBeVisible();
  await expect(page.locator('[data-open="2"]')).toContainText('4K');
});

test('offers to fix the clock', async ({ app: { page, camera } }) => {
  await expect(page.getByText('It says 1 January 2016')).toBeVisible();
  await page.getByRole('button', { name: "Set to this computer's time" }).click();
  await expect(page.getByText('Camera clock is wrong')).not.toBeVisible();
  expect((await camera('/gopro/camera/get_date_time')).date).toMatch(new RegExp(`^${new Date().getFullYear()}_`));
});

test('explains heat and a missing card, and recovers', async ({ app: { page, fault } }) => {
  await fault('hot=1');
  await expect(page.getByText('The camera is too hot to record')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Record', exact: true })).toBeDisabled();
  await fault('hot=0&no_card=1');
  await expect(page.getByText('There is no memory card in the camera')).toBeVisible();
  await fault('no_card=0');
  await expect(page.getByRole('button', { name: 'Record', exact: true })).toBeEnabled();
});

test('explains a camera that refuses to start, then works again', async ({ app: { page, fault } }) => {
  await fault('refuse_shutter=1');
  await page.getByRole('button', { name: 'Record', exact: true }).click();
  await expect(page.getByRole('alert')).toContainText('Try its own shutter button');
  await page.getByRole('button', { name: 'OK' }).click();
  await fault('refuse_shutter=0');
  await page.getByRole('button', { name: 'Record', exact: true }).click();
  await expect(page.getByRole('timer')).toBeVisible();
});

test('guides the user when unplugged and reconnects by itself', async ({ app: { page, fault } }) => {
  await fault('offline=1');
  await expect(page.getByRole('heading', { name: 'Connect your camera' })).toBeVisible();
  await fault('offline=0');
  await expect(page.getByRole('button', { name: 'Record', exact: true })).toBeVisible();
});

test('auto copy can be switched off', async ({ app: { page, dir } }) => {
  await page.getByRole('switch').uncheck();
  await page.getByRole('button', { name: 'Record', exact: true }).click();
  await page.getByRole('button', { name: 'Stop recording' }).click();
  await expect(page.getByRole('button', { name: 'Record', exact: true })).toBeVisible();
  await page.waitForTimeout(800);
  expect(readdirSync(dir)).toEqual([]);
});

test('has dark and light themes and remembers the choice', async ({ app: { page } }) => {
  const bg = () => page.evaluate(() => getComputedStyle(document.body).backgroundColor), theme = page.getByRole('button', { name: /^Theme/ });
  await page.emulateMedia({ colorScheme: 'dark' });
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await theme.click();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  await expect.poll(bg).toBe('rgb(233, 235, 238)');
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  await theme.click();
  await expect.poll(bg).toBe('rgb(27, 27, 29)');
});

test('fits a small window and hides the panel on request', async ({ app: { page } }) => {
  await page.setViewportSize({ width: 1024, height: 680 });
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await page.getByRole('button', { name: 'Show or hide settings' }).click();
  await expect(page.locator('.preset').first()).not.toBeVisible();
  await page.reload();
  await expect(page.locator('.preset').first()).toBeVisible(); // open again at every start
});
