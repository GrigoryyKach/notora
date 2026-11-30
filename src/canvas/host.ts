// The drawing canvas: Excalidraw (MIT) mounted into a plain element.
//
// This module and everything it imports (React, ReactDOM, Excalidraw, its stylesheet) is one lazy chunk: it is loaded by
// `import('../canvas/host')` the first time a drawing is opened, never at start-up. Fonts come from `/excalidraw-assets/`
// inside the app (see `assets.ts`); nothing is fetched from the network.

import './assets';
import '@excalidraw/excalidraw/index.css';
import * as Ex from '@excalidraw/excalidraw';
import { createElement as h, useEffect, useRef } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { serializeDrawing, type DrawingData } from '../lib/excalidrawFile';

/* eslint-disable @typescript-eslint/no-explicit-any */
type Json = Record<string, any>;

export const NOTE_PREFIX = 'notora-note:';

export interface CanvasOptions {
  data: DrawingData;
  dark: boolean;
  /** `en`, `ru` or `uk`. */
  lang: string;
  readOnly: boolean;
  grid: boolean;
  /** Called (debounced) with the new file text whenever the drawing changed. */
  onText: (text: string) => void;
  /** Opens the note a `[[Note]]` link or an embedded note points at. */
  openNote: (target: string, newTab: boolean) => void;
  /** Renders the note at `path` into `el`; returns a cleanup. */
  mountNote: (el: HTMLElement, path: string) => (() => void) | void;
}

export interface ExportOptions {
  background: boolean;
  scale: number;
  dark?: boolean;
}

export interface CanvasController {
  update(p: Partial<Pick<CanvasOptions, 'dark' | 'lang' | 'grid' | 'readOnly'>>): void;
  /** Replaces the scene (after the file changed on disk). */
  load(data: DrawingData): void;
  scene(): { elements: readonly Json[]; appState: Json; files: Json };
  text(): string;
  selectedLink(): { id: string; link: string } | null;
  setSelectedLink(link: string): boolean;
  insertImage(dataUrl: string, mime: string): Promise<void>;
  insertNote(path: string): void;
  /** Adds a plain shape (`rectangle`, `ellipse`, `diamond`) at scene coordinates; used by the self-test. */
  addShape(type: string, x: number, y: number, w: number, h: number): void;
  exportPng(o: ExportOptions): Promise<Uint8Array>;
  exportSvg(o: ExportOptions): Promise<string>;
  fit(): void;
  destroy(): void;
}

const LANGS: Record<string, string> = { en: 'en', ru: 'ru-RU', uk: 'uk-UA' };

function NoteEmbed(props: { path: string; mount: CanvasOptions['mountNote'] }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!ref.current) return;
    const done = props.mount(ref.current, props.path);
    return () => done?.();
  }, [props.path]);
  return h('div', { ref, className: 'nt-canvas-note' });
}

const rid = () => Math.random().toString(36).slice(2, 12) + Math.random().toString(36).slice(2, 12);

async function bytesOf(blob: Blob): Promise<Uint8Array> {
  return new Uint8Array(await blob.arrayBuffer());
}

export function mountCanvas(el: HTMLElement, o: CanvasOptions): CanvasController {
  const root: Root = createRoot(el);
  let api: any = null;
  let opts = { dark: o.dark, lang: o.lang, grid: o.grid, readOnly: o.readOnly };
  let lastText = '';
  let lastKey = '';
  let timer: ReturnType<typeof setTimeout> | null = null;
  let loaded = false;
  const queue: (() => void)[] = [];

  const initial = (data: DrawingData) => ({
    elements: Ex.restoreElements(data.elements as any, null, { refreshDimensions: false }),
    appState: { ...(data.appState ?? {}), collaborators: new Map() },
    files: data.files ?? {},
    scrollToContent: true,
  });

  const sceneText = () => {
    if (!api) return lastText;
    return serializeDrawing(api.getSceneElementsIncludingDeleted(), api.getAppState(), api.getFiles());
  };

  const onChange = (elements: readonly Json[], appState: Json, files: Json) => {
    if (!loaded) return;
    // Pointer movement and selection also call this; only a change of the drawing itself is saved.
    const key = `${Ex.getSceneVersion(elements as any)}|${Object.keys(files).length}|${appState.viewBackgroundColor}|${appState.gridModeEnabled}`;
    if (key === lastKey) return;
    lastKey = key;
    if (timer) clearTimeout(timer);
    timer = setTimeout(() => {
      timer = null;
      lastText = sceneText();
      o.onText(lastText);
    }, 250);
  };

  const render = () => {
    root.render(
      h(Ex.Excalidraw as any, {
        initialData: initial(o.data),
        excalidrawAPI: (a: any) => {
          api = a;
          // The first onChange after mounting is the load itself.
          setTimeout(() => {
            lastKey = (() => {
              const els = api.getSceneElementsIncludingDeleted();
              return `${Ex.getSceneVersion(els)}|${Object.keys(api.getFiles()).length}|${api.getAppState().viewBackgroundColor}|${api.getAppState().gridModeEnabled}`;
            })();
            loaded = true;
            lastText = sceneText();
            // Show the whole drawing when it opens.
            if (api.getSceneElements().length) api.scrollToContent(api.getSceneElements(), { fitToContent: true, animate: false });
            queue.splice(0).forEach((f) => f());
          }, 400);
        },
        onChange,
        theme: opts.dark ? 'dark' : 'light',
        langCode: LANGS[opts.lang] ?? 'en',
        viewModeEnabled: opts.readOnly,
        gridModeEnabled: opts.grid,
        autoFocus: false,
        // The keys of the app (Ctrl+O, Ctrl+P, …) keep working: Excalidraw listens on its own element only.
        handleKeyboardGlobally: false,
        aiEnabled: false,
        UIOptions: { canvasActions: { loadScene: false, saveToActiveFile: false, export: false, saveAsImage: false, toggleTheme: null }, tools: { image: true } },
        validateEmbeddable: (link: string) => link.startsWith(NOTE_PREFIX),
        renderEmbeddable: (element: Json) => (element.link?.startsWith(NOTE_PREFIX) ? h(NoteEmbed, { path: element.link.slice(NOTE_PREFIX.length), mount: o.mountNote }) : null),
        onLinkOpen: (element: Json, event: any) => {
          const stored = api?.getSceneElements().find((e: Json) => e.id === element.id)?.link ?? element.link;
          if (typeof stored === 'string' && stored.startsWith('[[')) {
            event.preventDefault();
            o.openNote(stored.slice(2, -2).split('|')[0], !!event.detail?.nativeEvent?.ctrlKey);
          } else if (typeof stored === 'string' && stored.startsWith(NOTE_PREFIX)) {
            event.preventDefault();
            o.openNote(stored.slice(NOTE_PREFIX.length), true);
          } else {
            // Web links are never opened from inside the drawing.
            event.preventDefault();
          }
        },
      }),
    );
  };
  render();

  const withApi = (f: () => void) => (api && loaded ? f() : queue.push(f));

  const exportAppState = (e: ExportOptions) => {
    const st = api.getAppState();
    return { ...st, exportBackground: e.background, exportWithDarkMode: !!e.dark, exportScale: e.scale, viewBackgroundColor: st.viewBackgroundColor };
  };
  const live = () => api.getSceneElements();

  return {
    update(p) {
      opts = { ...opts, ...p };
      render();
    },
    load(data) {
      withApi(() => {
        const els = Ex.restoreElements(data.elements as any, null, { refreshDimensions: false });
        api.addFiles(Object.values(data.files ?? {}));
        api.updateScene({ elements: els, appState: { ...(data.appState ?? {}) } });
        lastKey = '';
        lastText = serializeDrawing(els, data.appState ?? {}, data.files ?? {});
      });
    },
    scene: () => ({ elements: api?.getSceneElements() ?? [], appState: api?.getAppState() ?? {}, files: api?.getFiles() ?? {} }),
    text: () => (timer ? sceneText() : lastText),
    selectedLink() {
      if (!api) return null;
      const ids = Object.keys(api.getAppState().selectedElementIds ?? {});
      if (ids.length !== 1) return null;
      const e = api.getSceneElements().find((x: Json) => x.id === ids[0]);
      return e ? { id: e.id, link: e.link ?? '' } : null;
    },
    setSelectedLink(link) {
      if (!api) return false;
      const ids = Object.keys(api.getAppState().selectedElementIds ?? {});
      if (!ids.length) return false;
      const els = api.getSceneElementsIncludingDeleted().map((e: Json) => (ids.includes(e.id) ? Ex.newElementWith(e as any, { link: link || null } as any) : e));
      api.updateScene({ elements: els });
      return true;
    },
    async insertImage(dataUrl, mime) {
      const img = new Image();
      await new Promise<void>((res, rej) => {
        img.onload = () => res();
        img.onerror = () => rej(new Error('image'));
        img.src = dataUrl;
      });
      const id = rid();
      api.addFiles([{ id, dataURL: dataUrl, mimeType: mime, created: Date.now() }]);
      const st = api.getAppState();
      const scale = Math.min(1, 480 / Math.max(img.naturalWidth, 1));
      const w = Math.max(20, Math.round(img.naturalWidth * scale));
      const hgt = Math.max(20, Math.round(img.naturalHeight * scale));
      const cx = -st.scrollX + st.width / 2 / st.zoom.value;
      const cy = -st.scrollY + st.height / 2 / st.zoom.value;
      const [el] = Ex.restoreElements([{ type: 'image', id: rid(), x: cx - w / 2, y: cy - hgt / 2, width: w, height: hgt, fileId: id, status: 'saved', scale: [1, 1] } as any], null);
      api.updateScene({ elements: [...api.getSceneElementsIncludingDeleted(), el], appState: { selectedElementIds: { [el.id]: true } } });
    },
    insertNote(path) {
      const st = api.getAppState();
      const cx = -st.scrollX + st.width / 2 / st.zoom.value;
      const cy = -st.scrollY + st.height / 2 / st.zoom.value;
      const [el] = Ex.restoreElements([{ type: 'embeddable', id: rid(), x: cx - 190, y: cy - 150, width: 380, height: 300, link: NOTE_PREFIX + path } as any], null);
      api.updateScene({ elements: [...api.getSceneElementsIncludingDeleted(), el], appState: { selectedElementIds: { [el.id]: true } } });
    },
    addShape(type, x, y, w, hh) {
      const [el] = Ex.restoreElements([{ type, id: rid(), x, y, width: w, height: hh, strokeColor: '#1e1e1e', backgroundColor: '#b2f2bb', fillStyle: 'solid' } as any], null);
      api.updateScene({ elements: [...api.getSceneElementsIncludingDeleted(), el] });
    },
    async exportPng(e) {
      const blob: Blob = await Ex.exportToBlob({ elements: live(), appState: exportAppState(e), files: api.getFiles(), mimeType: 'image/png', exportPadding: 16, getDimensions: (w: number, hh: number) => ({ width: w * e.scale, height: hh * e.scale, scale: e.scale }) } as any);
      return bytesOf(blob);
    },
    async exportSvg(e) {
      const svg: SVGSVGElement = await Ex.exportToSvg({ elements: live(), appState: exportAppState(e), files: api.getFiles(), exportPadding: 16 } as any);
      return new XMLSerializer().serializeToString(svg);
    },
    fit() {
      api?.scrollToContent(api.getSceneElements(), { fitToContent: true, animate: false });
    },
    destroy() {
      if (timer) {
        clearTimeout(timer);
        timer = null;
        // A change that was still waiting is not lost.
        lastText = sceneText();
        o.onText(lastText);
      }
      root.unmount();
    },
  };
}

/** A static SVG of a drawing, for `![[drawing.excalidraw]]` in a note. */
export async function drawingToSvg(data: DrawingData, dark: boolean): Promise<SVGSVGElement> {
  const els = Ex.restoreElements(data.elements as any, null, { refreshDimensions: false }).filter((e: Json) => !e.isDeleted && e.type !== 'embeddable');
  const appState = { exportBackground: false, exportWithDarkMode: dark, viewBackgroundColor: (data.appState as Json | undefined)?.viewBackgroundColor ?? '#ffffff' };
  return (await Ex.exportToSvg({ elements: els, appState, files: (data.files ?? {}) as any, exportPadding: 12 } as any)) as SVGSVGElement;
}
