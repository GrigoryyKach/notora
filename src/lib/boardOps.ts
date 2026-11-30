// Pure editing operations of the board (JSON Canvas): adding nodes and edges, alignment, keyboard navigation.
// They change the document they are given; the view decides when to save and what to put on the undo stack.

import { DEFAULT_SIZE, newId, type CanvasDoc, type CanvasEdge, type CanvasNode, type Side } from './jsoncanvas';

export const GRID = 20;
export const snap = (v: number, on: boolean) => (on ? Math.round(v / GRID) * GRID : Math.round(v));

const ids = (doc: CanvasDoc) => new Set<string>([...doc.nodes.map((n) => n.id), ...doc.edges.map((e) => e.id)]);

export function addNode(doc: CanvasDoc, n: Partial<CanvasNode> & { type: string; x: number; y: number }): CanvasNode {
  const size = DEFAULT_SIZE[n.type as keyof typeof DEFAULT_SIZE] ?? DEFAULT_SIZE.text;
  const node = { id: newId(ids(doc)), width: size.width, height: size.height, ...n } as CanvasNode;
  if (node.type === 'text' && node.text === undefined) node.text = '';
  doc.nodes.push(node);
  return node;
}

export function addEdge(doc: CanvasDoc, from: CanvasNode, to: CanvasNode, fromSide?: Side, toSide?: Side): CanvasEdge | null {
  if (from.id === to.id) return null;
  const dup = doc.edges.find((e) => e.fromNode === from.id && e.toNode === to.id && (e.fromSide ?? null) === (fromSide ?? null) && (e.toSide ?? null) === (toSide ?? null));
  if (dup) return dup;
  const e: CanvasEdge = { id: newId(ids(doc)), fromNode: from.id, toNode: to.id };
  if (fromSide) e.fromSide = fromSide;
  if (toSide) e.toSide = toSide;
  doc.edges.push(e);
  return e;
}

/** Removes nodes and the edges that touch them (and edges by id). */
export function removeItems(doc: CanvasDoc, nodeIds: Set<string>, edgeIds: Set<string> = new Set()) {
  doc.nodes = doc.nodes.filter((n) => !nodeIds.has(n.id));
  doc.edges = doc.edges.filter((e) => !edgeIds.has(e.id) && !nodeIds.has(e.fromNode) && !nodeIds.has(e.toNode));
}

const GAP_X = 80;
const GAP_Y = 24;

export const parentsOf = (doc: CanvasDoc, id: string) => doc.edges.filter((e) => e.toNode === id).map((e) => e.fromNode);
export const kidsOf = (doc: CanvasDoc, id: string) => doc.edges.filter((e) => e.fromNode === id).map((e) => e.toNode);

/** A new text node to the right of `parent`, below its last child, joined by an edge. */
export function addChild(doc: CanvasDoc, parent: CanvasNode, grid: boolean, color?: string): CanvasNode {
  const byId = new Map(doc.nodes.map((n) => [n.id, n]));
  const kids = kidsOf(doc, parent.id).map((k) => byId.get(k)).filter((k): k is CanvasNode => !!k);
  const size = DEFAULT_SIZE.text;
  // Children grow to the side the existing ones are on; the first child goes to the right.
  const left = kids.length > 0 && kids.every((k) => k.x + k.width / 2 < parent.x + parent.width / 2);
  const x = left ? parent.x - GAP_X - size.width : parent.x + parent.width + GAP_X;
  const y = kids.length ? Math.max(...kids.map((k) => k.y + k.height)) + GAP_Y : parent.y;
  const n = addNode(doc, { type: 'text', x: snap(x, grid), y: snap(y, grid), ...(color ? { color } : parent.color ? { color: parent.color } : {}) });
  addEdge(doc, parent, n, left ? 'left' : 'right', left ? 'right' : 'left');
  return n;
}

/** A new text node below `node`, with the same parent (if it has one). */
export function addSibling(doc: CanvasDoc, node: CanvasNode, grid: boolean): CanvasNode {
  const parents = parentsOf(doc, node.id);
  const byId = new Map(doc.nodes.map((n) => [n.id, n]));
  const parent = parents.length ? byId.get(parents[0]) : undefined;
  const sibs = parent ? kidsOf(doc, parent.id).map((k) => byId.get(k)).filter((k): k is CanvasNode => !!k && Math.abs(k.x - node.x) < 4) : [node];
  const y = Math.max(...sibs.map((k) => k.y + k.height), node.y + node.height) + GAP_Y;
  const n = addNode(doc, { type: 'text', x: snap(node.x, grid), y: snap(y, grid), ...(node.color ? { color: node.color } : {}) });
  if (parent) {
    const e = doc.edges.find((x) => x.fromNode === parent.id && x.toNode === node.id);
    addEdge(doc, parent, n, e?.fromSide, e?.toSide);
  }
  return n;
}

export type AlignKind = 'left' | 'center' | 'right' | 'top' | 'middle' | 'bottom' | 'hdist' | 'vdist';

export function align(nodes: CanvasNode[], kind: AlignKind) {
  if (nodes.length < 2) return;
  const x0 = Math.min(...nodes.map((n) => n.x));
  const x1 = Math.max(...nodes.map((n) => n.x + n.width));
  const y0 = Math.min(...nodes.map((n) => n.y));
  const y1 = Math.max(...nodes.map((n) => n.y + n.height));
  for (const n of nodes) {
    if (kind === 'left') n.x = x0;
    else if (kind === 'right') n.x = x1 - n.width;
    else if (kind === 'center') n.x = Math.round((x0 + x1) / 2 - n.width / 2);
    else if (kind === 'top') n.y = y0;
    else if (kind === 'bottom') n.y = y1 - n.height;
    else if (kind === 'middle') n.y = Math.round((y0 + y1) / 2 - n.height / 2);
  }
  if (kind === 'hdist' || kind === 'vdist') {
    const h = kind === 'hdist';
    const sorted = [...nodes].sort((a, b) => (h ? a.x - b.x : a.y - b.y));
    const total = h ? x1 - x0 : y1 - y0;
    const sizes = sorted.reduce((s, n) => s + (h ? n.width : n.height), 0);
    const gap = (total - sizes) / (sorted.length - 1);
    let pos = h ? x0 : y0;
    for (const n of sorted) {
      if (h) n.x = Math.round(pos);
      else n.y = Math.round(pos);
      pos += (h ? n.width : n.height) + gap;
    }
  }
}

/** The connected node that lies most in the direction `dx, dy` from `from` (arrow-key navigation); `null` when none does. */
export function neighbour(doc: CanvasDoc, from: CanvasNode, dx: number, dy: number): CanvasNode | null {
  const byId = new Map(doc.nodes.map((n) => [n.id, n]));
  const linked = new Set<string>();
  for (const e of doc.edges) {
    if (e.fromNode === from.id) linked.add(e.toNode);
    if (e.toNode === from.id) linked.add(e.fromNode);
  }
  const cx = from.x + from.width / 2;
  const cy = from.y + from.height / 2;
  let best: CanvasNode | null = null;
  let bestScore = -Infinity;
  for (const id of linked) {
    const n = byId.get(id);
    if (!n) continue;
    const vx = n.x + n.width / 2 - cx;
    const vy = n.y + n.height / 2 - cy;
    const len = Math.hypot(vx, vy) || 1;
    const cos = (vx * dx + vy * dy) / len;
    // Within about 60 degrees of the key's direction; nearer and straighter wins.
    if (cos < 0.5) continue;
    const score = cos * 1000 - len;
    if (score > bestScore) {
      bestScore = score;
      best = n;
    }
  }
  return best;
}

/** Copies nodes (and the edges between them) with fresh ids, shifted by `dx, dy`. Returns the new nodes. */
export function cloneNodes(doc: CanvasDoc, nodes: CanvasNode[], dx: number, dy: number): CanvasNode[] {
  const taken = ids(doc);
  const map = new Map<string, string>();
  const out: CanvasNode[] = [];
  for (const n of nodes) {
    const id = newId(taken);
    taken.add(id);
    map.set(n.id, id);
    const c = JSON.parse(JSON.stringify(n)) as CanvasNode;
    c.id = id;
    c.x += dx;
    c.y += dy;
    out.push(c);
  }
  for (const e of [...doc.edges]) {
    if (map.has(e.fromNode) && map.has(e.toNode)) {
      const c = JSON.parse(JSON.stringify(e)) as CanvasEdge;
      c.id = newId(taken);
      taken.add(c.id);
      c.fromNode = map.get(e.fromNode)!;
      c.toNode = map.get(e.toNode)!;
      doc.edges.push(c);
    }
  }
  doc.nodes.push(...out);
  return out;
}

/** Whether any two of the given nodes overlap (used by the layout tests). */
export function overlapping(nodes: CanvasNode[]): [string, string] | null {
  for (let i = 0; i < nodes.length; i++) {
    for (let j = i + 1; j < nodes.length; j++) {
      const a = nodes[i];
      const b = nodes[j];
      if (a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height) return [a.id, b.id];
    }
  }
  return null;
}
