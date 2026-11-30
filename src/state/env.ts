// The editor's view of the app (`PreviewEnv`): link resolution against the vault, images from the vault as
// blob URLs, embedded notes, KaTeX, and what a click on a link or tag does.

import { api } from '../api';
import type { PreviewEnv } from '../editor/env';
import { mountReader } from '../editor/reader';
import { sliceForAnchor } from '../lib/anchor';
import { boardToSvg } from '../lib/boardSvg';
import { readDrawing } from '../lib/excalidrawFile';
import { parseCanvas } from '../lib/jsoncanvas';
import { extOf, isBoard, isDrawing } from '../lib/paths';
import { isDark } from './config.svelte';
import { t } from '../i18n/index.svelte';
import * as ops from './ops';
import { onFilesChanged } from './queries';
import { ui } from './ui.svelte';
import { vault } from './vault.svelte';

/** While a note is drawn for printing, everything is drawn light (diagrams, drawings). */
export const printState = { on: false };
const darkNow = () => !printState.on && isDark();

const MIME: Record<string, string> = {
  png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', svg: 'image/svg+xml', webp: 'image/webp', bmp: 'image/bmp', avif: 'image/avif', ico: 'image/x-icon', pdf: 'application/pdf',
};

const urls = new Map<string, Promise<string | null>>();

/** A blob URL for a vault file (cached until the file changes). */
export function fileUrl(path: string): Promise<string | null> {
  let p = urls.get(path);
  if (!p) {
    p = api
      .readBytes(path)
      .then((bytes) => URL.createObjectURL(new Blob([bytes as BlobPart], { type: MIME[extOf(path)] ?? 'application/octet-stream' })))
      .catch(() => null);
    urls.set(path, p);
  }
  return p;
}

/** Called for paths that changed on disk: their cached images are reloaded next time. */
export function forgetFileUrls(paths: string[]) {
  for (const p of paths) {
    const old = urls.get(p);
    if (old) void old.then((u) => u && URL.revokeObjectURL(u));
    urls.delete(p);
  }
}

let katex: Promise<typeof import('katex').default> | null = null;

function loadKatex() {
  katex ??= Promise.all([import('katex'), import('katex/dist/katex.min.css')]).then(([m]) => m.default);
  return katex;
}

export function renderMath(host: HTMLElement, tex: string, display: boolean) {
  host.textContent = tex;
  host.classList.add('cm-math-pending');
  void loadKatex()
    .then((k) => {
      host.textContent = '';
      k.render(tex, host, { displayMode: display, throwOnError: false, output: 'html', strict: 'ignore', trust: false });
      host.classList.remove('cm-math-pending');
    })
    .catch(() => undefined);
}

/** The environment for the editor showing `path` (or for a note embedded in it, at `depth` > 0). */
export function makeEnv(path: string, depth = 0): PreviewEnv {
  return {
    reading: false,
    depth,
    path,
    isResolved: (target) => vault.links.resolve(target, path).path !== null,
    imageUrl: async (target) => {
      const r = vault.links.resolve(target, path).path;
      return r ? fileUrl(r) : null;
    },
    mountEmbed(host, target, anchor, d) {
      let cleanup: (() => void) | null = null;
      let dead = false;
      const r = vault.links.resolve(target, path).path;
      if (!r) {
        host.textContent = target;
        host.classList.add('cm-embed-missing');
        return;
      }
      if (isDrawing(r) || isBoard(r)) {
        // A drawing or a board shows as a still picture; the editor for it opens from the title.
        host.classList.add('cm-embed-drawing');
        void api
          .read(r)
          .then(async ({ text }) => {
            if (dead) return;
            if (isBoard(r)) host.innerHTML = boardToSvg(parseCanvas(text));
            else {
              const mod = await import('../canvas/host');
              const svg = await mod.drawingToSvg(readDrawing(r, text), darkNow());
              if (!dead) host.replaceChildren(svg);
            }
          })
          .catch(() => (host.textContent = r));
        return () => {
          dead = true;
        };
      }
      void api
        .read(r)
        .then(({ text }) => {
          if (dead) return;
          cleanup = mountReader(host, sliceForAnchor(text, anchor), makeEnv(r, d));
        })
        .catch(() => (host.textContent = target));
      return () => {
        dead = true;
        cleanup?.();
      };
    },
    renderMath,
    renderMermaid: (host, source) => {
      void import('../lib/mermaidRender').then((m) => m.renderMermaid(host, source, darkNow()));
    },
    openLink: (target, anchor, newTab) => void ops.openLink(target, anchor, newTab, path),
    openUrl: (url) => void api.openLink(url),
    openTag: (tag) => ops.openSearch(`tag:${tag}`),
    hoverLink: (target, anchor, rect) => {
      ui.hover = { target, anchor, rect, from: path };
    },
    hoverEnd: () => {
      ui.hover = null;
    },
    query: {
      run: (source) => api.dqlRun(source, path),
      inline: (expr) => api.dqlInline(expr, path),
      onChanged: onFilesChanged,
      render: {
        openLink: (p, newTab) => ops.openFile(p, { newTab }),
        toggleTask: (p, line) => void ops.toggleTask(p, line),
        text: {
          empty: t('dv.empty'),
          results: (n, ms) => t('dv.results', { n, ms }),
          error: t('dv.error'),
          where: (line, col) => t('dv.where', { line, col }),
          task: t('dv.task'),
        },
      },
    },
  };
}
