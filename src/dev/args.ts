// Command-line switches for tests, screenshots and measurements. They only work with a temporary data
// folder (`NOTORA_DATA_DIR`) and a temporary vault, and none of them is needed by normal use:
//   --demo                  open the generated demo vault
//   --vault <folder>        open this folder as the vault
//   --open <note>           open a note of the vault
//   --mode <live|source|reading>
//   --theme <system|light|dark>   --lang <en|ru|uk>
//   --search <query>        show the vault search with this query
//   --settings [tab]        open Settings
//   --shot <name[,name]>    script the screen for a screenshot (see `shot`)
//   --vault-b <folder>      a second (empty) vault the `sync-restore` shot switches to
//   --selftest-n5           only the Google Drive sync steps (against the in-process mock Drive)
//   --bench <note>          measure typing in a long note and write reports/typing.json
//   --scroll <px>           scroll the open note by this much
//   --selftest              run the flows of the app against the vault and write reports/selftest.json
//   --bench-n2              measure queries, a base with every note and the start page; writes reports/n2perf.json
//   --bench-n3              pan and zoom a board of 500 cards; writes reports/n3perf.json
//   --report-startup        write reports/startup.json when the first screen is up

import { api } from '../api';
import { isLang } from '../i18n/index.svelte';
import { bridge } from '../state/bridge.svelte';
import { applyTheme, cfg, setLanguage } from '../state/config.svelte';
import * as ops from '../state/ops';
import { ui } from '../state/ui.svelte';
import { vault } from '../state/vault.svelte';
import { ws } from '../state/workspace.svelte';
import type { ThemeChoice, ViewMode } from '../types';

const NL = String.fromCharCode(10);
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
let ARGS: string[] = [];

export async function runDevArgs(args: string[]): Promise<boolean> {
  ARGS = args;
  const get = (k: string) => {
    const i = args.indexOf(k);
    return i >= 0 && i + 1 < args.length && !args[i + 1].startsWith('--') ? args[i + 1] : undefined;
  };
  const theme = get('--theme');
  if (theme === 'light' || theme === 'dark' || theme === 'system') {
    cfg.theme = theme as ThemeChoice;
    applyTheme();
  }
  const lang = get('--lang');
  if (isLang(lang)) setLanguage(lang);

  let path = get('--vault');
  if (args.includes('--demo')) path = await api.demoVault();
  if (!path) {
    const shotName = get('--shot');
    if (shotName) setTimeout(() => void shots(shotName), 900);
    return false;
  }
  await ops.openVault(path);
  const open = get('--open');
  if (open) ops.openFile(open);
  const mode = get('--mode');
  if ((mode === 'live' || mode === 'source' || mode === 'reading') && ws.tabs.active) ws.tabs.active.mode = mode as ViewMode;
  const scrollTo = get('--scroll');
  if (scrollTo) setTimeout(() => void (document.querySelector('.note-scroll') as HTMLElement | null)?.scrollTo(0, Number(scrollTo)), 1300);
  const q = get('--search');
  if (q) ops.openSearch(q);
  if (args.includes('--settings')) {
    ui.settingsTab = get('--settings') ?? 'general';
    ui.settingsOpen = true;
  }
  const shotName = get('--shot');
  if (shotName) setTimeout(() => void shots(shotName), 1500);
  if (args.includes('--selftest')) setTimeout(() => void import('./selftest').then((m) => m.runSelfTest()), 1500);
  if (args.includes('--pdf-test')) setTimeout(() => void import('./pdftest').then((m) => m.pdfTest(get('--pdf-test') ?? 'Welcome.md')), 1500);
  if (args.includes('--selftest-n5')) setTimeout(() => void import('./selftest').then((m) => m.runSelfTest('n5')), 1500);
  if (args.includes('--selftest-n4')) setTimeout(() => void import('./selftest').then((m) => m.runSelfTest('n4')), 1500);
  if (args.includes('--bench-n3')) setTimeout(() => void import('./benchn3').then((m) => m.benchN3()), 1500);
  if (args.includes('--bench-n2')) setTimeout(() => void import('./benchn2').then((m) => m.benchN2()), 1500);
  const bench = get('--bench');
  if (bench) setTimeout(() => void benchTyping(bench), 1200);
  return true;
}

const q = <T extends Element>(sel: string) => document.querySelector<T>(sel);

async function shots(names: string) {
  for (const n of names.split(',')) {
    await shot(n);
    await wait(400);
  }
}

/** Opens a menu or panel the way a click would, so a screenshot can show it. Events are synthetic DOM events inside this window. */
async function shot(name: string) {
  if (name.startsWith('sync-')) {
    const i = ARGS.indexOf('--vault-b');
    const { syncShot } = await import('./syncshots');
    await syncShot(name, i >= 0 ? ARGS[i + 1] : undefined);
    return;
  }
  if (name === 'more-menu') {
    q<HTMLButtonElement>('.view-actions button[aria-haspopup]')?.click();
  } else if (name === 'folder-menu') {
    const row = q<HTMLElement>('.tree-row[data-path="Projects"]') ?? q<HTMLElement>('.tree-row[data-path]');
    if (row) {
      const r = row.getBoundingClientRect();
      row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.left + 60, clientY: r.top + 10 }));
    }
  } else if (name === 'file-menu') {
    const row = q<HTMLElement>('.tree-row[data-path="Welcome.md"]');
    if (row) {
      const r = row.getBoundingClientRect();
      row.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.left + 60, clientY: r.top + 10 }));
    }
  } else if (name === 'new-menu') {
    q<HTMLButtonElement>('.panel-tools button[aria-haspopup]')?.click();
  } else if (name === 'expand') {
    ws.expandAll(vault.folders);
  } else if (name === 'palette') {
    const { commandPalette } = await import('../state/commands');
    void commandPalette();
  } else if (name === 'switcher') {
    const { quickSwitcher } = await import('../state/commands');
    void quickSwitcher();
  } else if (name === 'cursor-bold' || name === 'cursor-end') {
    for (let i = 0; i < 40 && !bridge.handle; i++) await wait(100);
    const v = bridge.handle?.view;
    if (v) {
      const doc = v.state.doc.toString();
      const at = doc.indexOf('Write in **live preview**');
      const line = v.state.doc.lineAt(at);
      const anchor = name === 'cursor-bold' ? at + 'Write in **live'.length : line.to;
      v.dispatch({ selection: { anchor }, scrollIntoView: true });
      v.focus();
    }
  } else if (name === 'board-root') {
    // Select the root card of the mind map, so its tools show.
    for (let i = 0; i < 60 && !document.querySelector('.bnode[data-id="root"]'); i++) await wait(100);
    await wait(500);
    const el = document.querySelector<HTMLElement>('.bnode[data-id="root"]');
    if (el) {
      const r = el.getBoundingClientRect();
      el.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true, button: 0, clientX: r.left + 20, clientY: r.top + 10, pointerId: 1 }));
      window.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, button: 0, clientX: r.left + 20, clientY: r.top + 10, pointerId: 1 }));
    }
  } else if (name === 'calendar') {
    ws.rightOpen = true;
    ws.rightTab = 'calendar';
  } else if (name === 'split3') {
    // Three panes: the note on the left, two more on the right (one above the other).
    for (let i = 0; i < 40 && !bridge.handle; i++) await wait(100);
    ws.openSplit('Projects/Notora roadmap.md', 'right');
    await wait(400);
    ws.openSplit('Cooking/Pasta.md', 'below');
  } else if (name === 'find') {
    for (let i = 0; i < 40 && !bridge.handle; i++) await wait(100);
    const h = bridge.handle;
    if (h) {
      const { openSearchPanel } = await import('@codemirror/search');
      openSearchPanel(h.view);
      await wait(300);
      const f = document.querySelector<HTMLInputElement>('.cm-find input[name=search]');
      if (f) {
        f.value = 'note';
        f.dispatchEvent(new Event('input', { bubbles: true }));
      }
      const rep = document.querySelector<HTMLInputElement>('.cm-find input[name=replace]');
      if (rep) {
        rep.value = 'page';
        rep.dispatchEvent(new Event('input', { bubbles: true }));
      }
      document.querySelectorAll<HTMLButtonElement>('.cm-find .find-btn.toggle')[2]?.click();
    }
  } else if (name === 'pdf-dialog') {
    void ops.exportPdf('Welcome.md');
  } else if (name === 'cards') {
    for (let i = 0; i < 40 && !document.querySelector('.base-bar [role=tab]'); i++) await wait(100);
    document.querySelectorAll<HTMLButtonElement>('.base-bar [role=tab]')[1]?.click();
  } else if (name === 'start-edit') {
    for (let i = 0; i < 40 && !document.querySelector('.start-actions button'); i++) await wait(100);
    document.querySelector<HTMLButtonElement>('.start-actions button')?.click();
  } else if (name === 'start') {
    ops.openStart();
  } else if (name === 'complete') {
    for (let i = 0; i < 30 && !bridge.handle; i++) await wait(100);
    const v = bridge.handle?.view;
    if (v) {
      const end = v.state.doc.length;
      v.dispatch({ changes: { from: end, insert: NL + NL + '[[' }, selection: { anchor: end + 4 }, scrollIntoView: true });
      await wait(300);
      const { startCompletion } = await import('@codemirror/autocomplete');
      v.focus();
      startCompletion(v);
    }
  } else if (name === 'hotkeys') {
    ui.settingsTab = 'hotkeys';
    ui.settingsOpen = true;
  }
}

/** Types into a long note and reports how long the editor takes per keystroke. */
async function benchTyping(note: string) {
  ops.openFile(note);
  for (let i = 0; i < 100 && bridge.handle?.path !== note; i++) await wait(100);
  const view = bridge.handle?.view;
  if (!view) {
    await api.writeReport('typing.json', JSON.stringify({ error: 'no editor' }));
    return;
  }
  const out: Record<string, unknown> = { lines: view.state.doc.lines };
  for (const mode of ['live', 'source'] as ViewMode[]) {
    if (ws.tabs.active) ws.tabs.active.mode = mode;
    await wait(600);
    const mid = view.state.doc.line(Math.floor(view.state.doc.lines / 2)).to;
    view.dispatch({ selection: { anchor: mid }, scrollIntoView: true });
    await wait(300);
    const dispatch: number[] = [];
    const frame: number[] = [];
    for (let i = 0; i < 150; i++) {
      const t0 = performance.now();
      const head = view.state.selection.main.head;
      view.dispatch({ changes: { from: head, insert: 'x' }, selection: { anchor: head + 1 }, userEvent: 'input.type' });
      dispatch.push(performance.now() - t0);
      await new Promise<void>((r) => requestAnimationFrame(() => r()));
      frame.push(performance.now() - t0);
    }
    const stat = (a: number[]) => {
      const s = [...a].sort((x, y) => x - y);
      return { mean: +(a.reduce((x, y) => x + y, 0) / a.length).toFixed(2), p95: +s[Math.floor(s.length * 0.95)].toFixed(2), max: +s[s.length - 1].toFixed(2) };
    };
    out[mode] = { dispatchMs: stat(dispatch), toNextFrameMs: stat(frame) };
  }
  await api.writeReport('typing.json', JSON.stringify(out, null, 2));
}
