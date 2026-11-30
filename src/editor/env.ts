// What the editor needs from the app: a facet that carries link resolution, image loading and embedding.
// Keeping it behind a facet means the editor extensions have no import of the app's stores (testable alone).

import { Facet } from '@codemirror/state';
import type { QueryOut } from '../types';
import type { RenderEnv } from './queryRender';

export interface FileChange {
  paths: string[];
  /** Files were created or removed (not only edited). */
  structural: boolean;
}

export interface QueryEnv {
  run(source: string): Promise<QueryOut>;
  inline(expr: string): Promise<{ ok: boolean; value?: unknown; error?: { message: string } }>;
  render: RenderEnv;
  /** Called after files changed on disk; returns the way to stop listening. */
  onChanged(cb: (c: FileChange) => void): () => void;
}

export interface PreviewEnv {
  /** Reading mode: nothing is revealed for editing, comments are hidden, the document is rendered whole. */
  reading: boolean;
  /** Nesting level of embedded notes (0 for the main editor). */
  depth: number;
  /** Path of the note being edited. */
  path: string;
  /** Whether `[[target]]` points at an existing file. */
  isResolved(target: string): boolean;
  /** A URL for an image of the vault (a blob URL), or null when it does not exist. */
  imageUrl(target: string): Promise<string | null>;
  /** Renders an embedded note into `host`; returns a cleanup function. */
  mountEmbed(host: HTMLElement, target: string, anchor: string | null, depth: number): (() => void) | void;
  /** Draws a Mermaid diagram into `host` (the library loads on first use). */
  renderMermaid(host: HTMLElement, source: string): void;
  /** Renders TeX into `host` (KaTeX, loaded on first use). */
  renderMath(host: HTMLElement, tex: string, display: boolean): void;
  /** Opens a link target (wiki link or relative path). */
  openLink(target: string, anchor: string | null, newTab: boolean): void;
  /** Opens an external URL. */
  openUrl(url: string): void;
  /** A click on `#tag`: shows the notes that carry it. */
  openTag(tag: string): void;
  /** Ctrl-hover over a link: shows a preview of the note next to `rect`; `hoverEnd` hides it. */
  hoverLink(target: string, anchor: string | null, rect: DOMRect): void;
  hoverEnd(): void;
  /** Dataview: running queries and drawing their results. */
  query: QueryEnv;
}

export const defaultEnv: PreviewEnv = {
  reading: false,
  depth: 0,
  path: '',
  isResolved: () => true,
  imageUrl: async () => null,
  mountEmbed: () => undefined,
  renderMermaid: (host, source) => {
    host.textContent = source;
  },
  renderMath: (host, tex) => {
    host.textContent = tex;
  },
  openLink: () => undefined,
  openUrl: () => undefined,
  openTag: () => undefined,
  hoverLink: () => undefined,
  hoverEnd: () => undefined,
  query: {
    run: async () => ({ kind: 'table', headers: [], rows: [], groups: null, total: 0, ms: 0, error: null, touched: [], touchedAll: false }),
    inline: async () => ({ ok: true, value: null }),
    render: { openLink: () => undefined, toggleTask: () => undefined, text: { empty: '', results: () => '', error: '', where: () => '', task: '' } },
    onChanged: () => () => undefined,
  },
};

export const previewEnv = Facet.define<PreviewEnv, PreviewEnv>({
  combine: (values) => values[values.length - 1] ?? defaultEnv,
});

export interface WikiParts {
  target: string;
  anchor: string | null;
  alias: string | null;
  /** Offset of the target inside the link text (after the opening brackets). */
  targetStart: number;
  /** Offset where the alias starts (after `|`), or -1. */
  aliasStart: number;
}

/** Splits the text of `[[Note#Heading|alias]]` or `![[Note]]`. */
export function parseWiki(text: string): WikiParts {
  const open = text.startsWith('!') ? 3 : 2;
  const inner = text.slice(open, text.length - 2);
  const bar = inner.indexOf('|');
  const left = bar >= 0 ? inner.slice(0, bar) : inner;
  const alias = bar >= 0 ? inner.slice(bar + 1) : null;
  const hash = left.indexOf('#');
  const target = (hash >= 0 ? left.slice(0, hash) : left).trim();
  const anchor = hash >= 0 ? left.slice(hash + 1).trim() || null : null;
  return { target, anchor, alias, targetStart: open, aliasStart: bar >= 0 ? open + bar + 1 : -1 };
}
