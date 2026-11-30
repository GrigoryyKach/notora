// The file tree as data: building it from the flat listing, which rows are visible, selection with Ctrl and
// Shift, and which drops are allowed. Pure functions, so they are tested without a DOM.

import type { Entry } from '../types';
import { basename, collator, dirname } from './paths';

export interface TreeNode {
  path: string;
  name: string;
  dir: boolean;
  children: TreeNode[];
}

export interface Row {
  node: TreeNode;
  depth: number;
}

function sortNodes(nodes: TreeNode[]) {
  nodes.sort((a, b) => (a.dir === b.dir ? collator.compare(a.name, b.name) : a.dir ? -1 : 1));
  for (const n of nodes) if (n.dir) sortNodes(n.children);
}

/** Folders first, natural sort inside each folder. The root has the empty path. */
export function buildTree(entries: Entry[]): TreeNode {
  const root: TreeNode = { path: '', name: '', dir: true, children: [] };
  const byPath = new Map<string, TreeNode>([['', root]]);
  const sorted = [...entries].sort((a, b) => a.path.length - b.path.length);
  for (const e of sorted) {
    const node: TreeNode = { path: e.path, name: basename(e.path), dir: e.dir, children: [] };
    byPath.set(e.path, node);
    (byPath.get(dirname(e.path)) ?? root).children.push(node);
  }
  sortNodes(root.children);
  return root;
}

/** The rows shown for the given set of expanded folders (the root's children are always shown). */
export function visibleRows(root: TreeNode, expanded: ReadonlySet<string>): Row[] {
  const rows: Row[] = [];
  const walk = (nodes: TreeNode[], depth: number) => {
    for (const n of nodes) {
      rows.push({ node: n, depth });
      if (n.dir && expanded.has(n.path)) walk(n.children, depth + 1);
    }
  };
  walk(root.children, 0);
  return rows;
}

export interface Selection {
  paths: Set<string>;
  anchor: string | null;
}

export const emptySelection = (): Selection => ({ paths: new Set(), anchor: null });

/** Selection after a click: plain selects one, Ctrl toggles, Shift selects the range from the anchor. */
export function clickSelect(sel: Selection, rows: Row[], path: string, mods: { ctrl: boolean; shift: boolean }): Selection {
  if (mods.shift && sel.anchor) {
    const a = rows.findIndex((r) => r.node.path === sel.anchor);
    const b = rows.findIndex((r) => r.node.path === path);
    if (a >= 0 && b >= 0) {
      const [lo, hi] = a < b ? [a, b] : [b, a];
      const paths = new Set(mods.ctrl ? sel.paths : []);
      for (let i = lo; i <= hi; i++) paths.add(rows[i].node.path);
      return { paths, anchor: sel.anchor };
    }
  }
  if (mods.ctrl) {
    const paths = new Set(sel.paths);
    if (paths.has(path)) paths.delete(path);
    else paths.add(path);
    return { paths, anchor: path };
  }
  return { paths: new Set([path]), anchor: path };
}

/** Removes paths whose ancestor is selected too: moving or deleting the folder already covers them. */
export function topLevel(paths: Iterable<string>): string[] {
  const all = [...paths];
  return all.filter((p) => !all.some((q) => q !== p && p.startsWith(q + '/')));
}

/** A drop of `dragged` onto `folder` is allowed unless it changes nothing or puts a folder inside itself. */
export function canDrop(dragged: string[], folder: string): boolean {
  if (dragged.length === 0) return false;
  return dragged.some((p) => dirname(p) !== folder && p !== folder && !(folder + '/').startsWith(p + '/'));
}

/** Folders that must be open to show `path`. */
export function ancestors(path: string): string[] {
  const parts = path.split('/');
  const out: string[] = [];
  for (let i = 1; i < parts.length; i++) out.push(parts.slice(0, i).join('/'));
  return out;
}

/** Row index of `path`, or -1. */
export const rowIndex = (rows: Row[], path: string) => rows.findIndex((r) => r.node.path === path);
