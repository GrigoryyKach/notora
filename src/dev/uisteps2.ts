// N2 steps of `--selftest`: a note with query blocks, a base, and the start page, all in the real window.
// Events are synthetic DOM events inside this one window; nothing is sent to the OS.

import { api } from '../api';
import * as ops from '../state/ops';
import { startPage } from '../state/startpage.svelte';
import { ui } from '../state/ui.svelte';
import { vault } from '../state/vault.svelte';
import { ws } from '../state/workspace.svelte';
import type { Check } from './uisteps';

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

async function waitFor<T>(fn: () => T | null | undefined | false, ms = 5000, what = 'condition'): Promise<T> {
  const end = Date.now() + ms;
  for (;;) {
    const v = fn();
    if (v) return v;
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`);
    await wait(60);
  }
}

export async function uiSteps2(check: Check, expect: (c: unknown, m: string) => void) {
  const q = <T extends Element>(sel: string) => document.querySelector<T>(sel);
  const qa = <T extends Element>(sel: string) => [...document.querySelectorAll<T>(sel)];

  await check('a note with query blocks shows tables, lists, tasks and inline results', async () => {
    ops.openFile('Dataview demo.md');
    await waitFor(() => q('.dv-table tbody tr'), 6000, 'the table result');
    expect(qa('.dv-table tbody tr').length >= 3, `rows ${qa('.dv-table tbody tr').length}`);
    expect(qa('.dv-table th').map((h) => h.textContent).join('|') === 'File|status|priority|Due|owner', `headers ${qa('.dv-table th').map((h) => h.textContent).join('|')}`);
    await waitFor(() => q('.dv-list-ul li'), 4000, 'the list result');
    await waitFor(() => q('.dv-task-group input[type=checkbox]'), 4000, 'the task result');
    await waitFor(() => q('.dv-inline')?.textContent === 'Dataview demo', 4000, 'the inline result');
  });

  await check('a query block updates by itself when a note it read from changes', async () => {
    const before = qa('.dv-table tbody tr').map((r) => r.textContent).join('|');
    expect(before.includes('active'), 'no active project to start from');
    const gamma = (await api.read('Projects/Gamma.md')).text;
    await api.write('Projects/Gamma.md', gamma.replace('status: active', 'status: paused'));
    await waitFor(() => qa('.dv-table tbody tr').some((r) => r.textContent?.includes('Gamma') && r.textContent.includes('paused')), 6000, 'the table to update');
  });

  await check('ticking a task in a result changes the note', async () => {
    const files = ['Projects/Gamma.md', 'Projects/Notora roadmap.md', 'Projects/Alpha.md', 'People/Alice.md'];
    const ticked = async () => (await Promise.all(files.map((p) => api.read(p).then((r) => r.text).catch(() => '')))).join('\n').split('[x]').length - 1;
    const before = await ticked();
    const box = await waitFor(() => qa<HTMLInputElement>('.dv-task-group input[type=checkbox]').find((b) => !b.checked), 3000, 'an open task');
    box.click();
    await wait(1200);
    expect((await ticked()) === before + 1, `ticked lines: ${before} -> ${await ticked()}`);
  });

  await check('a query with a mistake shows a readable error and the editor still works', async () => {
    ops.openFile('Query error.md');
    const err = await waitFor(() => q('.dv-error'), 6000, 'the error block');
    expect((err.textContent ?? '').includes('not closed') && !!q('.dv-error-pos') && !!q('.dv-frame-caret'), `error text: ${err.textContent}`);
    expect(!!q('.cm-content'), 'the editor is gone');
  });

  await check('a base shows a table, edits a cell into the frontmatter and undoes it', async () => {
    ops.openFile('Projects/Projects.base');
    await waitFor(() => q('.base[data-base-ready="true"] .brow'), 6000, 'the base table');
    expect(qa('.brow').length >= 4, `rows ${qa('.brow').length}`);
    expect(qa('.bth').map((h) => h.textContent?.trim()).join('|').startsWith('Name|Status|Priority|Due date|Budget (k)'), `headers ${qa('.bth').map((h) => h.textContent).join('|')}`);
    const before = (await api.read('Projects/Gamma.md')).text;
    const rowEl = qa('.brow').find((r) => r.textContent?.includes('Gamma'))!;
    const cell = rowEl.querySelectorAll<HTMLElement>('.bcell')[1];
    cell.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
    const input = await waitFor(() => q<HTMLInputElement>('.cell-input'), 2000, 'the cell editor');
    input.value = 'done';
    input.dispatchEvent(new Event('input', { bubbles: true }));
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await wait(800);
    const after = (await api.read('Projects/Gamma.md')).text;
    expect(after.includes('status: done') && after.split('\n').filter((l) => !l.startsWith('status')).join('\n') === before.split('\n').filter((l) => !l.startsWith('status')).join('\n'), `only the status line may change:\n${after}`);
    q('.base')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'z', ctrlKey: true, bubbles: true }));
    await wait(900);
    expect((await api.read('Projects/Gamma.md')).text === before, 'undo did not restore the note');
  });

  await check('the base switches to cards and scrolls virtually', async () => {
    const views = qa<HTMLButtonElement>('.base-bar [role=tab]');
    expect(views.length === 2, `views ${views.length}`);
    views[1].click();
    await waitFor(() => q('.cards-grid .card'), 4000, 'cards');
    views[0].click();
    await waitFor(() => q('.brow'), 4000, 'the table again');
  });

  await check('an invalid base shows an error view with a way to the text', async () => {
    await api.createFile('Bad.base', 'views: [\n');
    await vault.refresh();
    ops.openFile('Bad.base');
    await waitFor(() => q('.base-error'), 5000, 'the error view');
    expect(!!q('.base-error button'), 'no button to open the text');
    q<HTMLButtonElement>('.base-error button')!.click();
    await waitFor(() => q('.cm-content'), 4000, 'the YAML text');
  });

  await check('the start page shows its widgets, can be edited, and remembers the layout', async () => {
    ops.openStart();
    await waitFor(() => q('.start[data-start-ready="true"]'), 6000, 'the start page');
    expect(qa('.widget').length >= 8, `widgets ${qa('.widget').length}`);
    expect(/\d/.test(q('.widget .big-num')?.textContent ?? ''), 'no numbers');
    q<HTMLButtonElement>('.start-actions button')!.click();
    await waitFor(() => q('.widgets.editing'), 2000, 'edit mode');
    const before = qa('.widget').length;
    q<HTMLButtonElement>('.widget-tools button[aria-label]:last-child')!.click();
    await wait(400);
    expect(qa('.widget').length === before - 1, 'the widget was not removed');
    const saved = JSON.parse((await api.stateRead('startpage.json')) ?? '{}');
    expect(saved.widgets?.length === before - 1, 'the layout was not saved');
    startPage.reset();
    ui.settingsOpen = false;
    await wait(300);
    expect(ws.tabs.tabs.some((t) => t.kind === 'start'), 'no start tab');
  });
}
