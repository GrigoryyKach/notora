/// <reference types="vitest/config" />
import { defineConfig, type Plugin } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// Excalidraw falls back to a CDN (esm.sh) for a font file that is not found next to the app. The canvas must never call
// out, so that address is rewritten to a path of the app's own origin, and the build stops if the CDN is still mentioned.
const noCdn = (): Plugin => ({
  name: 'notora-excalidraw-no-cdn',
  transform(code, id) {
    if (!id.includes('@excalidraw') || !code.includes('esm.sh')) return null;
    const out = code.replace(/`https:\/\/esm\.sh\/\$\{/g, '`${location.origin}/excalidraw-cdn-disabled/${');
    if (out.includes('esm.sh')) throw new Error('Excalidraw still mentions esm.sh in ' + id);
    return out;
  },
});

// Excalidraw ships 55 languages and a Mermaid converter (about 6 MB). Notora offers English, Russian and Ukrainian, and
// the converter is only used by Excalidraw's text-to-diagram dialog, which is not part of the app. The rest is left out.
const EMPTY = '\0notora:empty';
const slim = (): Plugin => ({
  name: 'notora-excalidraw-slim',
  enforce: 'pre',
  resolveId(source, importer) {
    if (source === '@excalidraw/mermaid-to-excalidraw') return '\0notora:mermaid';
    const m = /^\.\/locales\/(.+?)-[A-Z0-9]+\.js$/.exec(source);
    if (m && importer && importer.includes('@excalidraw') && !['en', 'ru-RU', 'uk-UA'].includes(m[1])) return EMPTY;
    return null;
  },
  load(id) {
    if (id === EMPTY) return 'export default {};';
    if (id === '\0notora:mermaid') return 'export const parseMermaidToExcalidraw = async () => { throw new Error("Mermaid diagrams are not available here"); };';
    return null;
  },
});

// Tauri expects the dev server on a fixed port.
export default defineConfig({
  plugins: [svelte(), noCdn(), slim()],
  clearScreen: false,
  define: { 'process.env.IS_PREACT': JSON.stringify('false') },
  server: { port: 1422, strictPort: true, watch: { ignored: ['**/src-tauri/**'] } },
  build: { target: 'es2022', outDir: 'dist', emptyOutDir: true, chunkSizeWarningLimit: 4000 },
  // Svelte resolves to its client build under test.
  resolve: process.env.VITEST ? { conditions: ['browser'] } : undefined,
  test: { include: ['src/**/*.test.ts'], environment: 'jsdom', testTimeout: 60000, css: false },
});
