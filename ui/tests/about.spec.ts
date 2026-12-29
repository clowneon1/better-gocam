import { test as base, expect } from './app';
import { github } from './github';

const test = base.extend<{ hub: Awaited<ReturnType<typeof github>> }>({
  hub: async ({}, use) => { const g = await github(); await use(g); g.close(); },
  updates: async ({ hub }, use) => use(hub.url),
});

test('says that a newer version is here, shows what is new and installs it', async ({ app: { page }, hub }) => {
  await page.getByRole('button', { name: 'Version 9.1.0 is here' }).click();
  const about = page.getByRole('dialog', { name: 'Better GoCam' });
  await expect(about.getByText(/^Version \d+\.\d+\.\d+$/)).toBeVisible();
  await expect(about.getByText('Sharper zoom.')).toBeVisible();
  await expect(about.getByText('Run it')).toHaveCount(0);
  await expect(about.getByText('3.0 MB.')).toBeVisible();
  expect(hub.asked, 'opening About soon after does not ask GitHub again').toBe(1);
  await about.getByRole('button', { name: 'Update now' }).click();
  await expect(about.getByText('Installing. Better GoCam closes and opens again.')).toBeVisible();
});
test('refuses an installer that is not the one GitHub lists', async ({ app: { page }, hub }) => {
  hub.evil = true;
  await page.getByRole('button', { name: 'Version 9.1.0 is here' }).click();
  await page.getByRole('button', { name: 'Update now' }).click();
  await expect(page.getByText('does not match what GitHub lists')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Update now' })).toBeEnabled();
});
test.describe('without news', () => {
  test.use({ hub: async ({}, use) => { const g = await github(); g.version = '0.0.1'; await use(g); g.close(); } });
  test('says that this is the newest version, and closes by key, button and a click beside it', async ({ app: { page } }) => {
    const open = page.getByRole('button', { name: 'About', exact: true }), about = page.getByRole('dialog');
    await open.click();
    await expect(about.getByText('You have the newest version')).toBeVisible();
    await expect(about.getByRole('button', { name: 'Update now' })).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(about).toBeHidden();
    await expect(open).toBeFocused();
    await open.click();
    await about.getByRole('button', { name: 'Close' }).click();
    await expect(about).toBeHidden();
    await open.click();
    await page.mouse.click(8, 400);
    await expect(about).toBeHidden();
  });
});
test.describe('without internet', () => {
  test.use({ hub: async ({}, use) => { const g = await github(); g.down = true; await use(g); g.close(); } });
  test('stays quiet until About is opened, and can try again', async ({ app: { page }, hub }) => {
    await expect(page.getByText('GitHub answered')).toHaveCount(0);
    await page.getByRole('button', { name: 'About', exact: true }).click();
    await expect(page.getByText('GitHub answered with an error (500)')).toBeVisible();
    hub.down = false;
    await page.getByRole('button', { name: 'Try again' }).click();
    await expect(page.getByRole('dialog').getByText('Version 9.1.0 is here')).toBeVisible();
  });
});
test('works without a camera, and not while recording', async ({ app: { page, fault } }) => {
  await page.getByRole('button', { name: 'Recording', exact: true }).click();
  await page.getByRole('button', { name: 'Record', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Stop recording' })).toBeVisible();
  await page.getByRole('button', { name: 'Version 9.1.0 is here' }).click();
  await expect(page.getByRole('button', { name: 'Update now' })).toBeDisabled();
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Stop recording' }).click();
  await fault('offline=1');
  await expect(page.getByText('Connect your camera')).toBeVisible();
  await page.getByRole('button', { name: 'Version 9.1.0 is here' }).click();
  await expect(page.getByRole('button', { name: 'Update now' })).toBeVisible();
});
