import { defineConfig } from '@playwright/test';
// Cloud computers have a few slow cores and no graphics card, so every picture is drawn by the processor.
const slow = !!process.env.CI;
export default defineConfig({ testDir: 'tests', testIgnore: process.env.DESKTOP ? ['**/studio.spec.ts', '**/webcam.spec.ts', '**/color.spec.ts'] : '**/desktop.spec.ts', fullyParallel: true, workers: slow ? 2 : 4, timeout: slow ? 90_000 : 30_000, expect: { timeout: slow ? 25_000 : 8_000 }, reporter: 'line', use: { viewport: { width: 1360, height: 860 }, screenshot: 'only-on-failure' } });
