// Google Drive sync: the connection and run state the Rust side reports, the history, and the actions of the
// Sync settings (Rust side: `src-tauri/src/gsync`). Nothing secret ever reaches this side: only the email.

import { api, onSyncDone, onSyncStatus } from '../api';
import { i18n, t, type Key } from '../i18n/index.svelte';
import type { RemoteVault, SyncConfig, SyncInfo, SyncReport } from '../types';
import { openVault } from './ops';
import { confirmDialog, pickDialog, ui } from './ui.svelte';
import { vault } from './vault.svelte';

const blank: SyncInfo = {
  available: false, mock: false, connected: false, account: '', reauth: false, connecting: false, running: false, progress: null, offline: false,
  lastError: '', vaultOpen: false, vaultEmpty: false, vaultName: '', hasState: false, lastSync: 0, lastStatus: '', nextDue: 0, config: { interval: '1h', excludes: [] },
};

export const sync = $state<{ info: SyncInfo; history: SyncReport[]; conflicts: string[]; ready: boolean }>({ info: { ...blank }, history: [], conflicts: [], ready: false });

const ERR: Record<string, Key> = {
  failed: 'sync.err.failed',
  offline: 'sync.err.offline',
  denied: 'sync.err.denied',
  timeout: 'sync.err.timeout',
  state: 'sync.err.state',
  busy: 'sync.err.busy',
  not_empty: 'sync.err.notEmpty',
  no_keyring: 'sync.err.no_keyring',
  unavailable: 'sync.err.unavailable',
  reauth: 'sync.err.reauth',
  not_connected: 'sync.err.not_connected',
};
/** The words for an error code from the Rust side. */
export const errText = (code: unknown) => t(ERR[String(code)] ?? 'sync.err.failed');

export const INTERVALS = ['off', '15m', '1h', '6h', '1d'] as const;

export async function refreshSync(): Promise<void> {
  try {
    sync.info = await api.syncInfo();
    sync.ready = true;
  } catch {
    sync.info = { ...blank };
  }
}

export async function refreshHistory(): Promise<void> {
  try {
    sync.history = vault.info ? await api.syncHistory() : [];
  } catch {
    sync.history = [];
  }
}

let started = false;

/** Subscribes to the status and finished-run events (once). */
export async function initSync(): Promise<void> {
  if (started) return;
  started = true;
  await refreshSync();
  await onSyncStatus((s) => (sync.info = s));
  await onSyncDone((r) => {
    void refreshHistory();
    if (r.pendingDeletes && r.pendingDeletes.length > 0 && r.trigger !== 'close') void confirmMassDelete(r.pendingDeletes);
    if (r.conflicts > 0) {
      sync.conflicts = [...r.conflictFiles];
      ui.toast(t('sync.conflictToast', { n: r.conflicts }), 'error');
    } else if (r.status === 'ok' && r.trigger !== 'schedule') {
      ui.toast(t('sync.doneToast', { up: r.uploaded, down: r.downloaded }));
    } else if (r.status === 'reauth') {
      ui.toast(t('sync.reauthToast'), 'error');
    } else if (r.status === 'errors' || r.status === 'failed') {
      ui.toast(t('sync.errorsToast', { n: Math.max(1, r.errors) }), 'error');
    }
    // Files that arrived are picked up by the file watcher; a restore also brought the settings: reload them.
    if (r.trigger === 'restore' && r.status !== 'failed' && vault.info) void openVault(vault.info.root);
  });
}

export async function connect(): Promise<void> {
  try {
    await api.syncConnect(i18n.lang);
    ui.toast(t('sync.connected'));
  } catch (e) {
    const code = String(e);
    if (code !== 'cancelled') ui.toast(errText(code), 'error');
  }
  await refreshSync();
}

export async function disconnect(): Promise<void> {
  await api.syncDisconnect().catch(() => undefined);
  sync.conflicts = [];
  await refreshSync();
  ui.toast(t('sync.disconnected'));
}

export async function backUpNow(): Promise<void> {
  try {
    await api.syncRun('sync');
  } catch (e) {
    ui.toast(errText(e), 'error');
  }
}

export async function setConfig(patch: Partial<SyncConfig>): Promise<void> {
  const next = { ...sync.info.config, ...patch };
  sync.info.config = next;
  await api.syncSetConfig(next).catch(() => undefined);
  await refreshSync();
}

export async function remoteVaults(): Promise<RemoteVault[]> {
  try {
    return await api.syncRemoteVaults();
  } catch (e) {
    ui.toast(errText(e), 'error');
    return [];
  }
}

let massAsking = false;

/** One run wants to move many files to the Drive trash: ask first. Cancel leaves them where they are. */
export async function confirmMassDelete(files: string[]): Promise<void> {
  if (massAsking) return;
  massAsking = true;
  try {
    const shown = files.slice(0, 8).join(', ') + (files.length > 8 ? ', ...' : '');
    const { ok } = await confirmDialog({ title: t('sync.mass.title'), text: t('sync.mass.text', { n: files.length, files: shown }), ok: t('sync.mass.ok'), danger: true });
    if (ok) await api.syncRun('confirm').catch((e) => ui.toast(errText(e), 'error'));
  } finally {
    massAsking = false;
  }
}

export async function restoreInto(id: string, keepLocal = false): Promise<void> {
  try {
    await api.syncRestore(id, keepLocal);
  } catch (e) {
    ui.toast(errText(e), 'error');
  }
}

/** The whole Restore from Drive flow: choose the Drive vault, see the summary, choose to replace or keep, run. */
export async function restoreFlow(when: (ms: number) => string): Promise<void> {
  const found = await remoteVaults();
  const pick = await pickDialog({
    placeholder: t('sync.restore.pick'),
    items: () => found.map((v) => ({ id: v.id, label: v.name, right: t('sync.restore.files', { n: v.files }), detail: v.updated ? when(v.updated) : '' })),
    empty: t('sync.restore.empty'),
  });
  if (!pick) return;
  let plan: SyncReport;
  try {
    plan = await api.syncRestorePlan(pick.id);
  } catch (e) {
    ui.toast(errText(e), 'error');
    return;
  }
  if (plan.plannedDownloads === 0 && plan.plannedReplaces === 0) {
    ui.toast(t('sync.restore.nothing'));
    return;
  }
  const { ok, checked } = await confirmDialog({
    title: t('sync.restore.title'),
    text: t('sync.restore.summary', { n: plan.plannedDownloads, m: plan.plannedReplaces }),
    ok: t('sync.restore'),
    checkbox: plan.plannedReplaces > 0 ? t('sync.restore.keep') : undefined,
  });
  if (ok) await restoreInto(pick.id, checked);
}

export async function pullNow(): Promise<void> {
  try {
    await api.syncRun('pull');
  } catch {
    ui.toast(errText('failed'), 'error');
  }
}

/** One line for the last run or the current state, for the status line of the Sync settings. */
export function statusLine(i: SyncInfo): string {
  if (!i.available) return t('sync.unavailable');
  if (!i.connected) return t('sync.notConnected');
  if (i.reauth) return t('sync.reauth');
  if (i.running) return i.progress && i.progress.total > 0 ? t('sync.running.n', { done: i.progress.done, total: i.progress.total }) : t('sync.running');
  if (i.offline) return t('sync.offline');
  if (!i.lastSync) return t('sync.never');
  const when = new Date(i.lastSync).toLocaleString(i18n.lang);
  return t(i.lastStatus === 'ok' ? 'sync.last.ok' : 'sync.last.problem', { when });
}
