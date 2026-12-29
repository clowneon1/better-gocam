import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { Page } from '@playwright/test';
import * as L from '../src/look';
import { expect, test } from './app';

const live = (page: Page) => expect(page.locator('#nopic')).toHaveText('', { timeout: 20_000 });
const part = (page: Page, name: string) => page.getByRole('group', { name: 'Controls' }).getByRole('button', { name }).click();
const tile = (page: Page, id: string) => page.locator(`[data-color="${id}"]`);
/** Average distance between red, green and blue in the shown picture: 0 is black and white. */
const colorful = (page: Page) => page.locator('#view').evaluate(async (v: HTMLCanvasElement) => {
  const c = new OffscreenCanvas(64, 36).getContext('2d')!;
  // The picture can only be read while it is being shown.
  await new Promise<void>(ok => { const go = () => { c.drawImage(v, 0, 0, 64, 36); const d = c.getImageData(0, 0, 64, 36).data; let s = 0; for (const x of d.filter((_, i) => i % 4 < 3)) s += x; if (s) ok(); else requestAnimationFrame(go); }; requestAnimationFrame(go); });
  const d = c.getImageData(0, 0, 64, 36).data;
  let s = 0;
  for (let i = 0; i < d.length; i += 4) s += Math.max(d[i], d[i + 1], d[i + 2]) - Math.min(d[i], d[i + 1], d[i + 2]);
  return s / (d.length / 4);
});
const slider = (page: Page, name: string) => page.getByRole('slider', { name });

test('sliders change the look, survive updates and are remembered', async ({ app: { page, dir } }) => {
  await live(page);
  await part(page, 'Color');
  await expect(page.locator('.tile b')).toHaveText(['0', '0', '0', '0', 'None']);
  await tile(page, 'light').click();
  const s = slider(page, 'Exposure'), b = (await s.boundingBox())!;
  await page.mouse.move(b.x + b.width / 2, b.y + b.height / 2);
  await page.mouse.down();
  await page.mouse.move(b.x + b.width * .7, b.y + b.height / 2, { steps: 5 });
  await page.waitForTimeout(2500); // the camera's status arrives meanwhile and must not interrupt the drag
  await page.mouse.move(b.x + b.width * .8, b.y + b.height / 2, { steps: 5 });
  await page.mouse.up();
  await expect(tile(page, 'light').locator('b')).toHaveText(/^\+(5[5-9]|6[0-5])$/);
  await expect.poll(() => { try { return JSON.parse(readFileSync(join(`${dir}-data`, 'settings.json'), 'utf8')).look.exp; } catch { return 0; } }).toBeGreaterThan(.5);
  await page.reload();
  await live(page);
  await part(page, 'Color');
  await expect(tile(page, 'light').locator('b')).toHaveText(/^\+/);
  await page.getByRole('button', { name: 'Reset all colors' }).click();
  await expect(tile(page, 'light').locator('b')).toHaveText('0');
});

test('filters change the picture, have a strength, and can be compared', async ({ app: { page } }) => {
  await live(page);
  await expect(page.locator('#cmp')).toBeHidden();
  expect(await colorful(page)).toBeGreaterThan(20);
  await part(page, 'Color');
  await tile(page, 'filter').click();
  for (const name of ['Natural', 'Soft portrait', 'Clean daylight', 'Golden hour', 'Grayscale']) await expect(page.locator('.filters').getByRole('button', { name, exact: true })).toBeVisible();
  // Each filter shows itself on the live picture.
  await expect.poll(() => page.locator('[data-filter="grayscale"] canvas').evaluate((c: HTMLCanvasElement) => { const d = c.getContext('2d')!.getImageData(80, 45, 1, 1).data; return d[3] === 255 && Math.abs(d[0] - d[2]) < 4; })).toBe(true);
  await expect(slider(page, 'Strength')).toBeHidden();
  await page.locator('[data-filter="grayscale"]').click();
  await expect(tile(page, 'filter')).toContainText('Grayscale');
  await expect.poll(() => colorful(page)).toBeLessThan(2);
  await slider(page, 'Strength').fill('0.5');
  await expect.poll(() => colorful(page)).toBeGreaterThan(8);
  await slider(page, 'Strength').fill('1');
  await expect.poll(() => colorful(page)).toBeLessThan(2);
  await page.keyboard.press('Escape');
  await page.locator('#cmp').hover();
  await page.mouse.down();
  await expect.poll(() => colorful(page)).toBeGreaterThan(20);
  await page.mouse.up();
  await expect.poll(() => colorful(page)).toBeLessThan(2);
  // Recordings keep the camera's own colors, so that tab shows them.
  await page.getByRole('group', { name: 'Tabs' }).getByRole('button', { name: 'Recording' }).click();
  await page.getByRole('button', { name: 'This computer', exact: true }).click();
  await live(page);
  await expect.poll(() => colorful(page)).toBeGreaterThan(20);
});

test('adds a filter file, and explains a broken one', async ({ app: { page, dir } }) => {
  await live(page);
  await part(page, 'Color');
  await tile(page, 'filter').click();
  const bad = join(dir, 'broken.cube'), good = join(dir, 'My mono.cube');
  writeFileSync(bad, 'LUT_3D_SIZE 2\n0 0 0\n');
  writeFileSync(good, 'LUT_3D_SIZE 2\n' + [0, 1, 2, 3, 4, 5, 6, 7].map(i => { const y = (i & 1) * .2126 + (i >> 1 & 1) * .7152 + (i >> 2) * .0722; return `${y} ${y} ${y}\n`; }).join(''));
  await page.locator('input[type=file]').setInputFiles(bad);
  await expect(page.getByRole('alert')).toContainText('incomplete');
  await page.getByRole('button', { name: 'OK' }).click();
  await page.locator('input[type=file]').setInputFiles(good);
  await expect(tile(page, 'filter')).toContainText('My mono');
  await expect(page.locator('.filters').getByRole('button', { name: 'My mono', exact: true })).toHaveAttribute('aria-pressed', 'true');
  await expect.poll(() => colorful(page)).toBeLessThan(2);
});

test('deletes an added filter after asking, also when a preset uses it', async ({ app: { page, dir } }) => {
  await live(page);
  await part(page, 'Color');
  await tile(page, 'filter').click();
  const mono = join(dir, 'My mono.cube'), mine = page.locator('.filters').getByRole('button', { name: 'My mono', exact: true });
  const cube = (light: number) => 'LUT_3D_SIZE 2\n' + Array(8).fill(`${light} ${light} ${light}\n`).join('');
  writeFileSync(mono, cube(.5));
  await page.locator('input[type=file]').setInputFiles(mono);
  await expect(mine).toHaveAttribute('aria-pressed', 'true');
  await expect.poll(() => colorful(page)).toBeLessThan(2);
  await page.getByRole('button', { name: 'Save current as preset' }).click();
  await page.getByLabel('Name of the preset').fill('With mono');
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-own]')).toHaveCount(1);
  if (!await mine.isVisible()) await tile(page, 'filter').click();
  await mine.hover();
  await page.getByRole('button', { name: 'Delete My mono' }).click();
  await expect(page.locator('#toast')).toContainText('One of your presets uses it');
  await page.getByRole('button', { name: 'Keep' }).click();
  await expect(mine).toHaveAttribute('aria-pressed', 'true');
  await mine.hover();
  await page.getByRole('button', { name: 'Delete My mono' }).click();
  await page.getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(mine).toHaveCount(0);
  await expect(tile(page, 'filter')).toContainText('None');
  await expect.poll(() => colorful(page)).toBeGreaterThan(20);
  await page.locator('[data-own]').click(); // still works, without the filter
  await expect(page.locator('[data-own]')).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByRole('alert')).toHaveCount(0);
  await page.reload();
  await live(page);
  await part(page, 'Color');
  await tile(page, 'filter').click();
  await expect(page.locator('.filters')).toBeVisible();
  await expect(mine).toHaveCount(0);
});

/** Popups slide in. Places measured before that ends are a few points off. */
const settled = (page: Page) => page.locator('.pop').evaluate(e => Promise.all(e.getAnimations().map(a => a.finished)).then(() => {}));
test('grading wheels and curve work with mouse and keyboard', async ({ app: { page } }) => {
  await live(page);
  await part(page, 'Grading');
  await tile(page, 'w0').click();
  const w = page.getByRole('slider', { name: 'Shadows color' });
  await settled(page);
  const b = (await w.boundingBox())!;
  await page.mouse.click(b.x + b.width * .2, b.y + b.height / 2);
  await expect(tile(page, 'w0').locator('b')).toHaveText('60');
  await expect(w).toHaveAttribute('aria-valuetext', /180 degrees/);
  await w.focus();
  await page.keyboard.press('ArrowRight');
  await expect(tile(page, 'w0').locator('b')).toHaveText('55');
  await page.locator('.pop').getByRole('button', { name: 'Reset' }).click();
  await expect(tile(page, 'w0').locator('b')).toHaveText('Neutral');
  await tile(page, 'curve').click();
  await page.locator('.curve').waitFor();
  await settled(page);
  const c = (await page.locator('.curve').boundingBox())!;
  await page.mouse.move(c.x + c.width / 2, c.y + c.height / 2);
  await page.mouse.down();
  await page.mouse.move(c.x + c.width / 2, c.y + c.height * .2, { steps: 4 });
  await page.mouse.up();
  await expect(tile(page, 'curve').locator('b')).toHaveText('Custom');
  await expect(slider(page, 'Middle')).toHaveValue('0.8');
});

test('fixes light by itself and picks white from the picture', async ({ app: { page } }) => {
  await live(page);
  await part(page, 'Color');
  await tile(page, 'light').click();
  await page.getByRole('button', { name: 'Fix automatically' }).click();
  await expect(page.locator('#cmp')).toBeVisible();
  await tile(page, 'warm').click();
  await page.getByRole('button', { name: 'Click something white' }).click();
  await expect(page.getByText('Click something white or grey')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByText('Click something white or grey')).toBeHidden();
  await tile(page, 'warm').click();
  await page.getByRole('button', { name: 'Click something white' }).click();
  await page.locator('#view').click({ position: { x: 150, y: 200 } });
  await expect(page.getByText('Click something white or grey')).toBeHidden();
  await expect(page.locator('#pic')).not.toHaveClass(/picking/);
});

test('the graphics card can be switched off, and stays off', async ({ app: { page } }) => {
  await live(page);
  const box = page.getByRole('checkbox', { name: 'Use graphics card' });
  await expect(box).toBeChecked();
  if (process.platform === 'win32') await expect(page.locator('.check + .tip')).not.toHaveText(/^Keeps/); // the card's name comes first
  await box.uncheck();
  await expect(page.locator('.panel')).toContainText('The processor does the video work now');
  await page.waitForTimeout(700);
  await live(page);
  await page.reload();
  await expect(box).not.toBeChecked();
  await live(page);
});

test('says so when the app refuses a color change', async ({ app: { page } }) => {
  await live(page);
  await part(page, 'Color');
  await page.route('**/api/look', r => r.request().method() === 'POST' ? r.fulfill({ status: 409, json: { error: 'That filter is no longer there.' } }) : r.continue());
  await tile(page, 'sat').click();
  await slider(page, 'Saturation').fill('0.4');
  await expect(page.getByRole('alert')).toContainText('no longer there');
  await expect(tile(page, 'sat').locator('b')).toHaveText('0');
});

test('color controls fit small windows', async ({ app: { page } }) => {
  for (const width of [960, 700]) {
    await page.setViewportSize({ width, height: 640 });
    for (const [p, ids] of [['Color', ['light', 'filter']], ['Grading', ['w2', 'curve']]] as const) {
      await part(page, p);
      for (const id of ids) {
        await tile(page, id).click();
        expect(await page.evaluate(() => { const b = document.querySelector('.pop')!.getBoundingClientRect(); return b.left >= 0 && b.right <= innerWidth && document.documentElement.scrollWidth <= innerWidth; }), `${id} at ${width}px`).toBe(true);
        await page.keyboard.press('Escape');
      }
    }
  }
});

test('presets set colors and grading with one click', async ({ app: { page } }) => {
  await live(page);
  const look = (name: string) => page.locator('.look', { hasText: name });
  await expect(page.locator('.look')).toHaveCount(12);
  await expect(look('Original')).toHaveAttribute('aria-pressed', 'true');
  // Each one shows itself on the live picture.
  const grey = (name: string) => look(name).locator('canvas').evaluate((c: HTMLCanvasElement) => { const d = c.getContext('2d')!.getImageData(80, 45, 1, 1).data; return d[3] < 255 ? 'empty' : Math.abs(d[0] - d[2]) < 4; });
  await expect.poll(() => grey('Grayscale')).toBe(true);
  expect(await grey('Vivid')).toBe(false);
  await part(page, 'Color');
  await tile(page, 'light').click();
  await slider(page, 'Exposure').fill('0.2');
  await look('Cinematic').click();
  await expect(look('Cinematic')).toHaveAttribute('aria-pressed', 'true');
  await expect(tile(page, 'light')).toContainText('+20');
  await part(page, 'Grading');
  await expect(page.locator('.tile b')).toHaveText(['30', 'Neutral', '25', 'Custom']);
  await look('Grayscale').click();
  await expect.poll(() => colorful(page)).toBeLessThan(2);
  await page.reload();
  await expect(look('Grayscale')).toHaveAttribute('aria-pressed', 'true');
  await look('Original').click();
  await expect.poll(() => colorful(page)).toBeGreaterThan(20);
});

test('saves your own presets with the lens, and deletes them after asking', async ({ app: { page } }) => {
  await live(page);
  const own = page.locator('[data-own]');
  await part(page, 'Color');
  await page.locator('[data-look="cinematic"]').click();
  await tile(page, 'light').click();
  await slider(page, 'Exposure').fill('0.25');
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Save current as preset' }).click();
  await page.getByLabel('Name of the preset').pressSequentially('Evening <b>', { delay: 120 }); // longer than a status update
  await page.keyboard.press('Enter');
  await expect(own).toHaveText(['Evening <b>']);
  await expect(own).toHaveAttribute('aria-pressed', 'true');
  // Something else, with another lens, and back.
  await page.locator('[data-look="mono"]').click();
  await part(page, 'Picture');
  await page.locator('[data-open="43"]').click();
  await page.locator('.lens', { hasText: 'Narrow' }).click();
  await expect(page.locator('[data-open="43"]')).toContainText('Narrow');
  await expect(own).toHaveAttribute('aria-pressed', 'false');
  await page.reload();
  await live(page);
  await own.click();
  await expect(page.locator('[data-open="43"]')).toContainText('Linear');
  await expect(own).toHaveAttribute('aria-pressed', 'true');
  await part(page, 'Color');
  await expect(tile(page, 'light')).toContainText('+25');
  await own.hover();
  await page.getByRole('button', { name: 'Delete Evening' }).click();
  await page.getByRole('button', { name: 'Keep' }).click();
  await expect(own).toHaveCount(1);
  await own.hover();
  await page.getByRole('button', { name: 'Delete Evening' }).click();
  await page.getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(own).toHaveCount(0);
});

/** Average brightness of the shown picture's left and right edge. */
const edges = (page: Page) => page.locator('#view').evaluate(async (v: HTMLCanvasElement) => {
  const c = new OffscreenCanvas(64, 36).getContext('2d')!, at = (x: number) => { const d = c.getImageData(x, 24, 2, 4).data; return [0, 1, 2].map(k => d[k]); };
  await new Promise<void>(ok => { const go = () => { c.drawImage(v, 0, 0, 64, 36); if (at(1).some(x => x > 40)) ok(); else requestAnimationFrame(go); }; requestAnimationFrame(go); });
  return [at(1), at(61)].map(([r, , b]) => r > b + 60 ? 'red' : b > r + 60 ? 'blue' : 'other').join(' ');
});
test('zooms, moves, turns, mirrors and freezes the picture, and presets keep it', async ({ app: { page } }) => {
  await live(page);
  await expect.poll(() => edges(page)).toBe('red blue');
  await tile(page, 'turn').click();
  await page.getByRole('button', { name: 'Mirror' }).click();
  await expect.poll(() => edges(page)).toBe('blue red');
  await expect(tile(page, 'turn')).toContainText('Mirrored');
  await page.getByRole('button', { name: 'Turn 90°' }).click();
  await page.getByRole('button', { name: 'Turn 90°' }).click();
  await expect.poll(() => edges(page)).toBe('red blue'); // mirrored and upside down
  await page.getByRole('group', { name: 'Rotate' }).getByRole('button', { name: 'Reset' }).click();
  await page.keyboard.press('Escape');
  // Scroll to zoom, then drag the red left edge into view.
  const b = (await page.locator('#view').boundingBox())!, x = b.x + b.width / 2, y = b.y + b.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.wheel(0, -700);
  await expect(tile(page, 'zoom')).toContainText('2.3');
  await expect.poll(() => edges(page)).not.toContain('red');
  await page.mouse.down();
  await page.mouse.move(x + b.width * .45, y, { steps: 4 });
  await page.mouse.move(x + b.width * .9, y, { steps: 4 });
  await page.mouse.up();
  await expect.poll(() => edges(page)).toContain('red');
  await page.getByRole('button', { name: 'Save current as preset' }).click();
  await page.getByLabel('Name of the preset').fill('Close');
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-own]')).toHaveAttribute('aria-pressed', 'true');
  await tile(page, 'zoom').click();
  await page.getByRole('group', { name: 'Zoom' }).getByRole('button', { name: 'Reset' }).click();
  await expect(tile(page, 'zoom')).toContainText('1.0');
  await page.locator('[data-own]').click();
  await expect(tile(page, 'zoom')).toContainText('2.3');
  // Frozen: the picture has a running clock, so only a still one stays the same.
  await page.getByRole('button', { name: 'Freeze' }).click();
  await expect(page.locator('#pic')).toHaveClass(/still/);
  const shot = () => page.locator('#view').screenshot().then(s => s.toString('base64'));
  let one = '';
  // Slow computers need a moment to show the last picture. The clock in it never stands still for 600 ms by itself.
  await expect.poll(async () => { one = await shot(); await page.waitForTimeout(600); return await shot() === one; }, { timeout: 10_000 }).toBe(true);
  await page.getByRole('button', { name: 'Frozen. Click to go on' }).click();
  await expect.poll(shot).not.toBe(one);
  await expect(page.getByText('Hotkeys'), 'only offered by the desktop app').toHaveCount(0);
});
test('the website shows the same presets as the app', async ({ app: { page } }) => {
  const file = join(import.meta.dirname, '../site/public/looks.bin'), token = await page.evaluate(() => sessionStorage.getItem('token')!), all: number[] = [];
  const half = (h: number) => { const e = h >> 10; return e ? (1 + (h & 1023) / 1024) * 2 ** (e - 15) : (h & 1023) / 2 ** 24; };
  for (const [id] of L.PRESETS) {
    const r = await fetch(new URL('/api/look/try', page.url()), { method: 'POST', headers: { 'x-token': token, 'content-type': 'application/json' }, body: JSON.stringify(L.preset({ ...L.plain(), exp: .3 }, id)) });
    new Uint16Array(await r.arrayBuffer()).forEach((v, i) => { if (i % 4 < 3) all.push(Math.round(Math.max(0, Math.min(1, half(v))) * 255)); });
  }
  // After changing a preset or filter: LOOKS=1 npx playwright test color -g website
  if (process.env.LOOKS) writeFileSync(file, Uint8Array.from(all));
  const saved = readFileSync(file);
  expect(saved.length).toBe(all.length);
  expect(all.filter((v, i) => Math.abs(v - saved[i]) > 1).length).toBe(0);
});
test('the window follows a preset chosen by hotkey, also back to the look it had before', async ({ app: { page } }) => {
  await live(page);
  const look = (id: string) => page.locator(`[data-look="${id}"]`);
  await look('grayscale').click();
  await page.getByRole('button', { name: 'Save current as preset' }).click();
  await page.getByLabel('Name of the preset').fill('Grey');
  await page.keyboard.press('Enter');
  await page.reload();
  await expect(look('grayscale')).toHaveAttribute('aria-pressed', 'true');
  // The app's update may arrive before its reply does.
  await page.route('**/api/look', async r => { const x = await r.fetch(); await new Promise(ok => setTimeout(ok, 400)); await r.fulfill({ response: x }); });
  await look('original').click();
  await expect(look('original')).toHaveAttribute('aria-pressed', 'true');
  await page.waitForTimeout(900);
  await page.evaluate(() => fetch('/api/look/use', { method: 'POST', headers: { 'x-token': sessionStorage.getItem('token')!, 'content-type': 'application/json' }, body: '{"name":"Grey"}' }));
  await expect(look('grayscale')).toHaveAttribute('aria-pressed', 'true');
  await expect.poll(() => colorful(page)).toBeLessThan(2);
});
