// Tabs: opening, replacing, pinning, reordering, closing and reopening, and back/forward history per tab.
// One tab per file: opening a file that is already open in another tab focuses that tab.

import { kindOf } from '../lib/paths';
import type { TabState, ViewMode } from '../types';

let counter = 0;
const newId = () => `t${Date.now().toString(36)}${(counter++).toString(36)}`;

export interface ClosedTab {
  path: string;
  mode: ViewMode;
}

export class TabsStore {
  tabs = $state<TabState[]>([]);
  activeId = $state<string | null>(null);
  closed: ClosedTab[] = [];
  defaultMode: ViewMode = 'live';
  /** Called when the last tab of this store was closed or moved away (a pane then closes itself). */
  onEmpty: (() => void) | null = null;

  active = $derived(this.tabs.find((t) => t.id === this.activeId) ?? null);

  private make(path: string): TabState {
    const kind = kindOf(path);
    return { id: newId(), path, kind, pinned: false, mode: this.defaultMode, history: [path], pos: 0, scroll: 0, cursor: 0 };
  }

  find(path: string): TabState | undefined {
    return this.tabs.find((t) => t.path === path);
  }

  /**
   * Opens `path`. An already open file is focused. Otherwise the active tab is replaced (its history grows),
   * unless `newTab` is set, nothing is open or the active tab is pinned.
   */
  open(path: string, opts: { newTab?: boolean } = {}): TabState {
    const existing = this.find(path);
    if (existing) {
      this.activeId = existing.id;
      return existing;
    }
    const cur = this.active;
    // The start page tab is never replaced by the file that is opened next to it.
    if (!opts.newTab && cur && !cur.pinned && cur.kind !== 'start') {
      this.navigate(cur, path);
      return cur;
    }
    const tab = this.make(path);
    const at = cur ? this.tabs.findIndex((t) => t.id === cur.id) + 1 : this.tabs.length;
    this.tabs.splice(at, 0, tab);
    this.activeId = tab.id;
    return this.tabs[at];
  }

  /** Points a tab at another file and records it in the tab's history. */
  navigate(tab: TabState, path: string) {
    tab.history = [...tab.history.slice(0, tab.pos + 1), path];
    tab.pos = tab.history.length - 1;
    this.setPath(tab, path);
  }

  private setPath(tab: TabState, path: string) {
    tab.path = path;
    tab.kind = kindOf(path);
    tab.scroll = 0;
    tab.cursor = 0;
  }

  canBack(tab = this.active) {
    return !!tab && tab.pos > 0;
  }
  canForward(tab = this.active) {
    return !!tab && tab.pos < tab.history.length - 1;
  }

  back() {
    const t = this.active;
    if (!t || !this.canBack(t)) return;
    t.pos--;
    this.setPath(t, t.history[t.pos]);
  }

  forward() {
    const t = this.active;
    if (!t || !this.canForward(t)) return;
    t.pos++;
    this.setPath(t, t.history[t.pos]);
  }

  activate(id: string) {
    if (this.tabs.some((t) => t.id === id)) this.activeId = id;
  }

  /** Closes a tab (a pinned one only when `force` is set). Returns true when it was closed. */
  close(id: string, force = false): boolean {
    const i = this.tabs.findIndex((t) => t.id === id);
    if (i < 0) return false;
    const tab = this.tabs[i];
    if (tab.pinned && !force) return false;
    this.closed.push({ path: tab.path, mode: tab.mode });
    if (this.closed.length > 25) this.closed.shift();
    this.tabs.splice(i, 1);
    if (this.activeId === id) this.activeId = (this.tabs[i] ?? this.tabs[i - 1])?.id ?? null;
    if (!this.tabs.length) this.onEmpty?.();
    return true;
  }

  /** Takes a tab out without recording it as closed (it is moving to another pane). */
  detach(id: string): TabState | null {
    const i = this.tabs.findIndex((t) => t.id === id);
    if (i < 0) return null;
    const [tab] = this.tabs.splice(i, 1);
    if (this.activeId === id) this.activeId = (this.tabs[i] ?? this.tabs[i - 1])?.id ?? null;
    if (!this.tabs.length) this.onEmpty?.();
    return tab;
  }

  /** Adds a tab that came from another pane. A file that is already open here is focused instead. */
  attach(tab: TabState, at?: number): TabState {
    const have = this.find(tab.path);
    if (have) {
      this.activeId = have.id;
      return have;
    }
    const i = at === undefined ? this.tabs.length : Math.max(0, Math.min(this.tabs.length, at));
    this.tabs.splice(i, 0, tab);
    this.activeId = tab.id;
    return this.tabs[i];
  }

  closeOthers(id: string) {
    for (const t of [...this.tabs]) if (t.id !== id && !t.pinned) this.close(t.id);
    this.activeId = id;
  }

  closeRight(id: string) {
    const i = this.tabs.findIndex((t) => t.id === id);
    for (const t of this.tabs.slice(i + 1)) this.close(t.id);
  }

  togglePin(id: string) {
    const t = this.tabs.find((x) => x.id === id);
    if (!t) return;
    t.pinned = !t.pinned;
    // Pinned tabs stay together at the left.
    const pinned = this.tabs.filter((x) => x.pinned);
    this.tabs = [...pinned, ...this.tabs.filter((x) => !x.pinned)];
  }

  /** Moves a tab so that it ends up at index `to` (a pinned tab cannot leave the pinned group and vice versa). */
  move(id: string, to: number) {
    const from = this.tabs.findIndex((t) => t.id === id);
    if (from < 0) return;
    const tab = this.tabs[from];
    const pinnedCount = this.tabs.filter((t) => t.pinned).length;
    const lo = tab.pinned ? 0 : pinnedCount;
    const hi = tab.pinned ? pinnedCount - 1 : this.tabs.length - 1;
    const target = Math.max(lo, Math.min(hi, to));
    if (target === from) return;
    const copy = [...this.tabs];
    copy.splice(from, 1);
    copy.splice(target, 0, tab);
    this.tabs = copy;
  }

  reopen(): TabState | null {
    for (;;) {
      const c = this.closed.pop();
      if (!c) return null;
      if (this.find(c.path)) continue;
      const tab = this.open(c.path, { newTab: true });
      tab.mode = c.mode;
      return tab;
    }
  }

  next(delta: number) {
    if (this.tabs.length < 2) return;
    const i = this.tabs.findIndex((t) => t.id === this.activeId);
    this.activeId = this.tabs[(i + delta + this.tabs.length) % this.tabs.length].id;
  }

  /** A file or folder was renamed or moved: follow it in every tab and history. */
  renamePaths(from: string, to: string) {
    const fix = (p: string) => (p === from ? to : p.startsWith(from + '/') ? to + p.slice(from.length) : p);
    for (const t of this.tabs) {
      t.path = fix(t.path);
      t.history = t.history.map(fix);
    }
    for (const c of this.closed) c.path = fix(c.path);
  }

  /** Files were deleted: close their tabs (pinned ones included) and drop them from the histories. */
  removePaths(paths: string[]) {
    const gone = (p: string) => paths.some((q) => p === q || p.startsWith(q + '/'));
    for (const t of [...this.tabs]) if (gone(t.path)) this.close(t.id, true);
    for (const t of this.tabs) {
      const keep = t.history.map((p, i) => ({ p, i })).filter(({ p }) => !gone(p));
      const posPath = t.history[t.pos];
      t.history = keep.map((k) => k.p);
      t.pos = Math.max(0, t.history.lastIndexOf(posPath));
    }
    this.closed = this.closed.filter((c) => !gone(c.path));
  }

  restore(tabs: TabState[], active: string | null) {
    this.tabs = tabs.map((t) => ({ ...t, history: t.history?.length ? t.history : [t.path], pos: Math.min(t.pos ?? 0, (t.history?.length ?? 1) - 1) }));
    this.activeId = this.tabs.some((t) => t.id === active) ? active : (this.tabs[0]?.id ?? null);
  }
}
