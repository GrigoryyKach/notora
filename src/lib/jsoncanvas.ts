// JSON Canvas 1.0 (https://jsoncanvas.org): the format of `.canvas` files, shared with Obsidian.
//
// The document is kept as parsed JSON, so fields this app does not know stay where they are: nodes and edges are
// plain objects that are edited in place and written back with the same key order and the same tab indentation
// Obsidian uses. A file that is loaded and saved without edits comes out byte for byte the same.

export type Side = 'top' | 'right' | 'bottom' | 'left';
export type EdgeEnd = 'none' | 'arrow';

export interface CanvasNode {
  id: string;
  type: 'text' | 'file' | 'link' | 'group' | string;
  x: number;
  y: number;
  width: number;
  height: number;
  color?: string;
  text?: string;
  file?: string;
  subpath?: string;
  url?: string;
  label?: string;
  background?: string;
  backgroundStyle?: string;
  [key: string]: unknown;
}

export interface CanvasEdge {
  id: string;
  fromNode: string;
  fromSide?: Side;
  fromEnd?: EdgeEnd;
  toNode: string;
  toSide?: Side;
  toEnd?: EdgeEnd;
  color?: string;
  label?: string;
  [key: string]: unknown;
}

export interface CanvasDoc {
  nodes: CanvasNode[];
  edges: CanvasEdge[];
  [key: string]: unknown;
}

/** The six preset colours of the spec (`"1"` to `"6"`), in the order red, orange, yellow, green, cyan, purple. */
export const PRESET_COLORS: Record<string, string> = {
  '1': '#fb464c',
  '2': '#e9973f',
  '3': '#e0de71',
  '4': '#44cf6e',
  '5': '#53dfdd',
  '6': '#a882ff',
};

/** CSS colour of a spec colour value: a preset number or a `#hex` string; `null` for none. */
export function cssColor(c: string | undefined): string | null {
  if (!c) return null;
  if (PRESET_COLORS[c]) return PRESET_COLORS[c];
  return /^#[0-9a-fA-F]{3,8}$/.test(c) ? c : null;
}

export const DEFAULT_SIZE = { text: { width: 250, height: 60 }, file: { width: 400, height: 400 }, link: { width: 300, height: 120 }, group: { width: 400, height: 300 } };

export function emptyDoc(): CanvasDoc {
  return { nodes: [], edges: [] };
}

/** Parses a `.canvas` file. An empty file is an empty board; broken JSON throws. */
export function parseCanvas(text: string): CanvasDoc {
  const t = text.replace(/^﻿/, '').trim();
  if (!t) return emptyDoc();
  const v = JSON.parse(t) as unknown;
  if (!v || typeof v !== 'object' || Array.isArray(v)) throw new Error('not a JSON Canvas file');
  const d = v as CanvasDoc;
  if (!Array.isArray(d.nodes)) d.nodes = [];
  if (!Array.isArray(d.edges)) d.edges = [];
  return d;
}

/** The way Obsidian writes a canvas: tab indentation, no trailing newline. */
export function serializeCanvas(doc: CanvasDoc): string {
  return JSON.stringify(doc, null, '\t');
}

const ID_CHARS = '0123456789abcdef';
export function newId(taken?: Set<string>): string {
  for (;;) {
    let id = '';
    for (let i = 0; i < 16; i++) id += ID_CHARS[Math.floor(Math.random() * 16)];
    if (!taken || !taken.has(id)) return id;
  }
}

export const sideOf = (n: CanvasNode, s: Side): { x: number; y: number } =>
  s === 'top' ? { x: n.x + n.width / 2, y: n.y } : s === 'bottom' ? { x: n.x + n.width / 2, y: n.y + n.height } : s === 'left' ? { x: n.x, y: n.y + n.height / 2 } : { x: n.x + n.width, y: n.y + n.height / 2 };

/** The side of `from` that faces `to`, when the file names none. */
export function autoSide(from: CanvasNode, to: CanvasNode): Side {
  const dx = to.x + to.width / 2 - (from.x + from.width / 2);
  const dy = to.y + to.height / 2 - (from.y + from.height / 2);
  if (Math.abs(dx) * from.height >= Math.abs(dy) * from.width) return dx >= 0 ? 'right' : 'left';
  return dy >= 0 ? 'bottom' : 'top';
}

export const opposite = (s: Side): Side => (s === 'left' ? 'right' : s === 'right' ? 'left' : s === 'top' ? 'bottom' : 'top');

const NORMAL: Record<Side, { x: number; y: number }> = { top: { x: 0, y: -1 }, bottom: { x: 0, y: 1 }, left: { x: -1, y: 0 }, right: { x: 1, y: 0 } };

export interface EdgeGeometry {
  from: { x: number; y: number };
  to: { x: number; y: number };
  fromSide: Side;
  toSide: Side;
  /** SVG path data (a cubic curve that leaves each node at a right angle). */
  d: string;
  /** Middle of the curve, where the label sits. */
  mid: { x: number; y: number };
}

export function edgeGeometry(e: CanvasEdge, a: CanvasNode, b: CanvasNode): EdgeGeometry {
  const fromSide = e.fromSide ?? autoSide(a, b);
  const toSide = e.toSide ?? opposite(autoSide(b, a));
  const p0 = sideOf(a, fromSide);
  const p3 = sideOf(b, toSide);
  const dist = Math.max(40, Math.min(200, Math.hypot(p3.x - p0.x, p3.y - p0.y) / 2));
  const n0 = NORMAL[fromSide];
  const n1 = NORMAL[toSide];
  const p1 = { x: p0.x + n0.x * dist, y: p0.y + n0.y * dist };
  const p2 = { x: p3.x + n1.x * dist, y: p3.y + n1.y * dist };
  const d = `M ${p0.x} ${p0.y} C ${p1.x} ${p1.y}, ${p2.x} ${p2.y}, ${p3.x} ${p3.y}`;
  const mid = { x: (p0.x + 3 * p1.x + 3 * p2.x + p3.x) / 8, y: (p0.y + 3 * p1.y + 3 * p2.y + p3.y) / 8 };
  return { from: p0, to: p3, fromSide, toSide, d, mid };
}

export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export const intersects = (a: Rect, b: Rect) => a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;

/** The nodes inside a group node (by position), used to move a group together with its content. */
export function groupMembers(doc: CanvasDoc, group: CanvasNode): CanvasNode[] {
  return doc.nodes.filter((n) => n !== group && n.x >= group.x && n.y >= group.y && n.x + n.width <= group.x + group.width && n.y + n.height <= group.y + group.height);
}

export function bounds(nodes: CanvasNode[]): Rect | null {
  if (!nodes.length) return null;
  let x0 = Infinity;
  let y0 = Infinity;
  let x1 = -Infinity;
  let y1 = -Infinity;
  for (const n of nodes) {
    x0 = Math.min(x0, n.x);
    y0 = Math.min(y0, n.y);
    x1 = Math.max(x1, n.x + n.width);
    y1 = Math.max(y1, n.y + n.height);
  }
  return { x: x0, y: y0, width: x1 - x0, height: y1 - y0 };
}

// ───────────── mind-map layout ─────────────

export interface LayoutOptions {
  /** `right`: every branch grows to the right; `both`: branches alternate between the two sides. */
  direction: 'right' | 'both';
  hGap: number;
  vGap: number;
}

export const DEFAULT_LAYOUT: LayoutOptions = { direction: 'right', hGap: 80, vGap: 24 };

/** Children of a node in the tree: the targets of its outgoing edges, in the order of the edges, each node once. */
export function childrenOf(doc: CanvasDoc, id: string): string[] {
  const out: string[] = [];
  const have = new Set(doc.nodes.map((n) => n.id));
  for (const e of doc.edges) if (e.fromNode === id && have.has(e.toNode) && !out.includes(e.toNode)) out.push(e.toNode);
  return out;
}

/**
 * New positions for the subtree below `rootId`, as a tree that grows to the right (or to both sides).
 * The root keeps its place. The result is deterministic and no two nodes of the subtree overlap.
 * Returns `id -> {x, y}` for every node of the subtree except the root.
 */
export function mindMapLayout(doc: CanvasDoc, rootId: string, opts: LayoutOptions = DEFAULT_LAYOUT): Map<string, { x: number; y: number }> {
  const byId = new Map(doc.nodes.map((n) => [n.id, n]));
  const root = byId.get(rootId);
  const out = new Map<string, { x: number; y: number }>();
  if (!root) return out;
  const seen = new Set<string>([rootId]);
  const kids = new Map<string, string[]>();
  const walk = (id: string) => {
    const list = childrenOf(doc, id).filter((c) => !seen.has(c));
    for (const c of list) seen.add(c);
    kids.set(id, list);
    for (const c of list) walk(c);
  };
  walk(rootId);
  const height = new Map<string, number>();
  const measure = (id: string): number => {
    const n = byId.get(id)!;
    const cs = kids.get(id) ?? [];
    const own = n.height;
    if (!cs.length) {
      height.set(id, own);
      return own;
    }
    const sum = cs.reduce((a, c) => a + measure(c), 0) + opts.vGap * (cs.length - 1);
    const h = Math.max(own, sum);
    height.set(id, h);
    return h;
  };
  // Place the children of `id` in a column at `x`, centred on the vertical middle `cy` of the parent.
  const place = (id: string, list: string[], side: 1 | -1, cy: number) => {
    const n = byId.get(id)!;
    const total = list.reduce((a, c) => a + height.get(c)!, 0) + opts.vGap * Math.max(0, list.length - 1);
    let y = cy - total / 2;
    for (const c of list) {
      const cn = byId.get(c)!;
      const h = height.get(c)!;
      const x = side === 1 ? (out.get(id) ?? n).x + n.width + opts.hGap : (out.get(id) ?? n).x - opts.hGap - cn.width;
      const mid = y + h / 2;
      out.set(c, { x, y: mid - cn.height / 2 });
      place(c, kids.get(c) ?? [], side, mid);
      y += h + opts.vGap;
    }
  };
  const rootKids = kids.get(rootId) ?? [];
  for (const c of rootKids) measure(c);
  const cy = root.y + root.height / 2;
  if (opts.direction === 'right') {
    place(rootId, rootKids, 1, cy);
  } else {
    const right = rootKids.filter((_, i) => i % 2 === 0);
    const left = rootKids.filter((_, i) => i % 2 === 1);
    place(rootId, right, 1, cy);
    place(rootId, left, -1, cy);
  }
  return out;
}
