// Reading and writing the drawing files of the canvas view.
//
// `.excalidraw` is the plain JSON of Excalidraw and is read and written freely. Obsidian's Excalidraw plugin keeps a
// drawing in a Markdown note (`.excalidraw.md`): its JSON sits in a `compressed-json` block (LZ-string, base64) or a
// plain `json` block. That format also carries text-element ids, embedded-file links and plugin settings, so Notora
// reads it but never writes it back: it is opened read-only with a "Save as .excalidraw" action.

import { decompressFromBase64 } from 'lz-string';

export interface DrawingData {
  type?: string;
  version?: number;
  source?: string;
  elements: Record<string, unknown>[];
  appState?: Record<string, unknown>;
  files?: Record<string, unknown>;
  [key: string]: unknown;
}

export const isExcalidrawMd = (p: string) => p.toLowerCase().endsWith('.excalidraw.md');

export function emptyDrawing(): DrawingData {
  return { type: 'excalidraw', version: 2, source: 'notora', elements: [], appState: {}, files: {} };
}

function checked(v: unknown): DrawingData {
  if (!v || typeof v !== 'object' || !Array.isArray((v as DrawingData).elements)) throw new Error('not an Excalidraw drawing');
  return v as DrawingData;
}

/** Parses a `.excalidraw` file. An empty file is an empty drawing; broken JSON throws. */
export function parseExcalidraw(text: string): DrawingData {
  const t = text.replace(/^﻿/, '').trim();
  if (!t) return emptyDrawing();
  return checked(JSON.parse(t));
}

/** The drawing inside an Obsidian Excalidraw note, from its `compressed-json` or `json` block. */
export function parseExcalidrawMd(text: string): DrawingData {
  const m = /```(compressed-json|json)\s*\r?\n([\s\S]*?)\r?\n?```/.exec(text.slice(Math.max(0, text.search(/^##\s+Drawing/m))));
  if (!m) throw new Error('no drawing in this note');
  if (m[1] === 'json') return checked(JSON.parse(m[2]));
  const json = decompressFromBase64(m[2].replace(/\s+/g, ''));
  if (!json) throw new Error('the compressed drawing could not be read');
  return checked(JSON.parse(json));
}

export function readDrawing(path: string, text: string): DrawingData {
  return isExcalidrawMd(path) ? parseExcalidrawMd(text) : parseExcalidraw(text);
}

/** The fields Excalidraw keeps in a saved file: elements, the few appState values that matter, and the images. */
export function serializeDrawing(elements: readonly unknown[], appState: Record<string, unknown>, files: Record<string, unknown>): string {
  const keep: Record<string, unknown> = {};
  for (const k of ['viewBackgroundColor', 'gridSize', 'gridModeEnabled'] as const) if (appState[k] !== undefined) keep[k] = appState[k];
  const doc = {
    type: 'excalidraw',
    version: 2,
    source: 'notora',
    // Deleted elements are dropped: they only matter for collaboration.
    elements: (elements as { isDeleted?: boolean }[]).filter((e) => !e.isDeleted),
    appState: keep,
    files,
  };
  return JSON.stringify(doc, null, 2);
}
