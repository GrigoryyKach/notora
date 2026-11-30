// Update check and one-click self-update (Rust side: `selfupdate.rs`, shared with the other NIMVORO tools).

import { api } from '../api';
import { t } from '../i18n/index.svelte';
import type { UpdatePhase } from '../types';
import { docs } from './docs.svelte';
import { ui } from './ui.svelte';
import { ws } from './workspace.svelte';

export const upd = $state<{ version: string; checking: boolean; latest: { tag: string; url: string } | null; checked: boolean; failed: boolean; phase: UpdatePhase | null }>({
  version: '0.0.0',
  checking: false,
  latest: null,
  checked: false,
  failed: false,
  phase: null,
});

const nums = (v: string) => v.replace(/^v/, '').split(/[.+-]/).slice(0, 3).map((x) => Number.parseInt(x, 10) || 0);

/** True when `tag` names a newer version than `current`. */
export function isNewer(tag: string, current: string): boolean {
  const a = nums(tag);
  const b = nums(current);
  for (let i = 0; i < 3; i++) {
    if ((a[i] ?? 0) !== (b[i] ?? 0)) return (a[i] ?? 0) > (b[i] ?? 0);
  }
  return false;
}

export async function checkNow(silent = false): Promise<void> {
  if (upd.checking) return;
  upd.checking = true;
  try {
    const r = await api.checkUpdate();
    upd.checked = true;
    upd.failed = r === null;
    upd.latest = r && isNewer(r.tag, upd.version) ? r : null;
    ui.updateAvailable = upd.latest;
    if (!silent && r === null) ui.toast(t('update.checkFailed'), 'error');
  } catch {
    upd.failed = true;
    upd.checked = true;
  } finally {
    upd.checking = false;
  }
}

let poll: ReturnType<typeof setInterval> | null = null;

export async function startUpdate(): Promise<void> {
  try {
    // Unsaved edits are written before the app is replaced and restarted.
    await docs.saveAll();
    await ws.saveNow();
    const route = await api.applyUpdate();
    if (route === 'launcher') {
      // The launcher takes over; this window is no longer needed.
      setTimeout(() => void api.exit(), 400);
      return;
    }
    if (route === 'page') return;
    upd.phase = { phase: 'downloading', done: 0, total: 0, error: null };
    if (poll) clearInterval(poll);
    poll = setInterval(async () => {
      try {
        const p = await api.updatePhase();
        upd.phase = p;
        if (p.phase === 'idle' && poll) {
          clearInterval(poll);
          poll = null;
          upd.phase = null;
        }
      } catch {
        // The process may be restarting.
      }
    }, 400);
  } catch {
    ui.toast(t('update.checkFailed'), 'error');
  }
}

export function dismissUpdateError() {
  upd.phase = null;
  if (poll) clearInterval(poll);
  poll = null;
}
