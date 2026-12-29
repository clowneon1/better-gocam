import { defineConfig } from '@playwright/test';
export default defineConfig({ testDir: 'tests', testIgnore: process.env.DESKTOP ? ['**/studio.spec.ts', '**/webcam.spec.ts', '**/color.spec.ts'] : '**/desktop.spec.ts', fullyParallel: true, workers: 4, timeout: 30_000, expect: { timeout: 8_000 }, reporter: 'line', use: { viewport: { width: 1360, height: 860 }, screenshot: 'only-on-failure' } });
