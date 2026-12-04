// Helpers for the Google Drive sync selftest and screenshots. Everything talks to the in-process mock Drive
// (`sync_dev_mock`); no Google account, key or network is involved.

import { api } from '../api';
import { sync, refreshSync, refreshHistory } from '../state/sync.svelte';
import { ui } from '../state/ui.svelte';
import { vault } from '../state/vault.svelte';

export const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
export const q = <T extends Element>(sel: string) => document.querySelector<T>(sel);
export const qa = <T extends Element>(sel: string) => [...document.querySelectorAll<T>(sel)];

export async function waitFor<T>(fn: () => T | null | undefined | false, ms = 10000, what = 'condition'): Promise<T> {
  const end = Date.now() + ms;
  for (;;) {
    const v = fn();
    if (v) return v;
    if (Date.now() > end) throw new Error(`timed out waiting for ${what}`);
    await wait(80);
  }
}

export const remotePrefix = () => `Notora/${vault.info?.name}`;

export async function startMock(): Promise<string> {
  const base = await api.syncDevMock('start');
  await refreshSync();
  return base;
}

export function openSyncSettings() {
  ui.settingsTab = 'sync';
  ui.settingsOpen = true;
}

export async function connectUi(): Promise<void> {
  openSyncSettings();
  const btn = await waitFor(() => q<HTMLButtonElement>('[data-sync="connect"]'), 6000, 'the Connect button');
  btn.click();
  await waitFor(() => q('[data-sync="account"]')?.textContent?.includes('@'), 20000, 'the connected account');
}

export async function backupUi(): Promise<void> {
  openSyncSettings();
  await refreshHistory();
  const beforeId = sync.history[0]?.id ?? 0;
  const btn = await waitFor(() => q<HTMLButtonElement>('[data-sync="now"]'), 6000, 'the Back up now button');
  btn.click();
  await waitFor(() => (sync.history[0]?.id ?? 0) !== beforeId, 40000, 'a finished run');
  await refreshHistory();
  await waitFor(() => !sync.info.running, 20000, 'the run to end');
  await refreshHistory();
  await wait(150);
}

export async function mockPut(rel: string, text: string): Promise<void> {
  await api.syncDevMock('put', `${remotePrefix()}/${rel}`, text);
}
