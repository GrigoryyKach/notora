// The workspace of the open vault: tabs, panel sizes and which folders are expanded.
// Saved to `.notora/workspace.json` so the vault comes back as it was left.

import { api } from '../api';
import { kindOf } from '../lib/paths';
import type { TabState, WorkspaceState } from '../types';
import { TabsStore } from './tabs.svelte';
import { vault } from './vault.svelte';

export const LEFT_MIN = 180;
export const LEFT_MAX = 560;
export const RIGHT_MIN = 200;
export const RIGHT_MAX = 560;

class Workspace {
  tabs = new TabsStore();
  leftOpen = $state(true);
  rightOpen = $state(true);
  leftWidth = $state(264);
  rightWidth = $state(264);
  leftTab = $state<'files' | 'bookmarks'>('files');
  rightTab = $state<'outline' | 'backlinks' | 'tags'>('outline');
  expanded = $state(new Set<string>());
  private timer: ReturnType<typeof setTimeout> | null = null;
  private enabled = false;

  toggleFolder(path: string, open?: boolean) {
    const next = new Set(this.expanded);
    const want = open ?? !next.has(path);
    if (want) next.add(path);
    else next.delete(path);
    this.expanded = next;
    this.saveSoon();
  }

  expandAll(paths: string[]) {
    this.expanded = new Set(paths);
    this.saveSoon();
  }

  collapseAll() {
    this.expanded = new Set();
    this.saveSoon();
  }

  setLeftWidth(w: number) {
    this.leftWidth = Math.max(LEFT_MIN, Math.min(LEFT_MAX, Math.round(w)));
    this.saveSoon();
  }

  setRightWidth(w: number) {
    this.rightWidth = Math.max(RIGHT_MIN, Math.min(RIGHT_MAX, Math.round(w)));
    this.saveSoon();
  }

  snapshot(): WorkspaceState {
    return {
      tabs: $state.snapshot(this.tabs.tabs) as TabState[],
      active: this.tabs.activeId,
      leftOpen: this.leftOpen,
      rightOpen: this.rightOpen,
      leftWidth: this.leftWidth,
      rightWidth: this.rightWidth,
      leftTab: this.leftTab,
      rightTab: this.rightTab,
      expanded: [...this.expanded],
    };
  }

  saveSoon() {
    if (!this.enabled) return;
    if (this.timer) clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.saveNow(), 600);
  }

  async saveNow() {
    if (!this.enabled || !vault.info) return;
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    try {
      await api.stateWrite('workspace.json', JSON.stringify(this.snapshot()));
    } catch {
      // Read-only vault.
    }
  }

  /** Loads the saved layout; tabs of files that no longer exist are dropped. */
  async load(existing: Set<string>) {
    this.enabled = false;
    this.tabs.defaultMode = vault.settings.defaultMode;
    this.tabs.restore([], null);
    this.expanded = new Set();
    let ws: Partial<WorkspaceState> | null = null;
    try {
      const text = await api.stateRead('workspace.json');
      ws = text ? (JSON.parse(text) as Partial<WorkspaceState>) : null;
    } catch {
      ws = null;
    }
    if (ws) {
      const num = (v: unknown, d: number) => (typeof v === 'number' && Number.isFinite(v) ? v : d);
      this.leftOpen = ws.leftOpen ?? true;
      this.rightOpen = ws.rightOpen ?? true;
      this.leftWidth = Math.max(LEFT_MIN, Math.min(LEFT_MAX, num(ws.leftWidth, 264)));
      this.rightWidth = Math.max(RIGHT_MIN, Math.min(RIGHT_MAX, num(ws.rightWidth, 264)));
      this.leftTab = ws.leftTab === 'bookmarks' ? 'bookmarks' : 'files';
      this.rightTab = ws.rightTab === 'backlinks' || ws.rightTab === 'tags' ? ws.rightTab : 'outline';
      this.expanded = new Set((ws.expanded ?? []).filter((p) => typeof p === 'string'));
      const tabs = (ws.tabs ?? [])
        .filter((t): t is TabState => !!t && typeof t.path === 'string' && existing.has(t.path))
        .map((t) => ({ ...t, kind: kindOf(t.path), history: (t.history ?? [t.path]).filter((p) => existing.has(p)) }))
        .map((t) => ({ ...t, history: t.history.length ? t.history : [t.path], pos: Math.min(t.pos ?? 0, Math.max(0, t.history.length - 1)) }));
      this.tabs.restore(tabs, ws.active ?? null);
    }
    this.enabled = true;
  }

  stop() {
    this.enabled = false;
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
  }
}

export const ws = new Workspace();
