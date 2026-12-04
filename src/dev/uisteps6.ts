// 0.5.0 steps of `--selftest`: the Google Drive sync UI against the in-process mock Drive server.
// The build has no Google keys, so the first step is the "not available in this build" path.

import { api } from '../api';
import { sync, refreshHistory, refreshSync } from '../state/sync.svelte';
import { ui } from '../state/ui.svelte';
import { vault } from '../state/vault.svelte';
import type { Check } from './uisteps';
import { backupUi, connectUi, mockPut, openSyncSettings, q, qa, remotePrefix, startMock, wait, waitFor } from './syncdev';

export async function uiSteps6(check: Check, expect: (c: unknown, m: string) => void) {
  await check('without Google keys the Sync settings say it is not available in this build', async () => {
    await refreshSync();
    expect(!sync.info.available && !sync.info.mock, 'the selftest build must have no Google keys and no mock');
    openSyncSettings();
    await waitFor(() => q('.sync-privacy'), 4000, 'the Sync section');
    expect(/directly from this computer to your own Google Drive/.test(q('.sync-privacy')!.textContent ?? ''), 'the privacy text is missing');
    expect(/not available in this build/.test(q('.sync-banner')?.textContent ?? ''), 'no "not available" notice');
    expect(!q('[data-sync="connect"]'), 'a Connect button is shown without keys');
    await api.syncRun('sync').then(
      () => expect(false, 'a run started without keys'),
      (e) => expect(String(e).includes('unavailable'), String(e)),
    );
  });

  await check('connecting through the loopback sign-in shows the account and keeps the token out of the UI', async () => {
    await startMock();
    expect(sync.info.available && sync.info.mock, 'the mock did not make sync available');
    await connectUi();
    expect(sync.info.connected && sync.info.account === 'demo.user@example.test', `account ${sync.info.account}`);
    expect(!JSON.stringify(sync.info).match(/mock-(access|refresh)/), 'a token reached the UI state');
    expect(!document.body.innerText.match(/mock-(access|refresh)/), 'a token is on screen');
    expect(!!q('[data-sync="ribbon"]'), 'the ribbon has no sync button once connected');
  });

  await check('Back up now uploads the vault with its settings and adds a history row', async () => {
    await backupUi();
    const r = sync.history[0];
    expect(r && r.status === 'ok', `status ${r?.status} ${JSON.stringify(r?.details?.filter((d) => d.kind === 'error'))}`);
    expect(r.uploaded >= 8, `uploaded ${r.uploaded}`);
    const listing = (await api.syncDevMock('list')).split('\n');
    expect(listing.includes(`${remotePrefix()}/Welcome.md`), 'Welcome.md is not on Drive');
    expect(listing.some((p) => p.includes('/.notora/')), 'the vault settings folder is not on Drive');
    expect(!listing.some((p) => p.includes('workspace.json')), 'the per-device layout was uploaded');
    expect(qa('.sync-run').length >= 1, 'no history row on screen');
    const head = q<HTMLButtonElement>('.sync-run-head')!;
    head.click();
    await waitFor(() => qa('.sync-detail').length > 0, 2000, 'the run details');
    expect(/Welcome\.md/.test(q('.sync-details')!.textContent ?? ''), 'the details do not list Welcome.md');
    const status = q('[data-sync="status"]')?.textContent ?? '';
    expect(/Last sync/.test(status), `status line: ${status}`);
  });

  await check('a file changed on both sides keeps both and shows a conflict notice', async () => {
    const welcome = (await api.read('Welcome.md')).text;
    await api.write('Welcome.md', welcome + '\n\nEdited on this computer.\n');
    await mockPut('Welcome.md', 'Edited on Drive.\n');
    await backupUi();
    const r = sync.history[0];
    expect(r.conflicts === 1, `conflicts ${r.conflicts} ${JSON.stringify(r.details)}`);
    await waitFor(() => q('[data-sync="conflicts"]'), 4000, 'the conflict banner');
    const copy = sync.conflicts[0];
    expect(/^Welcome \(conflict \d{4}-\d{2}-\d{2} \d{4} from Drive\)\.md$/.test(copy), `copy name ${copy}`);
    await waitFor(() => vault.files.includes(copy), 5000, 'the conflict copy in the vault');
    const local = (await api.read('Welcome.md')).text;
    expect(local.includes('Edited on this computer.'), 'the local file was overwritten');
    expect((await api.read(copy)).text === 'Edited on Drive.\n', 'the Drive version is not in the copy');
  });

  await check('a note added on Drive arrives here and the next run is quiet', async () => {
    await mockPut('From Drive.md', '# From Drive\n');
    await backupUi();
    await waitFor(() => vault.files.includes('From Drive.md'), 6000, 'the downloaded note');
    expect(sync.history[0].downloaded >= 1, 'download not counted');
    await backupUi();
    const r = sync.history[0];
    expect(r.uploaded + r.downloaded + r.conflicts === 0, `the next run was not quiet: ${JSON.stringify(r)}`);
  });

  await check('an expired sign-in asks to sign in again, and signing in again works', async () => {
    await api.syncDevMock('expire');
    const w = await api.read('Welcome.md');
    await api.write('Welcome.md', w.text + '\nmore\n');
    q<HTMLButtonElement>('[data-sync="now"]')!.click();
    await waitFor(() => sync.info.reauth, 20000, 'the reauth state');
    await waitFor(() => /Sign in again/.test(q('.settings-body')?.textContent ?? ''), 4000, 'the sign-in-again prompt');
    expect(sync.history[0].status === 'reauth', `status ${sync.history[0].status}`);
    const again = qa<HTMLButtonElement>('.settings-body .btn.primary').find((b) => /Sign in again/.test(b.textContent ?? ''));
    expect(again, 'no Sign in again button');
    again!.click();
    await waitFor(() => !sync.info.reauth && sync.info.connected, 20000, 'the new sign-in');
    await refreshSync();
    await backupUi();
    expect(sync.history[0].status === 'ok', `status after sign-in ${sync.history[0].status}`);
  });

  await check('while a sync runs the ribbon shows a ring loader instead of the cloud, then the cloud returns', async () => {
    for (let i = 0; i < 14; i++) await api.write(`Sync load/n${String(i).padStart(2, '0')}.md`, `note ${i}\n`);
    await wait(300);
    openSyncSettings();
    q<HTMLButtonElement>('[data-sync="now"]')!.click();
    await waitFor(() => q('[data-sync="ribbon"] .sync-loader'), 6000, 'the loader');
    expect(!q('[data-sync="ribbon"] svg'), 'the cloud icon is shown together with the loader');
    expect(getComputedStyle(q('.sync-loader')!).borderRadius.includes('50%'), 'the loader is not a ring');
    await waitFor(() => !sync.info.running, 30000, 'the run to end');
    await waitFor(() => q('[data-sync="ribbon"] svg') && !q('.sync-loader'), 3000, 'the cloud icon again');
    await refreshHistory();
  });

  await check('dialogs opened from Settings (picker, confirmation, prompt, info) stack above it', async () => {
    const { pickDialog, confirmDialog, promptDialog, infoDialog } = await import('../state/ui.svelte');
    openSyncSettings();
    await waitFor(() => q('.modal.settings'), 3000, 'Settings');
    const onTop = (sel: string) => {
      const el = q(sel)!;
      const r = el.getBoundingClientRect();
      const hit = document.elementFromPoint(r.left + r.width / 2, r.top + Math.min(r.height / 2, 30));
      return !!hit && el.contains(hit);
    };
    const probes: [string, string, () => Promise<unknown>][] = [
      ['picker', '.modal.picker', () => pickDialog({ placeholder: 'x', items: () => [{ id: 'a', label: 'A' }], empty: 'none' })],
      ['confirmation', '.modal.small', () => confirmDialog({ title: 'T', text: 'x', ok: 'OK' })],
      ['prompt', 'form.modal.small', () => promptDialog({ title: 'T', ok: 'OK' })],
      ['info', '.modal.small', () => infoDialog('T', 'x')],
    ];
    for (const [name, sel, open] of probes) {
      void open();
      await waitFor(() => q(sel), 3000, `the ${name}`);
      await wait(250);
      expect(onTop(sel), `the ${name} opens under the Settings dialog`);
      expect(!!q('.modal.settings'), 'Settings closed under the dialog');
      const m = ui.modal as { resolve: (v?: never) => void } | null;
      m?.resolve(undefined as never);
      await waitFor(() => !ui.modal, 2000, `the ${name} to close`);
      expect(!!q('.modal.settings'), `Settings closed after the ${name}`);
    }
    // The hotkey recorder is inline in Settings: it opens no dialog at all.
  });

  await check('a sync that would trash many files on Drive asks first; Cancel keeps them, the yes trashes them', async () => {
    await backupUi();
    const names = Array.from({ length: 7 }, (_, i) => `Sync load/n${String(i).padStart(2, '0')}.md`);
    for (const n of names) expect((await api.syncDevMock('list')).includes(`${remotePrefix()}/${n}`), `${n} is not on Drive`);
    await api.remove(names, 'folder', '.trash');
    await wait(400);
    openSyncSettings();
    q<HTMLButtonElement>('[data-sync="now"]')!.click();
    await waitFor(() => ui.modal && ui.modal.kind === 'confirm', 15000, 'the mass-delete confirmation');
    const text = (q('.modal.small')?.textContent ?? '');
    expect(/7/.test(text), `the count is missing: ${text}`);
    ((ui.modal as { resolve: (v: boolean) => void }).resolve)(false);
    await waitFor(() => !sync.info.running, 15000, 'the run to end');
    await wait(300);
    let listing = await api.syncDevMock('list');
    expect(names.every((n) => listing.includes(`${remotePrefix()}/${n}`)), 'Cancel still removed files from Drive');
    q<HTMLButtonElement>('[data-sync="now"]')!.click();
    await waitFor(() => ui.modal && ui.modal.kind === 'confirm', 15000, 'the confirmation again');
    ((ui.modal as { resolve: (v: boolean) => void }).resolve)(true);
    await wait(500);
    await waitFor(() => !sync.info.running, 30000, 'the confirmed run to end');
    await wait(300);
    listing = await api.syncDevMock('list');
    expect(names.every((n) => !listing.includes(`${remotePrefix()}/${n}`)), 'the confirmed delete did not reach Drive');
  });

  await check('Restore from Drive shows a summary, replaces changed files (old ones to the trash) and changes nothing on Drive', async () => {
    await backupUi();
    await api.write('Welcome.md', 'Edited and not backed up.\n');
    await api.remove(['Sync load/n07.md'], 'folder', '.trash');
    await wait(400);
    const before = await api.syncDevMock('list');
    openSyncSettings();
    q<HTMLButtonElement>('[data-sync="restore"]')!.click();
    await waitFor(() => q('.modal.picker .pick-row'), 8000, 'the Drive vault picker');
    expect(!!q('.modal.settings'), 'Settings closed under the picker');
    q<HTMLElement>('.modal.picker .pick-row')!.click();
    await waitFor(() => ui.modal && ui.modal.kind === 'confirm', 15000, 'the restore summary');
    const text = q('.modal.small')?.textContent ?? '';
    expect(/1 files will be downloaded, 1 changed files will be replaced/.test(text), `summary: ${text}`);
    expect(!!q('.modal.small input[type=checkbox]'), 'no "Keep my changed files" option');
    ((ui.modal as { resolve: (v: boolean) => void }).resolve)(true);
    await waitFor(() => vault.files.includes('Sync load/n07.md'), 15000, 'the deleted note to come back');
    await waitFor(() => !sync.info.running, 15000, 'the restore to end');
    expect(!(await api.read('Welcome.md')).text.includes('Edited and not backed up'), 'the edited note was not rolled back');
    expect((await api.syncDevMock('list')) === before, 'a restore changed what is on Drive');
  });

  await check('Disconnect forgets the account, and sync is off until connected again', async () => {
    const dis = await waitFor(() => q<HTMLButtonElement>('[data-sync="disconnect"]'), 4000, 'the Disconnect button');
    dis.click();
    await waitFor(() => !sync.info.connected, 6000, 'the disconnected state');
    await waitFor(() => q('[data-sync="connect"]'), 4000, 'the Connect button again');
    expect(!q('[data-sync="ribbon"]'), 'the sync button is still in the ribbon');
    await api.syncRun('sync').then(
      () => expect(false, 'a run started while disconnected'),
      (e) => expect(/not_connected/.test(String(e)), String(e)),
    );
    await api.syncDevMock('stop');
    await refreshSync();
    await refreshHistory();
    ui.settingsOpen = false;
    await wait(100);
  });
}
