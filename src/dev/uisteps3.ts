// 0.2.1 steps of `--selftest`: per-element syntax reveal, auto-pairing, themed code files, and folders that are never selected.
// Events are synthetic DOM events inside this one window; nothing is sent to the OS.

import { api } from '../api';
import { applyTheme, cfg } from '../state/config.svelte';
import { bridge } from '../state/bridge.svelte';
import * as ops from '../state/ops';
import { ui } from '../state/ui.svelte';
import { vault } from '../state/vault.svelte';
import { ws } from '../state/workspace.svelte';
import type { Check } from './uisteps';

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
const NL = String.fromCharCode(10);

async function waitFor<T>(fn: () => T | null | undefined | false, ms = 5000, what = 'condition'): Promise<T> {
  const end = Date.now() + ms;
  for (;;) {
    const v = fn();
    if (v) return v;
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`);
    await wait(60);
  }
}

function luminance(css: string): number {
  const m = /rgba?\((\d+),\s*(\d+),\s*(\d+)/.exec(css);
  if (!m) return -1;
  return (0.2126 * Number(m[1]) + 0.7152 * Number(m[2]) + 0.0722 * Number(m[3])) / 255;
}

export async function uiSteps3(check: Check, expect: (c: unknown, m: string) => void) {
  const q = <T extends Element>(sel: string) => document.querySelector<T>(sel);

  await check('a folder in the tree is never selected, and new items go to the default location', async () => {
    ops.openFile('Welcome.md', { newTab: true });
    ws.expandAll([]);
    await wait(300);
    const sel = [...ui.selection.paths];
    const row = await waitFor(() => q<HTMLElement>('.tree-row[data-path="Cooking"]'), 4000, 'a folder row');
    row.click();
    await wait(150);
    expect(ws.expanded.has('Cooking'), 'the folder did not open');
    expect(JSON.stringify([...ui.selection.paths]) === JSON.stringify(sel) && !q('.tree-row.selected[data-path="Cooking"]'), `the folder was selected: ${[...ui.selection.paths]}`);
    row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 90, clientY: 140 }));
    await wait(150);
    expect(ui.menu?.items.some((i) => i.label === 'New note') && !q('.tree-row.selected[data-path="Cooking"]'), 'the folder menu selected the folder');
    ui.menu = null;
    q<HTMLButtonElement>('.panel-tools button[aria-label="New folder"]')!.click();
    await waitFor(() => vault.folders.includes('Untitled folder'), 4000, 'the new folder at the root');
    expect(!vault.folders.includes('Cooking/Untitled folder'), 'the new folder went into the folder that was clicked last');
    ui.renaming = null;
    await api.remove(['Untitled folder'], 'permanent', '');
    await vault.refresh();
  });

  await check('live preview reveals the marks of one element at a time', async () => {
    await ops.newNote();
    const h = await waitFor(() => bridge.handle, 4000, 'the new note');
    const text = 'Say **bold** and *it* here';
    h.view.dispatch({ changes: { from: 0, to: h.view.state.doc.length, insert: text }, selection: { anchor: text.length } });
    await wait(300);
    const shown = () => q('.cm-content')?.textContent ?? '';
    expect(!shown().includes('**') && !shown().includes('*it*'), `marks visible at the end of the line: ${shown()}`);
    h.view.dispatch({ selection: { anchor: text.indexOf('**bold') + 8 } });
    await wait(300);
    expect(shown().includes('**bold**') && !shown().includes('*it*'), `next to the bold word: ${shown()}`);
    h.view.dispatch({ selection: { anchor: text.length } });
  });

  await check('typing [[ closes the link, opens suggestions, and choosing one leaves no doubled brackets', async () => {
    const h = bridge.handle!;
    h.view.dispatch({ changes: { from: 0, to: h.view.state.doc.length, insert: '' } });
    h.view.focus();
    const typed = (s: string) => document.execCommand('insertText', false, s);
    // One key press at a time, as typing delivers them.
    expect(typed('['), 'the editor did not take typed text');
    await wait(120);
    typed('[');
    await wait(300);
    expect(h.view.state.doc.toString() === '[[]]', `after [[ the text is ${JSON.stringify(h.view.state.doc.toString())}`);
    await waitFor(() => q('.cm-tooltip-autocomplete li'), 4000, 'the suggestions');
    const first = q('.cm-tooltip-autocomplete li .cm-completionLabel')?.textContent ?? '';
    expect(first.length > 0, 'a suggestion has no visible name');
    h.view.contentDOM.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    await wait(300);
    const doc = h.view.state.doc.toString();
    expect(/^\[\[[^\[\]]+\]\]$/.test(doc), `after choosing: ${JSON.stringify(doc)}`);
    h.view.dispatch({ changes: { from: 0, to: h.view.state.doc.length, insert: '' } });
    typed('(');
    await wait(120);
    expect(h.view.state.doc.toString() === '()', 'the parenthesis was not closed');
    typed(')');
    await wait(120);
    expect(h.view.state.doc.toString() === '()' && h.view.state.selection.main.head === 2, 'typing ) did not step over');
    h.view.dispatch({ changes: { from: 0, to: h.view.state.doc.length, insert: '' } });
  });

  await check('code files follow the theme: the gutter is dark in the dark theme and light in the light theme', async () => {
    await api.createFile('theme check.py', 'def f(x):' + NL + '    return x' + NL);
    await vault.refresh();
    ops.openFile('theme check.py', { newTab: true });
    await waitFor(() => q('.cm-gutters'), 4000, 'the gutter');
    const old = cfg.theme;
    cfg.theme = 'dark';
    applyTheme();
    await wait(250);
    const dark = luminance(getComputedStyle(q('.cm-gutters')!).backgroundColor);
    const darkEditor = luminance(getComputedStyle(document.body).backgroundColor);
    cfg.theme = 'light';
    applyTheme();
    await wait(250);
    const light = luminance(getComputedStyle(q('.cm-gutters')!).backgroundColor);
    cfg.theme = old;
    applyTheme();
    expect(dark >= 0 && dark < 0.25 && Math.abs(dark - darkEditor) < 0.12, `dark gutter luminance ${dark} (page ${darkEditor})`);
    expect(light > 0.85, `light gutter luminance ${light}`);
    const t = ws.tabs.find('theme check.py');
    if (t) ws.tabs.close(t.id, true);
  });
}
