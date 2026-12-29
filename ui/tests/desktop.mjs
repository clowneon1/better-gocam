// Runs the desktop window tests. Windows only: they drive the built app through WebView2.
import { spawnSync } from 'node:child_process';
process.exit(spawnSync('npx playwright test', { stdio: 'inherit', shell: true, env: { ...process.env, DESKTOP: '1' } }).status ?? 1);
