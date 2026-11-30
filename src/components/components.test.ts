import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

// The components talk to Rust through `api`; in a test there is no Rust, so every call fails quietly.
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn(async () => undefined) }));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));
vi.mock('@tauri-apps/plugin-dialog', () => ({ open: vi.fn() }));
vi.mock('@tauri-apps/api/path', () => ({ documentDir: vi.fn(async () => 'C:\\Docs') }));

import { i18n } from '../i18n/index.svelte';
import { docs } from '../state/docs.svelte';
import { ui } from '../state/ui.svelte';
import { vault } from '../state/vault.svelte';
import { ws } from '../state/workspace.svelte';
import type { Entry } from '../types';
import FileTree from './FileTree.svelte';
import Properties from './Properties.svelte';
import TabStrip from './TabStrip.svelte';
import type { TextChange } from '../lib/properties';

const f = (path: string): Entry => ({ path, dir: false, size: 1, mtime: 0 });
const d = (path: string): Entry => ({ path, dir: true, size: 0, mtime: 0 });

let target: HTMLElement;
let app: ReturnType<typeof mount> | null = null;

beforeEach(() => {
  target = document.createElement('div');
  document.body.append(target);
  i18n.lang = 'en';
  ws.tabs.restore([], null);
  ws.expanded = new Set();
  ui.selection = { paths: new Set(), anchor: null };
  ui.renaming = null;
  ui.menu = null;
});

afterEach(() => {
  if (app) unmount(app);
  app = null;
  target.remove();
});

const show = (component: Parameters<typeof mount>[0], props: Record<string, unknown> = {}) => {
  app = mount(component, { target, props });
  flushSync();
};

describe('file tree', () => {
  beforeEach(() => {
    vault.entries = [d('Projects'), f('Projects/Plan.md'), d('Ideas'), f('Ideas/Zettelkasten.md'), f('Welcome.md'), f('logo.png'), f('script.py')];
  });

  const rows = () => [...target.querySelectorAll<HTMLElement>('.tree-row')];
  const names = () => rows().map((r) => r.querySelector('.tree-name')?.textContent);

  it('shows folders first, notes without their extension, other files muted', () => {
    show(FileTree);
    expect(names()).toEqual(['Ideas', 'Projects', 'logo.png', 'script.py', 'Welcome']);
    const muted = rows().filter((r) => r.classList.contains('muted')).map((r) => r.dataset.path);
    expect(muted).toEqual(['logo.png']);
  });

  it('expands and collapses a folder by clicking it', () => {
    show(FileTree);
    rows()[1].click();
    flushSync();
    expect(names()).toEqual(['Ideas', 'Projects', 'Plan', 'logo.png', 'script.py', 'Welcome']);
    rows()[1].click();
    flushSync();
    expect(names()).toHaveLength(5);
  });

  it('selects with Ctrl and Shift', () => {
    ws.expandAll(['Projects', 'Ideas']);
    show(FileTree);
    const click = (path: string, init: MouseEventInit = {}) => {
      target.querySelector<HTMLElement>(`[data-path="${path}"]`)!.dispatchEvent(new MouseEvent('click', { bubbles: true, ...init }));
      flushSync();
    };
    click('Welcome.md');
    expect([...ui.selection.paths]).toEqual(['Welcome.md']);
    click('logo.png', { ctrlKey: true });
    expect([...ui.selection.paths].sort()).toEqual(['Welcome.md', 'logo.png']);
    click('Ideas/Zettelkasten.md');
    click('Projects/Plan.md', { shiftKey: true });
    // A range over folders and files selects the files only.
    expect([...ui.selection.paths].sort()).toEqual(['Ideas/Zettelkasten.md', 'Projects/Plan.md']);
    const selectedRows = rows().filter((r) => r.classList.contains('selected'));
    expect(selectedRows).toHaveLength(2);
  });

  it('never selects a folder: a click only opens or closes it, and its menu leaves the selection alone', () => {
    show(FileTree);
    const click = (path: string, init: MouseEventInit = {}) => {
      target.querySelector<HTMLElement>(`[data-path="${path}"]`)!.dispatchEvent(new MouseEvent('click', { bubbles: true, ...init }));
      flushSync();
    };
    click('Welcome.md');
    expect([...ui.selection.paths]).toEqual(['Welcome.md']);
    click('Projects');
    expect(ws.expanded.has('Projects')).toBe(true);
    expect([...ui.selection.paths]).toEqual(['Welcome.md']);
    click('Projects', { ctrlKey: true });
    click('Ideas', { shiftKey: true });
    expect([...ui.selection.paths]).toEqual(['Welcome.md']);
    expect(rows().filter((r) => r.classList.contains('selected')).map((r) => r.dataset.path)).toEqual(['Welcome.md']);
    target.querySelector<HTMLElement>('[data-path="Ideas"]')!.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 5, clientY: 5 }));
    flushSync();
    expect(ui.menu?.items.some((i) => i.label === 'New note')).toBe(true);
    expect([...ui.selection.paths]).toEqual(['Welcome.md']);
  });

  it('the highlighted file follows the active tab', () => {
    ws.expandAll(['Projects']);
    show(FileTree);
    ws.tabs.open('Projects/Plan.md');
    flushSync();
    expect([...ui.selection.paths]).toEqual(['Projects/Plan.md']);
    expect(rows().filter((r) => r.classList.contains('selected')).map((r) => r.dataset.path)).toEqual(['Projects/Plan.md']);
    ws.tabs.open('Welcome.md', { newTab: true });
    flushSync();
    expect(rows().filter((r) => r.classList.contains('selected')).map((r) => r.dataset.path)).toEqual(['Welcome.md']);
  });

  it('opens an inline rename on double click and cancels it with Escape', () => {
    show(FileTree);
    target.querySelector<HTMLElement>('[data-path="Welcome.md"]')!.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    flushSync();
    expect(ui.renaming).toBe('Welcome.md');
    const input = target.querySelector<HTMLInputElement>('.tree-rename')!;
    expect(input).toBeTruthy();
    expect(input.value).toBe('Welcome');
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    flushSync();
    expect(ui.renaming).toBeNull();
    expect(target.querySelector('.tree-rename')).toBeNull();
  });

  it('opens the file menu with the items of the spec, split view, window and PDF included', () => {
    show(FileTree);
    target.querySelector<HTMLElement>('[data-path="Welcome.md"]')!.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 10, clientY: 10 }));
    flushSync();
    const items = ui.menu!.items.filter((i) => !i.separator);
    expect(items.map((i) => i.label)).toEqual([
      'Open in new tab', 'Open to the right', 'Open below', 'Open in new window', 'Export to PDF', 'Make a copy', 'Move file to…', 'Add to bookmarks', 'Show in system explorer', 'Rename', 'Delete',
    ]);
    expect(items.filter((i) => i.disabled)).toEqual([]);
  });

  it('opens the folder menu with search in folder and the canvas and board entries enabled', () => {
    show(FileTree);
    target.querySelector<HTMLElement>('[data-path="Projects"]')!.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 10, clientY: 10 }));
    flushSync();
    const items = ui.menu!.items.filter((i) => !i.separator);
    expect(items.map((i) => i.label)).toEqual([
      'New note', 'New folder', 'New canvas', 'New code file', 'New board', 'New base', 'Make a copy', 'Move folder to…', 'Search in folder', 'Add to bookmarks', 'Show in system explorer', 'Rename', 'Delete',
    ]);
    expect(items.filter((i) => i.disabled)).toEqual([]);
  });
});

describe('tab strip and mode switch', () => {
  it('lists the tabs, marks the active one and switches the view mode of that tab', () => {
    ws.tabs.defaultMode = 'live';
    ws.tabs.open('a.md');
    ws.tabs.open('b.md', { newTab: true });
    show(TabStrip, { store: ws.tabs, leaf: ws.activeLeaf });
    const tabs = [...target.querySelectorAll<HTMLElement>('.tab')];
    expect(tabs.map((t) => t.querySelector('.tab-name')?.textContent)).toEqual(['a', 'b']);
    expect(tabs[1].classList.contains('active')).toBe(true);

    const seg = [...target.querySelectorAll<HTMLButtonElement>('.seg-btn')];
    expect(seg.map((b) => b.getAttribute('aria-label'))).toEqual(['Reading', 'Live preview', 'Source']);
    expect(seg[1].classList.contains('on')).toBe(true);
    seg[2].click();
    flushSync();
    expect(ws.tabs.active?.mode).toBe('source');
    expect(ws.tabs.tabs[0].mode).toBe('live');
    expect(target.querySelectorAll('.seg-btn.on')).toHaveLength(1);
    expect(target.querySelector('.seg-btn.on')?.getAttribute('aria-label')).toBe('Source');
    seg[0].click();
    flushSync();
    expect(ws.tabs.active?.mode).toBe('reading');
  });

  it('closes a tab with its button and a middle click, and pins', () => {
    ws.tabs.open('a.md');
    ws.tabs.open('b.md', { newTab: true });
    ws.tabs.open('c.md', { newTab: true });
    show(TabStrip, { store: ws.tabs, leaf: ws.activeLeaf });
    const tab = (i: number) => [...target.querySelectorAll<HTMLElement>('.tab')][i];
    tab(0).querySelector<HTMLButtonElement>('.tab-close')!.click();
    flushSync();
    expect(ws.tabs.tabs.map((t) => t.path)).toEqual(['b.md', 'c.md']);
    tab(0).dispatchEvent(new MouseEvent('auxclick', { button: 1, bubbles: true }));
    flushSync();
    expect(ws.tabs.tabs.map((t) => t.path)).toEqual(['c.md']);
    ws.tabs.togglePin(ws.tabs.tabs[0].id);
    flushSync();
    expect(tab(0).classList.contains('pinned')).toBe(true);
    expect(tab(0).querySelector('.tab-close')).toBeNull();
  });

  it('shows the unsaved dot and back/forward state', () => {
    ws.tabs.open('a.md');
    ws.tabs.open('b.md');
    docs.flags['b.md'] = { dirty: true, conflict: null, missing: false, error: null, rev: 0 };
    show(TabStrip, { store: ws.tabs, leaf: ws.activeLeaf });
    expect(target.querySelector('.tab-dot')).not.toBeNull();
    const [back, fwd] = [...target.querySelectorAll<HTMLButtonElement>('.nav-btns .icon-btn')];
    expect(back.disabled).toBe(false);
    expect(fwd.disabled).toBe(true);
    back.click();
    flushSync();
    expect(ws.tabs.active?.path).toBe('a.md');
    expect(fwd.disabled).toBe(false);
  });

  it('offers the later stages in the more menu, disabled', () => {
    ws.tabs.open('a.md');
    show(TabStrip, { store: ws.tabs, leaf: ws.activeLeaf });
    target.querySelector<HTMLButtonElement>('.view-actions button[aria-haspopup]')!.click();
    flushSync();
    const items = ui.menu!.items.filter((i) => !i.separator);
    expect(items.map((i) => i.label)).toEqual([
      'Open in new tab', 'Open to the right', 'Open below', 'Open in new window', 'Rename', 'Move file to…', 'Add to bookmarks', 'Add file property', 'Find…', 'Replace…',
      'Export to PDF', 'Show in system explorer', 'Reveal in file tree', 'Delete file',
    ]);
    expect(items.filter((i) => i.disabled).map((i) => i.label)).toEqual(['Find…', 'Replace…']);
  });
});

describe('properties editor', () => {
  const doc = '---\ntags: [a]\nstatus: open\ndone: false\nrating: 3\n---\n';

  it('renders a row per property with an editor of the right type', () => {
    show(Properties, { block: doc, onchange: () => undefined, onraw: () => undefined });
    const keys = [...target.querySelectorAll<HTMLInputElement>('.prop-key')].map((i) => i.value);
    expect(keys).toEqual(['tags', 'status', 'done', 'rating']);
    expect(target.querySelector('.prop:nth-child(1) .pill')?.textContent).toContain('#a');
    expect(target.querySelector<HTMLInputElement>('.prop:nth-child(3) input[type=checkbox]')).not.toBeNull();
    expect(target.querySelector<HTMLInputElement>('.prop:nth-child(4) input[type=number]')?.value).toBe('3');
  });

  it('turns an edit into a text change that keeps the other properties', () => {
    const changes: TextChange[] = [];
    show(Properties, { block: doc, onchange: (c: TextChange) => changes.push(c), onraw: () => undefined });
    const text = target.querySelector<HTMLInputElement>('.prop:nth-child(2) .prop-input')!;
    text.value = 'closed';
    text.dispatchEvent(new Event('change', { bubbles: true }));
    expect(changes).toHaveLength(1);
    const next = doc.slice(0, changes[0].from) + changes[0].insert + doc.slice(changes[0].to);
    expect(next).toContain('status: closed');
    expect(next).toContain('rating: 3');

    const box = target.querySelector<HTMLInputElement>('input[type=checkbox]')!;
    box.checked = true;
    box.dispatchEvent(new Event('change', { bubbles: true }));
    expect(changes[1].insert).toContain('done: true');
  });

  it('adds and removes list items', () => {
    const changes: TextChange[] = [];
    show(Properties, { block: doc, onchange: (c: TextChange) => changes.push(c), onraw: () => undefined });
    const input = target.querySelector<HTMLInputElement>('.chip-input')!;
    input.value = 'b';
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    expect(changes[0].insert).toContain('tags: [a, b]');
    target.querySelector<HTMLButtonElement>('.pill-x')!.click();
    expect(changes[1].insert).not.toContain('tags: [ a');
  });

  it('removes a property', () => {
    const changes: TextChange[] = [];
    show(Properties, { block: doc, onchange: (c: TextChange) => changes.push(c), onraw: () => undefined });
    target.querySelector<HTMLButtonElement>('.prop:nth-child(4) .prop-del')!.click();
    expect(changes[0].insert).not.toContain('rating');
  });

  it('shows nothing for a note without properties, and offers the raw view for a broken header', () => {
    show(Properties, { block: '', onchange: () => undefined, onraw: () => undefined });
    expect(target.querySelector('.props')).toBeNull();
    unmount(app!);
    let raw = 0;
    app = mount(Properties, { target, props: { block: '---\na: [oops\n---\n', onchange: () => undefined, onraw: () => raw++ } });
    flushSync();
    target.querySelector<HTMLButtonElement>('.props-bad button')!.click();
    expect(raw).toBe(1);
  });
});
