// `--selftest`: drives the real app (real window, real IPC, real files) through the main flows in a temporary
// vault and writes `reports/selftest.json`. Used by the release checklist, never in normal use.

import { api } from '../api';
import { docs } from '../state/docs.svelte';
import { uiSteps } from './uisteps';
import { uiSteps2 } from './uisteps2';
import { uiSteps3 } from './uisteps3';
import { uiSteps4 } from './uisteps4';
import { uiSteps5 } from './uisteps5';
import { uiSteps6 } from './uisteps6';
import * as ops from '../state/ops';
import { vault } from '../state/vault.svelte';
import { ui } from '../state/ui.svelte';
import { ws } from '../state/workspace.svelte';

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

interface Step {
  name: string;
  ok: boolean;
  detail?: string;
}

export async function runSelfTest(only?: string): Promise<void> {
  const steps: Step[] = [];
  const check = async (name: string, fn: () => Promise<void> | void) => {
    // Where the run is, so that a step that never ends can be named from the outside.
    void api.writeReport('selftest-progress.json', JSON.stringify({ running: name, done: steps.length, failed: steps.filter((x) => !x.ok).map((x) => x.name + ': ' + x.detail) })).catch(() => undefined);
    try {
      await fn();
      steps.push({ name, ok: true });
    } catch (e) {
      steps.push({ name, ok: false, detail: String(e instanceof Error ? e.message : e) + (ui.toasts.length ? ` | toast: ${ui.toasts[ui.toasts.length - 1].text}` : '') });
    }
  };
  const expect = (cond: unknown, msg: string) => {
    if (!cond) throw new Error(msg);
  };
  const rejects = async (p: Promise<unknown>, code: string) => {
    try {
      await p;
    } catch (e) {
      expect(String(e).includes(code), `expected ${code}, got ${String(e)}`);
      return;
    }
    throw new Error(`expected ${code}, but it succeeded`);
  };

  for (let i = 0; i < 50 && !vault.stats; i++) await wait(100);
  if (only !== 'n4' && only !== 'n5') {
  await check('the vault is open and listed', () => {
    expect(vault.info, 'no vault');
    expect(vault.files.includes('Welcome.md'), 'Welcome.md missing');
  });

  await check('the index is ready', async () => {
    for (let i = 0; i < 50 && !vault.stats; i++) await wait(100);
    const s = await api.indexStats();
    expect(s.notes >= 7, `notes ${s.notes}`);
  });

  await check('paths outside the vault are refused', async () => {
    await rejects(api.read('../outside.md'), 'escape');
    await rejects(api.write('/abs.md', 'x'), 'escape');
    await rejects(api.write('C:/Windows/x.md', 'x'), 'escape');
    await rejects(api.write('.obsidian/app.json', 'x'), 'protected');
    await rejects(api.remove(['..'], 'permanent', ''), 'escape');
  });

  let created = '';
  await check('a new note is created and opened', async () => {
    created = (await ops.newNote('')) ?? '';
    expect(created === 'Untitled.md', `created ${created}`);
    expect(ws.tabs.active?.path === created, 'not opened');
  });

  await check('renaming updates links, aliases and headings', async () => {
    await api.createFile('Linker.md', '[[Untitled]] and [[Untitled#Part|shown]] and ![[Untitled]]\n');
    await vault.refresh();
    const to = await ops.renamePath(created, 'Renamed note', { silent: true });
    expect(to === 'Renamed note.md', `renamed to ${to}`);
    const linker = (await api.read('Linker.md')).text;
    expect(linker === '[[Renamed note]] and [[Renamed note#Part|shown]] and ![[Renamed note]]\n', `linker: ${linker}`);
    expect(ws.tabs.active?.path === 'Renamed note.md', 'tab did not follow');
  });

  await check('search finds text, names and operators', async () => {
    const r = await api.search('Renamed', false);
    expect(r.files.some((f) => f.path === 'Linker.md'), 'text hit');
    expect(r.files.some((f) => f.path === 'Renamed note.md' && f.nameMatch), 'name hit');
    expect((await api.search('tag:reading', false)).files.length >= 1, 'tag operator');
    expect((await api.search('/Notor.*roadmap/', false)).files.length >= 1, 'regex');
  });

  await check("today's note is created once", async () => {
    const a = await api.dailyOpen({ folder: 'Daily', format: 'YYYY-MM-DD [selftest]', template: 'Templates/Daily.md', dateFormat: 'YYYY-MM-DD', timeFormat: 'HH:mm', lang: 'en' });
    const b = await api.dailyOpen({ folder: 'Daily', format: 'YYYY-MM-DD [selftest]', template: 'Templates/Daily.md', dateFormat: 'YYYY-MM-DD', timeFormat: 'HH:mm', lang: 'en' });
    expect(a.created && !b.created && a.path === b.path, JSON.stringify({ a, b }));
    const text = (await api.read(a.path)).text;
    expect(text.includes('tags:') && !text.includes('{{'), `daily text: ${text}`);
  });

  await check('a template is rendered and its properties merged', async () => {
    const ins = await api.templateInsert('Templates/Meeting.md', '---\ntags: [mine]\n---\nbody', 'My meeting', 'YYYY-MM-DD', 'HH:mm', 'en');
    expect(ins.body.includes('# My meeting') && !ins.body.includes('{{'), ins.body);
    expect(ins.frontmatter?.includes('mine') && ins.frontmatter.includes('meeting'), String(ins.frontmatter));
  });

  await check('an edit made outside the app is picked up', async () => {
    await docs.ensure('Linker.md');
    await api.write('Linker.md', 'changed on disk\n');
    for (let i = 0; i < 30 && docs.get('Linker.md')?.text !== 'changed on disk\n'; i++) await wait(150);
    expect(docs.get('Linker.md')?.text === 'changed on disk\n', 'not reloaded');
  });

  await check('an external edit over unsaved text is a conflict, not an overwrite', async () => {
    const d = await docs.ensure('Linker.md');
    docs.edit('Linker.md', 'my unsaved text\n');
    await api.write('Linker.md', 'their text\n');
    for (let i = 0; i < 30 && docs.flag('Linker.md').conflict === null; i++) await wait(150);
    expect(docs.flag('Linker.md').conflict === 'their text\n', `conflict: ${docs.flag('Linker.md').conflict}`);
    expect((await api.read('Linker.md')).text === 'their text\n', 'disk was overwritten');
    expect(d.text === 'my unsaved text\n', 'editor text lost');
    docs.takeTheirs('Linker.md');
    expect(docs.get('Linker.md')?.text === 'their text\n', 'take theirs');
  });

  await check('delete into a vault folder and permanently', async () => {
    vault.patchSettings({ confirmDelete: false, trashMode: 'folder', trashFolder: '.trash' });
    await ops.deletePaths(['Linker.md']);
    expect(!vault.files.includes('Linker.md'), 'still listed');
    expect(await api.exists('.trash/Linker.md'), 'not in .trash');
    vault.patchSettings({ trashMode: 'permanent' });
    await api.createFile('gone.md', 'x');
    await vault.refresh();
    await ops.deletePaths(['gone.md']);
    expect(!(await api.exists('gone.md')), 'not deleted');
  });

  await check('the tree move keeps working through the UI path', async () => {
    await api.createDir('Box');
    await vault.refresh();
    const r = await ops.movePath('Renamed note.md', 'Box/Renamed note.md');
    expect(r === 'Box/Renamed note.md', String(r));
    expect(ws.tabs.active?.path === 'Box/Renamed note.md', 'tab did not follow the move');
  });

  await uiSteps(check, expect);
  await uiSteps2(check, expect);
  await uiSteps3(check, expect);
  await uiSteps4(check, expect);
  }
  if (only !== 'n5') await uiSteps5(check, expect);
  await uiSteps6(check, expect);

  await api.writeReport('selftest.json', JSON.stringify({ ok: steps.every((s) => s.ok), steps }, null, 2));
}
