// Scripted screens of the Google Drive sync for the screenshots (`--shot sync-off|sync-on|sync-conflict|sync-restore`).
// They run against the in-process mock Drive; nothing leaves this computer.

import { api } from '../api';
import * as ops from '../state/ops';
import { vault } from '../state/vault.svelte';
import { backupUi, connectUi, mockPut, openSyncSettings, q, startMock, wait, waitFor } from './syncdev';

async function history() {
  await startMock();
  await connectUi();
  await backupUi();
  await mockPut('Inbox/Idea from Drive.md', '# An idea\nWritten on another computer.\n');
  const w = (await api.read('Cooking/Pasta.md')).text;
  await api.write('Cooking/Pasta.md', w + '\n- add basil\n');
  await backupUi();
  await backupUi();
}

export async function syncShot(name: string, emptyVault?: string) {
  if (name === 'sync-off') {
    await startMock();
    openSyncSettings();
  } else if (name === 'sync-on') {
    await history();
    q<HTMLButtonElement>('.sync-run-head')?.click();
  } else if (name === 'sync-conflict') {
    await history();
    const w = (await api.read('Welcome.md')).text;
    await api.write('Welcome.md', w + '\n\nEdited on this computer.\n');
    await mockPut('Welcome.md', '# Welcome\nEdited on another computer.\n');
    await backupUi();
    await waitFor(() => q('[data-sync="conflicts"]'), 8000, 'the conflict notice');
    q<HTMLButtonElement>('.sync-run-head')?.click();
  } else if (name === 'sync-restore') {
    await startMock();
    await connectUi();
    await backupUi();
    if (!emptyVault) return;
    const ok = await ops.openVault(emptyVault);
    if (!ok) return;
    await wait(600);
    openSyncSettings();
    const btn = await waitFor(() => q<HTMLButtonElement>('[data-sync="restore"]'), 8000, 'the Restore button');
    await waitFor(() => !btn.disabled && vault.info, 4000, 'the vault');
    btn.click();
  }
}
