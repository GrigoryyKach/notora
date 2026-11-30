// The workspace of the open vault: tabs, panel sizes and which folders are expanded.
// Saved to `.notora/workspace.json` so the vault comes back as it was left.

import { api } from '../api';
import { bindActivePane } from './bridge.svelte';
import { START_PATH, kindOf } from '../lib/paths';
import type { TabState, ViewMode, WorkspaceState } from '../types';
import type { TabsStore } from './tabs.svelte';
import { Leaf, findLeaf, leavesOf, removeLeaf, restorePane, serializePane, splitLeaf, type PaneNode } from './panes.svelte';
import { vault } from './vault.svelte';

export const LEFT_MIN = 180;
export const LEFT_MAX = 560;
export const RIGHT_MIN = 200;
export const RIGHT_MAX = 560;

class Workspace {
  /** The tree of panes (split view). With no split it is one pane. */
  root = $state.raw<PaneNode>(new Leaf());
  activeLeafId = $state('');
  /** Which file holds the layout: a second window keeps its own. */
  stateFile = 'workspace.json';
  /** Whether the side panels start closed (the second window). */
  compact = false;
  defaultMode: ViewMode = 'live';

  constructor() {
    this.watch(this.root as Leaf);
    this.activeLeafId = this.root.id;
  }

  /** The panes, left to right and top to bottom. */
  leaves(): Leaf[] {
    return leavesOf(this.root);
  }

  get activeLeaf(): Leaf {
    return findLeaf(this.root, this.activeLeafId) ?? this.leaves()[0];
  }

  /** The tabs of the pane that has the focus. Commands, the tree and links work on this one. */
  get tabs(): TabsStore {
    return this.activeLeaf.tabs;
  }

  /** A pane closes itself when its last tab goes (unless it is the only pane). */
  private watch(leaf: Leaf) {
    leaf.tabs.defaultMode = this.defaultMode;
    leaf.tabs.onEmpty = () => this.dropPane(leaf);
  }

  private makeLeaf(): Leaf {
    const l = new Leaf();
    this.watch(l);
    return l;
  }

  private dropPane(leaf: Leaf) {
    if (this.leaves().length < 2) return;
    const all = this.leaves();
    const i = all.indexOf(leaf);
    this.root = removeLeaf(this.root, leaf);
    if (this.activeLeafId === leaf.id) {
      const rest = this.leaves();
      this.activeLeafId = (rest[Math.min(i, rest.length - 1)] ?? rest[0]).id;
    }
    this.saveSoon();
  }

  activateLeaf(id: string) {
    if (this.activeLeafId !== id && findLeaf(this.root, id)) this.activeLeafId = id;
  }

  /** Opens `path` in a new pane next to the active one: `right` or `below`. */
  openSplit(path: string, where: 'right' | 'below'): void {
    const from = this.activeLeaf;
    const fresh = this.makeLeaf();
    const cur = from.tabs.active;
    const tab = fresh.tabs.open(path, { newTab: true });
    if (cur && cur.path === path) tab.mode = cur.mode;
    this.root = splitLeaf(this.root, from, where === 'right' ? 'row' : 'col', false, fresh);
    this.activeLeafId = fresh.id;
    this.saveSoon();
  }

  /** Moves a tab to another pane (`center`), or to a new pane on one of its edges. */
  moveTab(fromId: string, tabId: string, toId: string, zone: 'center' | 'left' | 'right' | 'top' | 'bottom', index?: number): void {
    const from = findLeaf(this.root, fromId);
    const to = findLeaf(this.root, toId);
    if (!from || !to) return;
    if (from === to && (zone === 'center' || from.tabs.tabs.length < 2)) return;
    const tab = from.tabs.detach(tabId);
    if (!tab) return;
    if (zone === 'center') {
      to.tabs.attach(tab, index);
    } else {
      const fresh = this.makeLeaf();
      fresh.tabs.attach(tab);
      this.root = splitLeaf(this.root, to, zone === 'left' || zone === 'right' ? 'row' : 'col', zone === 'left' || zone === 'top', fresh);
      this.activeLeafId = fresh.id;
      this.saveSoon();
      return;
    }
    this.activeLeafId = to.id;
    this.saveSoon();
  }

  /** Whether any pane has `path` open. */
  hasPath(path: string): boolean {
    return this.leaves().some((l) => l.tabs.find(path));
  }

  /** Every open tab of every pane. */
  allTabs(): TabState[] {
    return this.leaves().flatMap((l) => l.tabs.tabs);
  }

  renamePaths(from: string, to: string) {
    for (const l of this.leaves()) l.tabs.renamePaths(from, to);
  }

  removePaths(paths: string[]) {
    for (const l of [...this.leaves()]) l.tabs.removePaths(paths);
  }
  leftOpen = $state(true);
  rightOpen = $state(true);
  leftWidth = $state(264);
  rightWidth = $state(264);
  leftTab = $state<'files' | 'bookmarks'>('files');
  rightTab = $state<'outline' | 'backlinks' | 'tags' | 'calendar'>('outline');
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
      layout: serializePane(this.root, (v) => $state.snapshot(v) as TabState[]),
      activeLeaf: this.activeLeafId,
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
      await api.stateWrite(this.stateFile, JSON.stringify(this.snapshot()));
    } catch {
      // Read-only vault.
    }
  }

  /** Loads the saved layout; tabs of files that no longer exist are dropped. */
  async load(existing: Set<string>) {
    this.enabled = false;
    this.defaultMode = vault.settings.defaultMode;
    this.root = this.makeLeaf();
    this.activeLeafId = this.root.id;
    this.expanded = new Set();
    if (this.compact) {
      this.leftOpen = false;
      this.rightOpen = false;
    }
    let ws: Partial<WorkspaceState> | null = null;
    try {
      const text = await api.stateRead(this.stateFile);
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
      this.rightTab = ws.rightTab === 'backlinks' || ws.rightTab === 'tags' || ws.rightTab === 'calendar' ? ws.rightTab : 'outline';
      this.expanded = new Set((ws.expanded ?? []).filter((p) => typeof p === 'string'));
      const fix = (t: TabState): TabState | null => {
        if (!t || typeof t.path !== 'string' || !existing.has(t.path)) return null;
        const history = (t.history ?? [t.path]).filter((p) => existing.has(p));
        const h = history.length ? history : [t.path];
        return { ...t, kind: kindOf(t.path), history: h, pos: Math.min(t.pos ?? 0, h.length - 1) };
      };
      const tree = restorePane(ws.layout, fix);
      if (tree) {
        this.root = tree;
        for (const l of leavesOf(tree)) this.watch(l);
        this.activeLeafId = ws.activeLeaf && findLeaf(tree, ws.activeLeaf) ? ws.activeLeaf : leavesOf(tree)[0].id;
      } else {
        const tabs = (ws.tabs ?? []).map(fix).filter((t): t is TabState => !!t);
        const leaf = this.makeLeaf();
        leaf.tabs.restore(tabs, ws.active ?? null);
        this.root = leaf;
        this.activeLeafId = leaf.id;
      }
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
bindActivePane(() => ws.activeLeafId);
void START_PATH;
