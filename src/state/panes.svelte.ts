// Split view: a tree of panes. A leaf is a pane with its own tab bar (a `TabsStore`); a split holds two or more panes side
// by side (`row`) or one above the other (`col`), with the share of the space each one has. Splits can be nested.
//
// The functions here only change the tree. The workspace decides which pane is active and saves the layout.

import type { TabState } from '../types';
import { TabsStore } from './tabs.svelte';

let n = 0;
const newId = (p: string) => `${p}${Date.now().toString(36)}${(n++).toString(36)}`;

export class Leaf {
  readonly kind = 'leaf' as const;
  id: string;
  tabs = new TabsStore();
  constructor(id?: string) {
    this.id = id ?? newId('p');
  }
}

export class Split {
  readonly kind = 'split' as const;
  id: string;
  dir: 'row' | 'col';
  children = $state.raw<PaneNode[]>([]);
  /** Shares of the space, one per child; they add up to 1. */
  sizes = $state<number[]>([]);
  constructor(dir: 'row' | 'col', children: PaneNode[], sizes?: number[], id?: string) {
    this.id = id ?? newId('s');
    this.dir = dir;
    this.children = children;
    this.sizes = sizes && sizes.length === children.length ? sizes : children.map(() => 1 / children.length);
  }
}

export type PaneNode = Leaf | Split;

export function leavesOf(node: PaneNode): Leaf[] {
  return node.kind === 'leaf' ? [node] : node.children.flatMap(leavesOf);
}

export function findLeaf(node: PaneNode, id: string): Leaf | null {
  return leavesOf(node).find((l) => l.id === id) ?? null;
}

export function parentOf(root: PaneNode, target: PaneNode): Split | null {
  if (root.kind === 'leaf') return null;
  for (const c of root.children) {
    if (c === target) return root;
    const p = parentOf(c, target);
    if (p) return p;
  }
  return null;
}

/** Splits `leaf` and puts `fresh` next to it: `before` puts it left of (or above) the old pane. Returns the new root. */
export function splitLeaf(root: PaneNode, leaf: Leaf, dir: 'row' | 'col', before: boolean, fresh: Leaf): PaneNode {
  const parent = parentOf(root, leaf);
  if (parent && parent.dir === dir) {
    // Same direction as the parent: the new pane joins it and takes half of the old pane's share.
    const i = parent.children.indexOf(leaf);
    const sizes = [...parent.sizes];
    const half = sizes[i] / 2;
    sizes[i] = half;
    const at = before ? i : i + 1;
    sizes.splice(at, 0, half);
    const kids = [...parent.children];
    kids.splice(at, 0, fresh);
    parent.children = kids;
    parent.sizes = sizes;
    return root;
  }
  const split = new Split(dir, before ? [fresh, leaf] : [leaf, fresh]);
  if (!parent) return split;
  const i = parent.children.indexOf(leaf);
  const kids = [...parent.children];
  kids[i] = split;
  parent.children = kids;
  return root;
}

/** Takes a pane out of the tree. A split left with one child is replaced by that child. Returns the new root. */
export function removeLeaf(root: PaneNode, leaf: Leaf): PaneNode {
  if (root === leaf) return root;
  const parent = parentOf(root, leaf);
  if (!parent) return root;
  const i = parent.children.indexOf(leaf);
  const kids = parent.children.filter((c) => c !== leaf);
  const sizes = parent.sizes.filter((_, k) => k !== i);
  const total = sizes.reduce((a, b) => a + b, 0) || 1;
  const norm = sizes.map((s) => s / total);
  if (kids.length === 1) {
    const only = kids[0];
    const up = parentOf(root, parent);
    if (!up) return only;
    const j = up.children.indexOf(parent);
    const list = [...up.children];
    list[j] = only;
    up.children = list;
    return root;
  }
  parent.children = kids;
  parent.sizes = norm;
  return root;
}

/** Resizes the divider between child `i` and `i + 1` by `delta` (a share of the whole), keeping both above `min`. */
export function resizeDivider(split: Split, i: number, delta: number, min = 0.1) {
  const a = split.sizes[i] + delta;
  const b = split.sizes[i + 1] - delta;
  if (a < min || b < min) return;
  const s = [...split.sizes];
  s[i] = a;
  s[i + 1] = b;
  split.sizes = s;
}

// ───────────── saving ─────────────

export type SavedPane =
  | { t: 'l'; id: string; tabs: TabState[]; active: string | null }
  | { t: 's'; id: string; dir: 'row' | 'col'; sizes: number[]; children: SavedPane[] };

export function serializePane(node: PaneNode, snap: (v: TabState[]) => TabState[] = (v) => v): SavedPane {
  if (node.kind === 'leaf') return { t: 'l', id: node.id, tabs: snap(node.tabs.tabs), active: node.tabs.activeId };
  return { t: 's', id: node.id, dir: node.dir, sizes: [...node.sizes], children: node.children.map((c) => serializePane(c, snap)) };
}

/** Rebuilds the tree from saved data; `keep` filters the tabs (files that no longer exist are dropped) and empty panes vanish. */
export function restorePane(saved: unknown, keep: (t: TabState) => TabState | null): PaneNode | null {
  const s = saved as SavedPane | null;
  if (!s || typeof s !== 'object') return null;
  if (s.t === 'l') {
    const tabs = (Array.isArray(s.tabs) ? s.tabs : []).map(keep).filter((t): t is TabState => !!t);
    if (!tabs.length) return null;
    const leaf = new Leaf(typeof s.id === 'string' ? s.id : undefined);
    leaf.tabs.restore(tabs, s.active);
    return leaf;
  }
  if (s.t === 's' && Array.isArray(s.children)) {
    const kids: PaneNode[] = [];
    const sizes: number[] = [];
    s.children.forEach((c, i) => {
      const k = restorePane(c, keep);
      if (k) {
        kids.push(k);
        sizes.push(typeof s.sizes?.[i] === 'number' && s.sizes[i] > 0 ? s.sizes[i] : 1);
      }
    });
    if (!kids.length) return null;
    if (kids.length === 1) return kids[0];
    const total = sizes.reduce((a, b) => a + b, 0);
    return new Split(s.dir === 'col' ? 'col' : 'row', kids, sizes.map((x) => x / total), typeof s.id === 'string' ? s.id : undefined);
  }
  return null;
}
