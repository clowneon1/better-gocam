import { defineConfig } from 'vite';
// Relative addresses, so the site works under any GitHub Pages path or repository name.
export default defineConfig({ root: 'site', base: './', build: { outDir: '../dist-site', emptyOutDir: true, target: 'es2022' } });
