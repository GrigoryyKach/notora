// The part of `--selftest` that goes through the DOM of the real window: hotkeys, pickers, rendering, clicks on
// links, tags and checkboxes. The events are synthetic DOM events inside this one window; nothing is sent to the OS.

import { api } from '../api';
import { bridge } from '../state/bridge.svelte';
import { docs } from '../state/docs.svelte';
import { ui } from '../state/ui.svelte';
import { vault } from '../state/vault.svelte';
import { ws } from '../state/workspace.svelte';

export type Check = (name: string, fn: () => Promise<void> | void) => Promise<void>;

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function waitFor<T>(fn: () => T | null | undefined | false, ms = 4000, what = 'condition'): Promise<T> {
  const end = Date.now() + ms;
  for (;;) {
    const v = fn();
    if (v) return v;
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`);
    await wait(60);
  }
}

const key = (k: string, init: KeyboardEventInit = {}) =>
  window.dispatchEvent(new KeyboardEvent('keydown', { key: k, code: k.length === 1 ? `Key${k.toUpperCase()}` : k, bubbles: true, cancelable: true, ...init }));

export async function uiSteps(check: Check, expect: (c: unknown, m: string) => void) {
  const q = <T extends Element>(sel: string) => document.querySelector<T>(sel);
  const content = () => q<HTMLElement>('.cm-content');

  await check('opening a note by clicking it in the tree', async () => {
    ws.expandAll(vault.folders);
    const row = await waitFor(() => q<HTMLElement>('.tree-row[data-path="Welcome.md"]'), 4000, 'tree row');
    row.click();
    await waitFor(() => ws.tabs.active?.path === 'Welcome.md', 3000, 'tab');
    await waitFor(() => q('.cm-content'), 4000, 'editor');
  });

  await check('live preview hides syntax and shows links, callouts and the table as rendered', async () => {
    const view = (await waitFor(() => bridge.handle, 4000, 'editor handle')).view;
    view.dispatch({ selection: { anchor: 0 } });
    await wait(300);
    expect(q('.cm-callout-tip'), 'no callout');
    expect(q('.cm-wikilink[data-link="Ideas/Zettelkasten"]'), 'no wiki link');
    expect(q('.cm-table'), 'no table');
    expect(q('.cm-task-box'), 'no checkbox');
    expect(q('.props .prop'), 'no properties');
    const text = content()?.textContent ?? '';
    expect(!text.includes('[[Projects/Notora roadmap|the roadmap]]'), 'wiki link source is visible');
    expect(!text.includes('**live preview**'), 'bold marks are visible');
    // The last line (a link to a missing note) is drawn only once it scrolls into view.
    view.dispatch({ selection: { anchor: view.state.doc.length }, scrollIntoView: true });
    await waitFor(() => q('.cm-wikilink-unresolved[data-link="Missing note"]'), 2000, 'unresolved link marked');
    view.dispatch({ selection: { anchor: 0 }, scrollIntoView: true });
    await wait(200);
  });

  await check('a click in the empty space below the text puts the cursor at the end', async () => {
    const view = bridge.handle!.view;
    view.dispatch({ selection: { anchor: 0 } });
    const sc = q<HTMLElement>('.note-scroll')!;
    for (let i = 0; i < 8 && view.contentDOM.getBoundingClientRect().bottom > window.innerHeight; i++) {
      sc.scrollTop = sc.scrollHeight;
      await wait(300);
    }
    const rect = view.contentDOM.getBoundingClientRect();
    const y = Math.min(rect.bottom - 20, window.innerHeight - 30);
    const x = rect.left + 40;
    const el = document.elementFromPoint(x, y);
    expect(el && view.dom.contains(el), `the point below the text is not inside the editor (${el?.className})`);
    el!.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0, clientX: x, clientY: y, detail: 1 }));
    document.dispatchEvent(new MouseEvent('mouseup', { bubbles: true, button: 0, clientX: x, clientY: y }));
    await wait(200);
    sc.scrollTop = 0;
    expect(view.state.selection.main.head === view.state.doc.length, `cursor at ${view.state.selection.main.head} of ${view.state.doc.length}; posAt ${view.posAtCoords({ x, y }, false)}; target ${el!.className} y=${y} content ${Math.round(rect.top)}..${Math.round(rect.bottom)} scroll ${sc.scrollTop}/${sc.scrollHeight}`);
    view.dispatch({ selection: { anchor: 0 } });
    sc.scrollTop = 0;
  });

  await check('the cursor line shows its syntax', async () => {
    const view = bridge.handle!.view;
    const doc = view.state.doc.toString();
    // The cursor goes inside the link: its marks show, and only its.
    const at = doc.indexOf('the roadmap]]');
    view.dispatch({ selection: { anchor: at + 3 } });
    await wait(300);
    expect((content()?.textContent ?? '').includes('[[Projects/Notora roadmap|the roadmap]]'), 'syntax hidden on the cursor line');
    view.dispatch({ selection: { anchor: 0 } });
    await wait(300);
    expect(!(content()?.textContent ?? '').includes('[[Projects/Notora roadmap|the roadmap]]'), 'syntax not hidden again');
  });

  await check('a checkbox click toggles the task in the text', async () => {
    const box = await waitFor(() => [...document.querySelectorAll<HTMLInputElement>('.cm-task-box')].find((b) => !b.checked), 2000, 'open checkbox');
    const before = bridge.handle!.view.state.doc.toString();
    box.click();
    await wait(200);
    const after = bridge.handle!.view.state.doc.toString();
    expect(before !== after && after.split('[x]').length === before.split('[x]').length + 1, 'text unchanged');
  });

  await check('clicking a wiki link opens the note, and a tag opens the search', async () => {
    const link = await waitFor(() => q<HTMLElement>('.cm-wikilink[data-link="Ideas/Zettelkasten"]'), 2000, 'link');
    link.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0 }));
    await waitFor(() => ws.tabs.active?.path === 'Ideas/Zettelkasten.md', 3000, 'link target opened');
    ws.tabs.back();
    await waitFor(() => ws.tabs.active?.path === 'Welcome.md' && q('.cm-tag'), 4000, 'back to Welcome');
    const tag = await waitFor(() => q<HTMLElement>('.cm-tag'), 2000, 'tag');
    tag.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, cancelable: true, button: 0 }));
    expect(ui.searchOpen && ui.searchQuery.startsWith('tag:'), `search state: ${ui.searchQuery}`);
    ui.searchOpen = false;
  });

  await check('reading mode renders without any Markdown syntax and hides comments', async () => {
    ws.tabs.active!.mode = 'reading';
    await waitFor(() => q('.editor-pane[data-mode="reading"]'), 2000, 'reading mode');
    await wait(400);
    const text = content()?.textContent ?? '';
    expect(!text.includes('**') && !text.includes('[[') && !text.includes('==highlighted==') && !text.includes('%%'), 'syntax visible in reading mode');
    expect(bridge.handle!.view.state.readOnly, 'not read-only');
    ws.tabs.active!.mode = 'source';
    await wait(400);
    expect((content()?.textContent ?? '').includes('**live preview**'), 'source mode does not show the raw text');
    ws.tabs.active!.mode = 'live';
  });

  await check('hotkeys: Ctrl+Shift+F, Ctrl+E, Ctrl+, and Ctrl+Alt+Left', async () => {
    key('f', { ctrlKey: true, shiftKey: true });
    expect(ui.searchOpen, 'search did not open');
    ui.searchOpen = false;
    key('e', { ctrlKey: true });
    expect(ws.tabs.active?.mode === 'reading', `mode ${ws.tabs.active?.mode}`);
    key('e', { ctrlKey: true });
    expect(ws.tabs.active?.mode === 'live', `mode ${ws.tabs.active?.mode}`);
    key(',', { ctrlKey: true });
    expect(ui.settingsOpen, 'settings did not open');
    ui.settingsOpen = false;
    const open = ws.leftOpen;
    key('ArrowLeft', { ctrlKey: true, altKey: true });
    expect(ws.leftOpen === !open, 'left panel did not toggle');
    key('ArrowLeft', { ctrlKey: true, altKey: true });
    expect(ws.leftOpen === open, 'left panel did not toggle back');
  });

  await check('the quick switcher opens a note typed by its name', async () => {
    key('o', { ctrlKey: true });
    const input = await waitFor(() => q<HTMLInputElement>('.pick-input'), 2000, 'switcher');
    input.value = 'zettel';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await wait(200);
    expect(q('.pick-row.sel .pick-label')?.textContent?.toLowerCase().includes('zettel'), 'wrong first result');
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await waitFor(() => ws.tabs.active?.path === 'Ideas/Zettelkasten.md', 3000, 'note opened');
  });

  await check('the command palette lists commands with their hotkeys', async () => {
    key('p', { ctrlKey: true });
    const input = await waitFor(() => q<HTMLInputElement>('.pick-input'), 2000, 'palette');
    input.value = 'quick switcher';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    await wait(200);
    expect((q('.pick-row .pick-right')?.textContent ?? '').includes('Ctrl+O'), 'hotkey not listed');
    ui.modal = null;
  });

  await check('typing is saved by autosave and reaches the disk', async () => {
    const h = await waitFor(() => (bridge.handle?.path === 'Ideas/Zettelkasten.md' ? bridge.handle : null), 3000, 'editor of Zettelkasten');
    const end = h.view.state.doc.length;
    h.view.dispatch({ changes: { from: end, insert: '\nAutosave check line\n' } });
    expect(docs.flag('Ideas/Zettelkasten.md').dirty, 'not marked dirty');
    await waitFor(() => !docs.flag('Ideas/Zettelkasten.md').dirty, 4000, 'autosave');
    expect((await api.read('Ideas/Zettelkasten.md')).text.includes('Autosave check line'), 'not on disk');
  });

  await check('typing [[ offers notes and headings', async () => {
    const h = bridge.handle!;
    const { wikiCompletion } = await import('../editor/complete');
    const src = {
      files: () => vault.files,
      aliases: () => vault.aliases,
      tags: () => vault.tags.map((t) => t.tag),
      resolve: (t: string) => vault.links.resolve(t, h.path).path,
      noteInfo: (p: string) => api.noteInfo(p),
    };
    const { EditorState } = await import('@codemirror/state');
    const { CompletionContext } = await import('@codemirror/autocomplete');
    const res = await wikiCompletion(src)(new CompletionContext(EditorState.create({ doc: 'See [[Pasta' }), 11, true));
    expect(res && res.options.length > 0 && res.options[0].label === 'Pasta', `completions: ${JSON.stringify(res?.options.map((o) => o.label))}`);
    const res2 = await wikiCompletion(src)(new CompletionContext(EditorState.create({ doc: 'See [[Pasta#' }), 12, true));
    expect(res2 && res2.options.some((o) => o.label === 'Sauce'), 'heading completions');
  });
}
