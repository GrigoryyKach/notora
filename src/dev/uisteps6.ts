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
