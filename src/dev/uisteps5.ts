// 0.4.0 steps of `--selftest`: calendar, Mermaid, find and replace, split view, a second window and PDF export.
// Events are synthetic DOM events inside this window; the second window is a real Tauri window of the same app.

import { listen } from '@tauri-apps/api/event';
import { openSearchPanel } from '@codemirror/search';
import { api, onIndexReady } from '../api';
import { isoWeek, fromIso, toIso } from '../lib/calendar';
import { bridge } from '../state/bridge.svelte';
import { docs } from '../state/docs.svelte';
import * as ops from '../state/ops';
import { DEFAULT_PDF, printNoteToPdf } from '../state/pdfExport';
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
const qa = <T extends Element>(sel: string) => [...document.querySelectorAll<T>(sel)];

function foreignRequests(): string[] {
  const own = location.origin;
  return performance
    .getEntriesByType('resource')
    .map((e) => e.name)
    .filter((n) => !n.startsWith(own) && !n.startsWith('blob:') && !n.startsWith('data:') && !n.startsWith('ipc:') && !n.includes('ipc.localhost'));
}

export async function uiSteps5(check: Check, expect: (c: unknown, m: string) => void) {
  await check('the calendar marks days with notes and opens or creates the daily and the weekly note', async () => {
    ws.rightOpen = true;
    ws.rightTab = 'calendar';
    await waitFor(() => q('.cal-day'), 4000, 'the calendar');
    expect(qa('.cal-day').length >= 28, 'the month grid is too short');
    expect(qa('.cal-wk:not(.head)').length >= 4, 'no week numbers');
    // The demo vault has daily notes for the last days of November 2026.
    await waitFor(() => qa('.cal-day .dot.on').length > 0, 4000, 'dots');
    const todayIso = toIso(new Date());
    const cell = qa<HTMLElement>('.cal-day.today')[0];
    expect(cell, 'today is not marked');
    cell.click();
    const dailyDir = vault.settings.dailyFolder.trim().replace(/^\/+|\/+$/g, '');
    const [dailyName] = await api.formatDates(vault.settings.dailyFormat, 'en', [todayIso]);
    const daily = (dailyDir ? dailyDir + '/' : '') + dailyName + '.md';
    await waitFor(() => vault.files.includes(daily), 5000, 'the daily note of today');
    expect(daily, 'the daily note was not created');
    await waitFor(() => ws.tabs.active?.path === daily, 3000, 'the daily tab');
    // The weekly note of this week, from the weekly settings.
    const wk = isoWeek(fromIso(todayIso));
    const row = qa<HTMLElement>('.cal-wk:not(.head)').find((b) => b.textContent?.trim() === String(wk.week));
    expect(row, 'week number not in the grid');
    row!.click();
    const weekly = await waitFor(() => vault.files.find((f) => f.startsWith(vault.settings.weeklyFolder + '/') && f.includes('W' + String(wk.week).padStart(2, '0'))), 5000, 'the weekly note');
    expect(weekly, 'the weekly note was not created');
    // The first day of the week is a setting.
    const before = qa('.cal-dow')[0].textContent;
    vault.patchSettings({ weekStart: 'sunday' });
    await wait(200);
    const after = qa('.cal-dow')[0].textContent;
    vault.patchSettings({ weekStart: 'monday' });
    expect(before !== after, 'the first day did not change');
    for (const p of [daily, weekly]) {
      const tb = ws.tabs.find(p);
      if (tb) ws.tabs.close(tb.id, true);
      docs.forget([p]);
      await api.remove([p], 'permanent', '');
    }
    await vault.refresh();
  });

  await check('a Mermaid block is drawn offline, and a broken one shows its error in place', async () => {
    ops.openFile('Mermaid demo.md', { newTab: true });
    const tab = ws.tabs.active!;
    tab.mode = 'reading';
    await waitFor(() => qa('.cm-mermaid svg').length >= 2, 20000, 'two diagrams');
    await waitFor(() => q('.cm-mermaid-error'), 8000, 'the error block');
    expect(!document.querySelector('body > [id^="dnt-mermaid"], body > [id^="nt-mermaid"]'), 'a scratch element of Mermaid was left behind');
    const bad = foreignRequests();
    expect(bad.length === 0, `Mermaid made requests outside the app: ${bad.join(', ')}`);
    ws.tabs.close(tab.id, true);
  });

  await check('find and replace: match case, whole word, regular expression, the count and replace all', async () => {
    await api.createFile('Find test.md', 'cat Cat concat cat 12 345');
    await vault.refresh();
    ops.openFile('Find test.md', { newTab: true });
    ws.tabs.active!.mode = 'live';
    const h = await waitFor(() => (bridge.handle?.path === 'Find test.md' ? bridge.handle : null), 5000, 'the editor');
    openSearchPanel(h.view);
    const field = await waitFor(() => q<HTMLInputElement>('.cm-find input[name=search]'), 3000, 'the find bar');
    const set = (v: string) => {
      field.value = v;
      field.dispatchEvent(new Event('input', { bubbles: true }));
    };
    const count = () => q('.find-count')?.textContent ?? '';
    const toggle = (i: number) => qa<HTMLButtonElement>('.cm-find .find-btn.toggle')[i].click();
    set('cat');
    await wait(100);
    expect(/4/.test(count()), `plain count: ${count()}`);
    toggle(0); // match case
    await wait(100);
    expect(/3/.test(count()), `case count: ${count()}`);
    toggle(2); // whole word
    await wait(100);
    expect(/2/.test(count()), `whole word count: ${count()}`);
    toggle(0);
    toggle(2);
    toggle(1); // regex
    set('\\d+');
    await wait(100);
    expect(/2/.test(count()), `regex count: ${count()}`);
    set('(');
    await wait(100);
    expect(field.classList.contains('invalid'), 'an invalid pattern is not marked');
    toggle(1);
    toggle(0);
    toggle(2);
    set('cat');
    const rep = q<HTMLInputElement>('.cm-find input[name=replace]')!;
    rep.value = 'dog';
    rep.dispatchEvent(new Event('input', { bubbles: true }));
    await wait(100);
    qa<HTMLButtonElement>('.cm-find .find-btn.text')[1].click();
    await wait(200);
    expect(h.view.state.doc.toString() === 'cat Cat concat cat 12 345'.replace(/\bcat\b/g, 'dog'), `after replace all: ${h.view.state.doc.toString()}`);
    ws.tabs.close(ws.tabs.active!.id, true);
    docs.forget(['Find test.md']);
    await api.remove(['Find test.md'], 'permanent', '');
    await vault.refresh();
  });

  await check('split view: three panes, the same file in two of them stays in step, and the layout is saved and restored', async () => {
    const root = ws.activeLeaf;
    ops.openFile('Welcome.md', { newTab: true });
    ws.openSplit('Welcome.md', 'right');
    ws.openSplit('Cooking/Pasta.md', 'below');
    await waitFor(() => qa('.pane').length === 3, 4000, 'three panes');
    expect(qa('.split-divider').length >= 2, 'no dividers');
    const leaves = ws.leaves();
    expect(leaves.length === 3, `${leaves.length} panes`);
    const paneOf = (i: number) => q<HTMLElement>(`.pane[data-pane="${leaves[i].id}"]`)!;
    await waitFor(() => paneOf(1).querySelector('.cm-content') && paneOf(0).querySelector('.cm-content'), 6000, 'both editors');
    // An edit in the first pane shows in the second.
    ws.activateLeaf(leaves[0].id);
    const h = await waitFor(() => (bridge.handle && bridge.handle.paneId === leaves[0].id ? bridge.handle : null), 3000, 'the editor of pane 1');
    const end = h.view.state.doc.length;
    h.view.dispatch({ changes: { from: end, insert: '\nSYNCMARK' } });
    await waitFor(() => (paneOf(1).querySelector('.cm-content')?.textContent ?? '').includes('SYNCMARK'), 4000, 'the edit in the other pane');
    h.view.dispatch({ changes: { from: end, to: h.view.state.doc.length, insert: '' } });
    await wait(300);
    // The layout reaches the disk and comes back.
    await ws.saveNow();
    const saved = JSON.parse((await api.stateRead('workspace.json')) ?? '{}');
    expect(saved.layout && JSON.stringify(saved.layout).split('"t":"l"').length === 4, 'the saved layout has not three panes');
    const files = new Set(vault.files);
    await ws.load(files);
    expect(ws.leaves().length === 3, `restored ${ws.leaves().length} panes`);
    // Closing the last tab of a pane closes the pane.
    for (const l of [...ws.leaves()].slice(1)) for (const t of [...l.tabs.tabs]) l.tabs.close(t.id, true);
    await waitFor(() => ws.leaves().length === 1, 3000, 'one pane');
    void root;
    await docs.saveAll();
    const t = ws.tabs.find('Welcome.md');
    if (t) ws.tabs.close(t.id, true);
  });

  await check('a second window shares the open vault: no new index, and an edit in one shows in the other', async () => {
    let indexed = 0;
    const stopIdx = await onIndexReady(() => indexed++);
    let ready = false;
    let seen = '';
    const stopProbe = await listen<{ ready?: boolean; text?: string }>('notora-probe', (e) => {
      if (e.payload.ready) ready = true;
      if (e.payload.text) seen = e.payload.text;
    });
    const before = await api.indexStats();
    await api.openWindow('Welcome.md', true);
    await waitFor(() => ready, 20000, 'the second window');
    expect((await api.windowCount()) === 2, 'there are not two windows');
    await waitFor(() => seen.includes('Welcome to Notora'), 10000, 'the second window to show Welcome.md');
    // An edit made here reaches the file and the other window.
    const d = await docs.ensure('Welcome.md');
    docs.edit('Welcome.md', d.text + '\nTWO-WINDOWS-MARK');
    await docs.save('Welcome.md');
    await waitFor(() => seen.includes('TWO-WINDOWS-MARK'), 12000, 'the edit in the second window');
    docs.edit('Welcome.md', d.text);
    await docs.save('Welcome.md');
    const after = await api.indexStats();
    expect(indexed === 0, `the index was built again (${indexed} index-ready events)`);
    expect(after.notes === before.notes, 'the note count changed');
    stopIdx();
    stopProbe();
    // The test window is closed by the main window's event.
    const { emit } = await import('@tauri-apps/api/event');
    await emit('notora-probe-close');
    for (let i = 0; i < 40 && (await api.windowCount()) > 1; i++) await wait(100);
    expect((await api.windowCount()) === 1, 'the second window did not close');
  });

  await check('export to PDF: a file is written, it has pages, and its text can be read', async () => {
    const init = await api.init();
    const sep = init.dataDir.includes('\\') ? '\\' : '/';
    const out = init.dataDir.replace(/[\\/]+$/, '') + sep + 'selftest-welcome.pdf';
    await printNoteToPdf('Welcome.md', DEFAULT_PDF, out);
    const info = await api.pdfInfo(out);
    expect(info.pages > 0, `no pages (${info.pages})`);
    expect(info.bytes > 3000, `a tiny file (${info.bytes} bytes)`);
    expect(/Welcome/.test(info.text), `no text could be read from the PDF: ${JSON.stringify(info.text.slice(0, 80))}`);
    const out2 = init.dataDir.replace(/[\\/]+$/, '') + sep + 'selftest-letter.pdf';
    await printNoteToPdf('Welcome.md', { ...DEFAULT_PDF, paper: 'letter', landscape: true, margin: 'narrow', title: false, pageNumbers: false, scale: 80 }, out2);
    const info2 = await api.pdfInfo(out2);
    expect(info2.pages > 0, 'the second PDF has no pages');
    expect(!document.getElementById('nt-print') && !document.getElementById('nt-print-style'), 'the print block was left in the page');
  });

  await check('the start page button in the ribbon opens or focuses the virtual start tab and creates no file', async () => {
    const { START_PATH } = await import('../lib/paths');
    const files = vault.files.length;
    for (const l of ws.leaves()) { const t = l.tabs.find(START_PATH); if (t) l.tabs.close(t.id, true); }
    ws.leftOpen = true;
    await wait(100);
    const btn = q<HTMLButtonElement>('.ribbon-top .rbtn');
    expect(!!btn && btn.getAttribute('aria-label') === 'Start page', `the first ribbon item is ${btn?.getAttribute('aria-label')}`);
    btn!.click();
    await waitFor(() => q('.start[data-start-ready="true"]'), 6000, 'the start page');
    const count = () => ws.allTabs().filter((t) => t.kind === 'start').length;
    expect(count() === 1, `start tabs after the first click: ${count()}`);
    ops.openFile('Welcome.md', { newTab: true });
    await wait(150);
    q<HTMLButtonElement>('.ribbon-top .rbtn')!.click();
    await wait(200);
    expect(count() === 1, `a second start tab was opened (${count()})`);
    expect(ws.tabs.active?.kind === 'start', 'the start tab was not focused');
    expect(vault.files.length === files && !vault.files.includes(START_PATH), 'the start page appeared as a file');
    const icons = [...document.querySelectorAll('.ribbon .rbtn svg path')].map((p) => p.getAttribute('d'));
    expect(new Set(icons).size === icons.length, 'two ribbon icons are the same');
  });
}
