// 0.3.0 steps of `--selftest`: drawings (Excalidraw) and boards (JSON Canvas).
// Events are synthetic DOM events inside this one window; nothing is sent to the OS.

import { api } from '../api';
import { canvasRegistry } from '../canvas/registry';
import { overlapping } from '../lib/boardOps';
import { parseCanvas } from '../lib/jsoncanvas';
import { docs } from '../state/docs.svelte';
import * as ops from '../state/ops';
import { vault } from '../state/vault.svelte';
import { ws } from '../state/workspace.svelte';
import type { Check } from './uisteps';

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function waitFor<T>(fn: () => T | null | undefined | false, ms = 8000, what = 'condition'): Promise<T> {
  const end = Date.now() + ms;
  for (;;) {
    const v = fn();
    if (v) return v;
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`);
    await wait(60);
  }
}

const q = <T extends Element>(sel: string) => document.querySelector<T>(sel);

/** Requests the page made that did not go to the app itself. */
function foreignRequests(): string[] {
  const own = location.origin;
  return performance
    .getEntriesByType('resource')
    .map((e) => e.name)
    .filter((n) => !n.startsWith(own) && !n.startsWith('blob:') && !n.startsWith('data:') && !n.startsWith('ipc:') && !n.includes('ipc.localhost'));
}

export async function uiSteps4(check: Check, expect: (c: unknown, m: string) => void) {
  await check('a canvas opens lazily, draws, saves, and reopens, with no network request', async () => {
    expect(!document.querySelector('.excalidraw'), 'Excalidraw was on screen before a canvas was opened');
    await ops.newCanvas();
    const tab = await waitFor(() => ws.tabs.active && ws.tabs.active.kind === 'canvas' && ws.tabs.active, 5000, 'the canvas tab');
    const path = tab.path;
    const ctl = await waitFor(() => canvasRegistry.current, 20000, 'the canvas to load');
    await waitFor(() => q('.excalidraw'), 10000, 'the Excalidraw element');
    await wait(900);
    ctl.addShape('rectangle', 40, 40, 160, 90);
    ctl.addShape('ellipse', 260, 60, 120, 120);
    // The change is written after a short delay; then the file on disk holds both shapes.
    await waitFor(() => docs.flag(path).dirty || docs.get(path)?.text.includes('rectangle'), 5000, 'the autosave to start');
    await docs.save(path);
    const text = (await api.read(path)).text;
    expect(text.includes('"rectangle"') && text.includes('"ellipse"'), `the saved file lacks the shapes: ${text.slice(0, 160)}`);
    const bad = foreignRequests();
    expect(bad.length === 0, `the canvas made requests outside the app: ${bad.join(', ')}`);
    const id = ws.tabs.active!.id;
    ws.tabs.close(id, true);
    await wait(400);
    ops.openFile(path, { newTab: true });
    const again = await waitFor(() => canvasRegistry.current, 20000, 'the canvas to reopen');
    await wait(900);
    const n = again.scene().elements.length;
    expect(n >= 2, `after reopening the drawing has ${n} elements`);
    ws.tabs.close(ws.tabs.active!.id, true);
    docs.forget([path]);
    await api.remove([path], 'permanent', '');
    await vault.refresh();
  });

  await check('an Obsidian Excalidraw note opens read-only', async () => {
    const drawing = { type: 'excalidraw', version: 2, elements: [{ id: 'q', type: 'rectangle', x: 0, y: 0, width: 80, height: 40 }], appState: {}, files: {} };
    const md = '---\nexcalidraw-plugin: parsed\n---\n\n# Excalidraw Data\n\n## Drawing\n```json\n' + JSON.stringify(drawing) + '\n```\n%%\n';
    await api.createFile('Obsidian drawing.excalidraw.md', md);
    await vault.refresh();
    ops.openFile('Obsidian drawing.excalidraw.md', { newTab: true });
    await waitFor(() => canvasRegistry.current, 20000, 'the canvas');
    await waitFor(() => Array.from(document.querySelectorAll('.canvas-bar .btn')).some((b) => (b.textContent ?? '').includes('.excalidraw')), 4000, 'the Save as button');
    const before = (await api.read('Obsidian drawing.excalidraw.md')).text;
    await wait(700);
    expect(canvasRegistry.current!.scene().elements.length === 1, 'the drawing was not loaded');
    expect(before === md, 'the note changed');
    ws.tabs.close(ws.tabs.active!.id, true);
    await api.remove(['Obsidian drawing.excalidraw.md'], 'permanent', '');
    await vault.refresh();
  });

  await check('a board: cards by double-click, Tab and Enter, auto-layout, and reopening', async () => {
    await ops.newBoard();
    const tab = await waitFor(() => ws.tabs.active && ws.tabs.active.kind === 'board' && ws.tabs.active, 5000, 'the board tab');
    const path = tab.path;
    const board = await waitFor(() => q<HTMLElement>('.board'), 5000, 'the board');
    await wait(250);
    const r = board.getBoundingClientRect();
    board.dispatchEvent(new MouseEvent('dblclick', { bubbles: true, cancelable: true, clientX: r.left + 200, clientY: r.top + 200 }));
    const editor = await waitFor(() => q<HTMLElement>('.bnode-edit .cm-content'), 4000, 'the card editor');
    editor.focus();
    const typed = (s: string) => document.execCommand('insertText', false, s);
    typed('Root');
    await wait(120);
    const key = (k: string, extra: KeyboardEventInit = {}) => {
      const target = q<HTMLElement>('.bnode-edit .cm-content') ?? board;
      target.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...extra }));
    };
    // Tab adds a child, Enter adds a sibling.
    key('Tab');
    await waitFor(() => (q('.bnode-edit .cm-content') as HTMLElement | null)?.closest('.bnode')?.getAttribute('data-id'), 3000, 'the child card');
    await wait(150);
    q<HTMLElement>('.bnode-edit .cm-content')!.focus();
    typed('Child one');
    await wait(120);
    key('Enter');
    await wait(250);
    q<HTMLElement>('.bnode-edit .cm-content')!.focus();
    typed('Child two');
    await wait(120);
    key('Escape');
    await wait(250);
    await docs.save(path);
    let doc = parseCanvas((await api.read(path)).text);
    expect(doc.nodes.length === 3, `expected 3 cards, found ${doc.nodes.length}`);
    expect(doc.edges.length === 2, `expected 2 edges, found ${doc.edges.length}`);
    const root = doc.nodes.find((n) => n.text === 'Root');
    expect(root, 'the root card has no text');
    expect(doc.nodes.map((n) => n.text).sort().join('|') === 'Child one|Child two|Root', `texts: ${doc.nodes.map((n) => n.text)}`);
    // Scramble the children, select the root and ask for the mind map.
    const rootEl = await waitFor(() => q<HTMLElement>(`.bnode[data-id="${root!.id}"]`), 3000, 'the root card');
    const rr = rootEl.getBoundingClientRect();
    rootEl.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, button: 0, clientX: rr.left + 20, clientY: rr.top + 10, pointerId: 1 }));
    window.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, button: 0, clientX: rr.left + 20, clientY: rr.top + 10, pointerId: 1 }));
    await wait(200);
    const layoutBtn = await waitFor(() => Array.from(document.querySelectorAll<HTMLButtonElement>('.btools .btn')).find((b) => (b.textContent ?? '').trim().length > 0), 3000, 'the Mind map button');
    layoutBtn.click();
    await wait(700);
    await docs.save(path);
    doc = parseCanvas((await api.read(path)).text);
    expect(overlapping(doc.nodes) === null, 'cards overlap after the layout');
    const kids = doc.nodes.filter((n) => n.id !== root!.id);
    expect(kids.every((k) => k.x > root!.x + root!.width), 'the children are not to the right of the root');
    ws.tabs.close(ws.tabs.active!.id, true);
    docs.forget([path]);
    await wait(300);
    ops.openFile(path, { newTab: true });
    await waitFor(() => document.querySelectorAll('.bnode').length === 3, 5000, 'three cards after reopening');
    ws.tabs.close(ws.tabs.active!.id, true);
    docs.forget([path]);
    await api.remove([path], 'permanent', '');
    await vault.refresh();
  });

  await check('a board that holds a file card counts as a backlink and its text is searchable', async () => {
    const board = { nodes: [{ id: 'a', type: 'text', text: 'zebracrossing idea', x: 0, y: 0, width: 250, height: 60 }, { id: 'b', type: 'file', file: 'Welcome.md', x: 300, y: 0, width: 400, height: 300 }], edges: [] };
    await api.createFile('Backlink board.canvas', JSON.stringify(board, null, '\t'));
    await vault.refresh();
    let linked = false;
    for (let i = 0; i < 80 && !linked; i++) {
      linked = (await api.backlinks('Welcome.md')).linked.some((b) => b.source === 'Backlink board.canvas');
      if (!linked) await wait(100);
    }
    expect(linked, 'the board is not among the backlinks of Welcome.md');
    const r = await api.search('zebracrossing', false);
    expect(r.files.some((f) => f.path === 'Backlink board.canvas'), 'board text not found by search');
    expect(vault.files.includes('Backlink board.canvas'), 'the board is not in the file list');
    await api.remove(['Backlink board.canvas'], 'permanent', '');
    await vault.refresh();
  });
}
