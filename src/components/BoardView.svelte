<script lang="ts">
  import { onDestroy, onMount, tick } from 'svelte';
  import { api } from '../api';
  import { t, tr } from '../i18n/index.svelte';
  import { addChild, addEdge, addNode, addSibling, align, cloneNodes, neighbour, parentsOf, removeItems, snap, GRID, type AlignKind } from '../lib/boardOps';
  import {
    PRESET_COLORS, bounds, cssColor, edgeGeometry, groupMembers, intersects, mindMapLayout, opposite, parseCanvas, serializeCanvas, sideOf,
    type CanvasDoc, type CanvasEdge, type CanvasNode, type Side,
  } from '../lib/jsoncanvas';
  import { basename, dirname, isImage, isMd, labelOf } from '../lib/paths';
  import { docs } from '../state/docs.svelte';
  import * as ops from '../state/ops';
  import { pickDialog, promptDialog } from '../state/ui.svelte';
  import { vault } from '../state/vault.svelte';
  import type { TabState } from '../types';
  import BoardNode from './BoardNode.svelte';
  import Icon from './Icon.svelte';

  let { tab }: { tab: TabState } = $props();
  // svelte-ignore state_referenced_locally
  const path = tab.path;

  let doc = $state<CanvasDoc>({ nodes: [], edges: [] });
  let ready = $state(false);
  let error = $state<string | null>(null);
  let view = $state({ x: 0, y: 0, k: 1 });
  let size = $state({ w: 900, h: 600 });
  let sel = $state<Set<string>>(new Set());
  let selEdge = $state<string | null>(null);
  let editing = $state<string | null>(null);
  let editingEdge = $state<string | null>(null);
  let link = $state<{ from: string; side: Side; x: number; y: number; over: string | null } | null>(null);
  let marquee = $state<{ x0: number; y0: number; x1: number; y1: number } | null>(null);
  let colorOpen = $state(false);
  let root: HTMLDivElement | undefined = $state();
  let destroyed = false;
  let loadedOnce = false;
  let canUndo = $state(false);
  let canRedo = $state(false);

  const grid = $derived(vault.settings.boardSnap);

  // ───────────── document, saving and undo ─────────────

  let cur = '';
  /** What this view last put into the document, to tell its own saves from changes on disk. */
  let written = '';
  const past: string[] = [];
  const future: string[] = [];
  let pastBytes = 0;

  const syncHist = () => {
    canUndo = past.length > 0;
    canRedo = future.length > 0;
  };
  const serialize = () => serializeCanvas($state.snapshot(doc) as CanvasDoc);

  function commit() {
    const text = serialize();
    if (text === cur) return;
    past.push(cur);
    pastBytes += cur.length;
    while (past.length > 200 || pastBytes > 40_000_000) pastBytes -= past.shift()!.length;
    future.length = 0;
    cur = text;
    written = text;
    docs.edit(path, text);
    syncHist();
  }

  function restore(text: string) {
    try {
      doc = parseCanvas(text);
    } catch {
      return;
    }
    cur = text;
    written = text;
    docs.edit(path, text);
    const ids = new Set(doc.nodes.map((n) => n.id));
    sel = new Set([...sel].filter((i) => ids.has(i)));
    if (selEdge && !doc.edges.some((e) => e.id === selEdge)) selEdge = null;
    editing = null;
  }

  function undo() {
    if (editing) return;
    const prev = past.pop();
    if (prev === undefined) return;
    pastBytes -= prev.length;
    future.push(cur);
    restore(prev);
    syncHist();
  }
  function redo() {
    if (editing) return;
    const next = future.pop();
    if (next === undefined) return;
    past.push(cur);
    pastBytes += cur.length;
    restore(next);
    syncHist();
  }

  async function load() {
    try {
      const d = await docs.ensure(path);
      if (destroyed) return;
      doc = parseCanvas(d.text);
      cur = d.text;
      written = d.text;
      ready = true;
      await tick();
      if (!loadedOnce) {
        loadedOnce = true;
        fitAll(false);
        root?.focus();
      }
    } catch (e) {
      error = String(e instanceof Error ? e.message : e);
    }
  }

  const flag = $derived(docs.flag(path));
  // A change from outside replaces the board (and the undo history, which no longer fits).
  $effect(() => {
    flag.rev;
    const d = docs.get(path);
    if (!ready || !d || d.text === written) return;
    try {
      doc = parseCanvas(d.text);
      cur = d.text;
      written = d.text;
      past.length = 0;
      future.length = 0;
      pastBytes = 0;
      syncHist();
    } catch {
      /* keep what is shown */
    }
  });

  // ───────────── view ─────────────

  const nodeMap = $derived(new Map(doc.nodes.map((n) => [n.id, n])));
  const lite = $derived(view.k < 0.3);

  const world = $derived({ x0: -view.x / view.k, y0: -view.y / view.k, x1: (size.w - view.x) / view.k, y1: (size.h - view.y) / view.k });
  const margin = $derived(240 / view.k);

  const visible = $derived.by(() => {
    const r = { x: world.x0 - margin, y: world.y0 - margin, width: world.x1 - world.x0 + 2 * margin, height: world.y1 - world.y0 + 2 * margin };
    // Groups first: they sit below the cards, as the order of the file says only inside each kind.
    const g: CanvasNode[] = [];
    const rest: CanvasNode[] = [];
    for (const n of doc.nodes) {
      if (!intersects(n, r)) continue;
      (n.type === 'group' ? g : rest).push(n);
    }
    return [...g, ...rest];
  });

  const visibleIds = $derived(new Set(visible.map((n) => n.id)));
  const edges = $derived.by(() => {
    const out: { e: CanvasEdge; d: string; mid: { x: number; y: number }; a: { x: number; y: number }; b: { x: number; y: number }; fs: Side; ts: Side }[] = [];
    for (const e of doc.edges) {
      const a = nodeMap.get(e.fromNode);
      const b = nodeMap.get(e.toNode);
      if (!a || !b) continue;
      if (!visibleIds.has(a.id) && !visibleIds.has(b.id)) continue;
      const g = edgeGeometry(e, a, b);
      out.push({ e, d: g.d, mid: g.mid, a: g.from, b: g.to, fs: g.fromSide, ts: g.toSide });
    }
    return out;
  });

  const linkPath = $derived.by(() => {
    if (!link) return '';
    const from = nodeMap.get(link.from);
    if (!from) return '';
    const p = sideOf(from, link.side);
    return `M ${p.x} ${p.y} L ${link.x} ${link.y}`;
  });

  function toWorld(cx: number, cy: number) {
    const r = root!.getBoundingClientRect();
    return { x: (cx - r.left - view.x) / view.k, y: (cy - r.top - view.y) / view.k };
  }

  function fitAll(animate = true) {
    const b = bounds(doc.nodes);
    if (!b) {
      view = { x: size.w / 2, y: size.h / 2, k: 1 };
      return;
    }
    const k = Math.max(0.1, Math.min(1.2, Math.min((size.w - 80) / b.width, (size.h - 150) / b.height)));
    // The tools float over the top of the board, so the picture sits a little lower.
    const next = { k, x: size.w / 2 - (b.x + b.width / 2) * k, y: size.h / 2 + 36 - (b.y + b.height / 2) * k };
    if (!animate) view = next;
    else tween(view, next, 220);
  }

  function tween(from: { x: number; y: number; k: number }, to: { x: number; y: number; k: number }, ms: number) {
    const t0 = performance.now();
    const step = (now: number) => {
      const p = Math.min(1, (now - t0) / ms);
      const e = 1 - Math.pow(1 - p, 3);
      view = { x: from.x + (to.x - from.x) * e, y: from.y + (to.y - from.y) * e, k: from.k + (to.k - from.k) * e };
      if (p < 1 && !destroyed) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  }

  function zoomBy(f: number, cx = size.w / 2, cy = size.h / 2) {
    const k = Math.max(0.05, Math.min(3, view.k * f));
    const r = k / view.k;
    view = { k, x: cx - (cx - view.x) * r, y: cy - (cy - view.y) * r };
  }

  function reveal(n: CanvasNode) {
    const pad = 60;
    const sx = n.x * view.k + view.x;
    const sy = n.y * view.k + view.y;
    let dx = 0;
    let dy = 0;
    if (sx < pad) dx = pad - sx;
    else if (sx + n.width * view.k > size.w - pad) dx = size.w - pad - (sx + n.width * view.k);
    if (sy < pad) dy = pad - sy;
    else if (sy + n.height * view.k > size.h - pad) dy = size.h - pad - (sy + n.height * view.k);
    if (dx || dy) tween(view, { ...view, x: view.x + dx, y: view.y + dy }, 160);
  }

  // ───────────── pointer interaction ─────────────

  function track(e: PointerEvent, move: (dx: number, dy: number, ev: PointerEvent) => void, up: (moved: boolean, ev: PointerEvent) => void) {
    const sx = e.clientX;
    const sy = e.clientY;
    let moved = false;
    const onMove = (ev: PointerEvent) => {
      const dx = ev.clientX - sx;
      const dy = ev.clientY - sy;
      if (!moved && Math.hypot(dx, dy) < 4) return;
      moved = true;
      move(dx, dy, ev);
    };
    const onUp = (ev: PointerEvent) => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
      up(moved, ev);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
  }

  function bgDown(e: PointerEvent) {
    if (e.button !== 0 && e.button !== 1) return;
    root?.focus();
    colorOpen = false;
    if (editing) endEdit('none');
    editingEdge = null;
    const startView = { ...view };
    if (e.shiftKey && e.button === 0) {
      const p0 = toWorld(e.clientX, e.clientY);
      const base = new Set(sel);
      track(
        e,
        (_dx, _dy, ev) => {
          const p1 = toWorld(ev.clientX, ev.clientY);
          marquee = { x0: p0.x, y0: p0.y, x1: p1.x, y1: p1.y };
          const r = { x: Math.min(p0.x, p1.x), y: Math.min(p0.y, p1.y), width: Math.abs(p1.x - p0.x), height: Math.abs(p1.y - p0.y) };
          const hit = doc.nodes.filter((n) => intersects(n, r)).map((n) => n.id);
          sel = new Set([...base, ...hit]);
        },
        () => (marquee = null),
      );
      return;
    }
    track(
      e,
      (dx, dy) => (view = { ...startView, x: startView.x + dx, y: startView.y + dy }),
      (moved) => {
        if (!moved) {
          sel = new Set();
          selEdge = null;
        }
      },
    );
  }

  function nodeDown(e: PointerEvent, n: CanvasNode) {
    if (e.button !== 0) return;
    if (editing === n.id) {
      e.stopPropagation();
      return;
    }
    e.stopPropagation();
    root?.focus();
    colorOpen = false;
    if (editing) endEdit('none');
    editingEdge = null;
    selEdge = null;
    const multi = e.shiftKey || e.ctrlKey || e.metaKey;
    const wasSelected = sel.has(n.id);
    if (multi) {
      const next = new Set(sel);
      if (wasSelected) next.delete(n.id);
      else next.add(n.id);
      sel = next;
      if (wasSelected) return;
    } else if (!wasSelected) {
      sel = new Set([n.id]);
    }
    // The cards that move: the selection, and what lies inside a selected group.
    const moving = new Map<string, { x: number; y: number }>();
    for (const id of sel) {
      const m = nodeMap.get(id);
      if (!m) continue;
      moving.set(id, { x: m.x, y: m.y });
      if (m.type === 'group') for (const c of groupMembers(doc, m)) if (!moving.has(c.id)) moving.set(c.id, { x: c.x, y: c.y });
    }
    track(
      e,
      (dx, dy) => {
        for (const [id, s] of moving) {
          const m = nodeMap.get(id);
          if (!m) continue;
          m.x = snap(s.x + dx / view.k, grid);
          m.y = snap(s.y + dy / view.k, grid);
        }
      },
      (moved) => {
        if (moved) commit();
        else if (!multi && wasSelected && sel.size > 1) sel = new Set([n.id]);
      },
    );
  }

  type Handle = 'n' | 's' | 'e' | 'w' | 'ne' | 'nw' | 'se' | 'sw';
  const HANDLES: Handle[] = ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w'];

  function resizeDown(e: PointerEvent, n: CanvasNode, h: Handle) {
    e.stopPropagation();
    const s = { x: n.x, y: n.y, w: n.width, h: n.height };
    const MIN_W = 60;
    const MIN_H = 36;
    track(
      e,
      (dx, dy) => {
        const ddx = dx / view.k;
        const ddy = dy / view.k;
        let x = s.x;
        let y = s.y;
        let w = s.w;
        let hh = s.h;
        if (h.includes('e')) w = Math.max(MIN_W, s.w + ddx);
        if (h.includes('s')) hh = Math.max(MIN_H, s.h + ddy);
        if (h.includes('w')) {
          w = Math.max(MIN_W, s.w - ddx);
          x = s.x + s.w - w;
        }
        if (h.includes('n')) {
          hh = Math.max(MIN_H, s.h - ddy);
          y = s.y + s.h - hh;
        }
        n.x = snap(x, grid);
        n.y = snap(y, grid);
        n.width = Math.max(MIN_W, snap(w, grid));
        n.height = Math.max(MIN_H, snap(hh, grid));
      },
      (moved) => moved && commit(),
    );
  }

  function nodeAt(x: number, y: number, except?: string): CanvasNode | null {
    for (let i = doc.nodes.length - 1; i >= 0; i--) {
      const n = doc.nodes[i];
      if (n.id !== except && n.type !== 'group' && x >= n.x && x <= n.x + n.width && y >= n.y && y <= n.y + n.height) return n;
    }
    for (let i = doc.nodes.length - 1; i >= 0; i--) {
      const n = doc.nodes[i];
      if (n.id !== except && x >= n.x && x <= n.x + n.width && y >= n.y && y <= n.y + n.height) return n;
    }
    return null;
  }

  const SIDES: Side[] = ['top', 'right', 'bottom', 'left'];
  function nearestSide(n: CanvasNode, x: number, y: number): Side {
    let best: Side = 'left';
    let bd = Infinity;
    for (const s of SIDES) {
      const p = sideOf(n, s);
      const d = Math.hypot(p.x - x, p.y - y);
      if (d < bd) {
        bd = d;
        best = s;
      }
    }
    return best;
  }

  function dotDown(e: PointerEvent, n: CanvasNode, side: Side) {
    e.stopPropagation();
    e.preventDefault();
    const p0 = sideOf(n, side);
    link = { from: n.id, side, x: p0.x, y: p0.y, over: null };
    track(
      e,
      (_dx, _dy, ev) => {
        const p = toWorld(ev.clientX, ev.clientY);
        link = { from: n.id, side, x: p.x, y: p.y, over: nodeAt(p.x, p.y, n.id)?.id ?? null };
      },
      (moved, ev) => {
        const p = toWorld(ev.clientX, ev.clientY);
        link = null;
        if (!moved) return;
        const target = nodeAt(p.x, p.y, n.id);
        if (target) {
          addEdge(doc, n, target, side, nearestSide(target, p.x, p.y));
          commit();
          return;
        }
        // Released on empty ground: a new card there, joined to this one.
        const c = addNode(doc, { type: 'text', x: snap(p.x, grid), y: snap(p.y - 30, grid), ...defaultColor() });
        addEdge(doc, n, c, side, opposite(side));
        sel = new Set([c.id]);
        commit();
        editing = c.id;
      },
    );
  }

  function onWheel(e: WheelEvent) {
    const target = e.target as HTMLElement;
    // A selected note card scrolls its own content.
    const scroller = target.closest('.bnode-scroll');
    if (scroller && scroller.classList.contains('selected') && scroller.scrollHeight > scroller.clientHeight) return;
    if (target.closest('.cm-editor') && editing) return;
    e.preventDefault();
    const r = root!.getBoundingClientRect();
    if (e.shiftKey) {
      view = { ...view, x: view.x - (e.deltaY || e.deltaX) };
      return;
    }
    zoomBy(Math.exp(-e.deltaY * 0.0016), e.clientX - r.left, e.clientY - r.top);
  }

  function bgDouble(e: MouseEvent) {
    if ((e.target as HTMLElement).closest('.bnode, .bedge-hit, .btools, .bcolors, .bedge-label')) return;
    const p = toWorld(e.clientX, e.clientY);
    const n = addNode(doc, { type: 'text', x: snap(p.x - 125, grid), y: snap(p.y - 30, grid), ...defaultColor() });
    sel = new Set([n.id]);
    commit();
    editing = n.id;
  }

  function nodeDouble(e: MouseEvent, n: CanvasNode) {
    e.stopPropagation();
    if (n.type === 'text' || n.type === 'group') {
      editing = n.id;
      sel = new Set([n.id]);
    } else if (n.type === 'file' && n.file) {
      ops.openFile(String(n.file), { newTab: true });
    } else if (n.type === 'link' && n.url) {
      void api.openLink(String(n.url));
    }
  }

  function edgeDown(e: PointerEvent, ed: CanvasEdge) {
    e.stopPropagation();
    root?.focus();
    if (editing) endEdit('none');
    selEdge = ed.id;
    sel = new Set();
  }

  // ───────────── editing and creation ─────────────

  const defaultColor = () => (vault.settings.boardDefaultColor ? { color: vault.settings.boardDefaultColor } : {});

  function endEdit(then: 'none' | 'sibling' | 'child') {
    const id = editing;
    editing = null;
    if (!id) return;
    const n = nodeMap.get(id);
    commit();
    root?.focus();
    if (!n) return;
    if (then === 'sibling') addSiblingOf(n);
    else if (then === 'child') addChildOf(n);
  }

  function addChildOf(n: CanvasNode) {
    const c = addChild(doc, n, grid, vault.settings.boardDefaultColor || undefined);
    sel = new Set([c.id]);
    selEdge = null;
    commit();
    reveal(c);
    editing = c.id;
  }

  function addSiblingOf(n: CanvasNode) {
    const c = addSibling(doc, n, grid);
    sel = new Set([c.id]);
    selEdge = null;
    commit();
    reveal(c);
    editing = c.id;
  }

  const centre = () => ({ x: (size.w / 2 - view.x) / view.k, y: (size.h / 2 - view.y) / view.k });

  function addCard() {
    const c = centre();
    const n = addNode(doc, { type: 'text', x: snap(c.x - 125, grid), y: snap(c.y - 30, grid), ...defaultColor() });
    sel = new Set([n.id]);
    commit();
    editing = n.id;
  }

  async function addNoteCard() {
    const r = await pickDialog({ placeholder: t('board.pickFile'), empty: t('picker.empty'), items: () => vault.files.filter((p) => isMd(p) || isImage(p) || p.endsWith('.pdf')).map((p) => ({ id: p, label: labelOf(basename(p)), detail: dirname(p) })) });
    if (!r) return;
    addFileNode(r.id, centre().x - 200, centre().y - 150);
  }

  function addFileNode(file: string, x: number, y: number) {
    const img = isImage(file);
    const n = addNode(doc, { type: 'file', file, x: snap(x, grid), y: snap(y, grid), ...(img ? { width: 320, height: 240 } : {}) });
    sel = new Set([n.id]);
    commit();
  }

  async function addLinkCard() {
    const url = await promptDialog({ title: t('board.linkTitle'), label: t('board.linkLabel'), value: 'https://', ok: t('board.add'), validate: (v) => (/^https?:\/\/\S+$/i.test(v.trim()) ? null : t('board.linkInvalid')) });
    if (!url) return;
    const c = centre();
    const n = addNode(doc, { type: 'link', url: url.trim(), x: snap(c.x - 150, grid), y: snap(c.y - 60, grid) });
    sel = new Set([n.id]);
    commit();
  }

  function addGroup() {
    const chosen = doc.nodes.filter((n) => sel.has(n.id) && n.type !== 'group');
    const b = bounds(chosen);
    const c = centre();
    const pad = 30;
    const n = addNode(doc, b ? { type: 'group', label: t('board.groupLabel'), x: b.x - pad, y: b.y - pad - 20, width: b.width + 2 * pad, height: b.height + 2 * pad + 20 } : { type: 'group', label: t('board.groupLabel'), x: snap(c.x - 200, grid), y: snap(c.y - 150, grid) });
    // A group sits below what it holds.
    doc.nodes.splice(doc.nodes.indexOf(n), 1);
    doc.nodes.unshift(n);
    sel = new Set([n.id]);
    commit();
  }

  function deleteSelection() {
    if (selEdge) {
      removeItems(doc, new Set(), new Set([selEdge]));
      selEdge = null;
    } else if (sel.size) {
      removeItems(doc, new Set(sel));
      sel = new Set();
    } else return;
    commit();
  }

  function setColor(c: string) {
    const targets = selEdge ? [doc.edges.find((e) => e.id === selEdge)] : doc.nodes.filter((n) => sel.has(n.id));
    for (const x of targets) {
      if (!x) continue;
      if (c) x.color = c;
      else delete x.color;
    }
    commit();
    colorOpen = false;
  }

  function doAlign(k: AlignKind) {
    align(doc.nodes.filter((n) => sel.has(n.id)), k);
    commit();
  }

  function cycleEnds() {
    const e = doc.edges.find((x) => x.id === selEdge);
    if (!e) return;
    const to = e.toEnd ?? 'arrow';
    const from = e.fromEnd ?? 'none';
    // arrow at the end -> arrows at both -> no arrows -> arrow at the start -> arrow at the end
    if (to === 'arrow' && from === 'none') e.fromEnd = 'arrow';
    else if (to === 'arrow' && from === 'arrow') {
      delete e.fromEnd;
      e.toEnd = 'none';
    } else if (to === 'none' && from === 'none') e.fromEnd = 'arrow';
    else {
      delete e.fromEnd;
      delete e.toEnd;
    }
    commit();
  }

  // ───────────── mind map ─────────────

  let animating = false;
  function autoLayout(direction: 'right' | 'both') {
    const id = [...sel][0];
    if (!id || animating) return;
    const target = mindMapLayout(doc, id, { direction, hGap: 80, vGap: 24 });
    if (!target.size) return;
    const start = new Map<string, { x: number; y: number }>();
    for (const k of target.keys()) {
      const n = nodeMap.get(k);
      if (n) start.set(k, { x: n.x, y: n.y });
    }
    animating = true;
    const t0 = performance.now();
    const step = (now: number) => {
      const p = Math.min(1, (now - t0) / 300);
      const e = 1 - Math.pow(1 - p, 3);
      for (const [k, to] of target) {
        const n = nodeMap.get(k);
        const s = start.get(k);
        if (!n || !s) continue;
        n.x = Math.round(s.x + (to.x - s.x) * e);
        n.y = Math.round(s.y + (to.y - s.y) * e);
      }
      if (p < 1 && !destroyed) requestAnimationFrame(step);
      else {
        animating = false;
        commit();
      }
    };
    requestAnimationFrame(step);
  }

  // ───────────── keyboard ─────────────

  let clip: string | null = null;

  function onKey(e: KeyboardEvent) {
    const el = e.target as HTMLElement;
    if (el.closest('.cm-editor, input, textarea')) return;
    const mod = e.ctrlKey || e.metaKey;
    const one = sel.size === 1 ? nodeMap.get([...sel][0]) : undefined;
    const key = e.key;
    const stop = () => (e.preventDefault(), e.stopPropagation());
    if (mod && key.toLowerCase() === 'z') {
      stop();
      if (e.shiftKey) redo();
      else undo();
    } else if (mod && key.toLowerCase() === 'y') {
      stop();
      redo();
    } else if (mod && key.toLowerCase() === 'a') {
      stop();
      sel = new Set(doc.nodes.map((n) => n.id));
    } else if (mod && key.toLowerCase() === 'd') {
      stop();
      duplicate();
    } else if (mod && (key.toLowerCase() === 'c' || key.toLowerCase() === 'x')) {
      if (!sel.size) return;
      stop();
      clip = JSON.stringify({ nodes: doc.nodes.filter((n) => sel.has(n.id)).map((n) => $state.snapshot(n)), edges: doc.edges.filter((x) => sel.has(x.fromNode) && sel.has(x.toNode)).map((x) => $state.snapshot(x)) });
      if (key.toLowerCase() === 'x') deleteSelection();
    } else if (mod && key.toLowerCase() === 'v') {
      if (!clip) return;
      stop();
      paste();
    } else if (key === 'Tab' && !mod) {
      stop();
      if (one) {
        if (e.shiftKey) {
          const p = parentsOf(doc, one.id)[0];
          if (p) sel = new Set([p]);
        } else addChildOf(one);
      } else if (!sel.size && doc.nodes.length === 0) addCard();
    } else if (key === 'Enter' && !mod) {
      stop();
      if (selEdge) editingEdge = selEdge;
      else if (one) addSiblingOf(one);
      else if (!sel.size) addCard();
    } else if (key === 'F2') {
      stop();
      if (selEdge) editingEdge = selEdge;
      else if (one && (one.type === 'text' || one.type === 'group')) editing = one.id;
    } else if (key === 'Delete' || key === 'Backspace') {
      stop();
      deleteSelection();
    } else if (key === 'Escape') {
      sel = new Set();
      selEdge = null;
      colorOpen = false;
    } else if (key.startsWith('Arrow')) {
      const dx = key === 'ArrowLeft' ? -1 : key === 'ArrowRight' ? 1 : 0;
      const dy = key === 'ArrowUp' ? -1 : key === 'ArrowDown' ? 1 : 0;
      stop();
      if (e.shiftKey && sel.size) {
        for (const n of doc.nodes) if (sel.has(n.id)) ((n.x += dx * GRID), (n.y += dy * GRID));
        commit();
      } else if (one) {
        const nb = neighbour(doc, one, dx, dy);
        if (nb) {
          sel = new Set([nb.id]);
          reveal(nb);
        }
      } else if (!sel.size && doc.nodes.length) {
        sel = new Set([doc.nodes[0].id]);
      }
    } else if (key === '0' && mod) {
      stop();
      fitAll();
    }
  }

  function duplicate() {
    const nodes = doc.nodes.filter((n) => sel.has(n.id));
    if (!nodes.length) return;
    const copies = cloneNodes(doc, nodes, 40, 40);
    sel = new Set(copies.map((n) => n.id));
    commit();
  }

  function paste() {
    if (!clip) return;
    try {
      const data = JSON.parse(clip) as { nodes: CanvasNode[]; edges: CanvasEdge[] };
      // Clone into a scratch document so the ids are fresh, then move the copies over.
      const tmp: CanvasDoc = { nodes: [...data.nodes], edges: [...data.edges] };
      const copies = cloneNodes(tmp, data.nodes, 40, 40);
      doc.nodes.push(...copies);
      doc.edges.push(...tmp.edges.slice(data.edges.length));
      sel = new Set(copies.map((n) => n.id));
      commit();
    } catch {
      /* ignore a broken clipboard */
    }
  }

  // ───────────── drop from the file tree ─────────────

  function onDragOver(e: DragEvent) {
    if (e.dataTransfer?.types.includes('text/plain')) e.preventDefault();
  }
  function onDrop(e: DragEvent) {
    const files = (e.dataTransfer?.getData('text/plain') ?? '').split('\n').filter((p) => vault.files.includes(p));
    if (!files.length) return;
    e.preventDefault();
    const p = toWorld(e.clientX, e.clientY);
    files.forEach((f, i) => addFileNode(f, p.x - 200 + i * 30, p.y - 100 + i * 30));
  }

  // ───────────── lifecycle ─────────────

  let ro: ResizeObserver | null = null;
  onMount(() => {
    void load();
    if (root) {
      root.addEventListener('wheel', onWheel, { passive: false });
      ro = new ResizeObserver(() => {
        if (!root) return;
        size = { w: root.clientWidth, h: root.clientHeight };
      });
      ro.observe(root);
      size = { w: root.clientWidth, h: root.clientHeight };
    }
  });
  onDestroy(() => {
    destroyed = true;
    ro?.disconnect();
    root?.removeEventListener('wheel', onWheel);
    if (editing) commit();
  });

  const colorOf = (c: string | undefined) => cssColor(c);
  const selNodes = $derived(doc.nodes.filter((n) => sel.has(n.id)));
  const selOne = $derived(selNodes.length === 1 ? selNodes[0] : null);
  const canColor = $derived(selNodes.length > 0 || !!selEdge);
  const hasSelection = $derived(selNodes.length > 0 || !!selEdge);

</script>

<div class="board-view">
  <div class="btools" role="toolbar" aria-label={t('board.toolbar')}>
    <button class="icon-btn" title={t('board.addCard')} aria-label={t('board.addCard')} onclick={addCard}><Icon name="card" size={15} /></button>
    <button class="icon-btn" title={t('board.addNote')} aria-label={t('board.addNote')} onclick={() => void addNoteCard()}><Icon name="fileText" size={15} /></button>
    <button class="icon-btn" title={t('board.addLink')} aria-label={t('board.addLink')} onclick={() => void addLinkCard()}><Icon name="link" size={15} /></button>
    <button class="icon-btn" title={t('board.addGroup')} aria-label={t('board.addGroup')} onclick={addGroup}><Icon name="group" size={15} /></button>
    <span class="bsep"></span>
    <button class="icon-btn" title={t('board.undo')} aria-label={t('board.undo')} disabled={!canUndo} onclick={undo}><Icon name="undo" size={15} /></button>
    <button class="icon-btn" title={t('board.redo')} aria-label={t('board.redo')} disabled={!canRedo} onclick={redo}><Icon name="redo" size={15} /></button>
    <span class="bsep"></span>
    <button class="icon-btn" title={t('board.zoomOut')} aria-label={t('board.zoomOut')} onclick={() => zoomBy(1 / 1.25)}><Icon name="zoomOut" size={15} /></button>
    <span class="bzoom">{Math.round(view.k * 100)}%</span>
    <button class="icon-btn" title={t('board.zoomIn')} aria-label={t('board.zoomIn')} onclick={() => zoomBy(1.25)}><Icon name="zoomIn" size={15} /></button>
    <button class="icon-btn" title={t('board.fit')} aria-label={t('board.fit')} onclick={() => fitAll()}><Icon name="fit" size={15} /></button>
    {#if hasSelection}
      <span class="bsep"></span>
      {#if canColor}
        <button class="icon-btn" class:on={colorOpen} title={t('board.color')} aria-label={t('board.color')} aria-expanded={colorOpen} onclick={() => (colorOpen = !colorOpen)}><Icon name="palette" size={15} /></button>
      {/if}
      {#if selEdge}
        <button class="icon-btn" title={t('board.arrows')} aria-label={t('board.arrows')} onclick={cycleEnds}><Icon name="arrowRight" size={15} /></button>
        <button class="icon-btn" title={t('board.edgeLabel')} aria-label={t('board.edgeLabel')} onclick={() => (editingEdge = selEdge)}><Icon name="edit" size={15} /></button>
      {/if}
      {#if selNodes.length >= 2}
        <button class="icon-btn" title={t('board.alignLeft')} aria-label={t('board.alignLeft')} onclick={() => doAlign('left')}><Icon name="alignLeft" size={15} /></button>
        <button class="icon-btn" title={t('board.alignCenter')} aria-label={t('board.alignCenter')} onclick={() => doAlign('center')}><Icon name="alignCenter" size={15} /></button>
        <button class="icon-btn" title={t('board.alignRight')} aria-label={t('board.alignRight')} onclick={() => doAlign('right')}><Icon name="alignRight" size={15} /></button>
        <button class="icon-btn" title={t('board.alignTop')} aria-label={t('board.alignTop')} onclick={() => doAlign('top')}><Icon name="alignTop" size={15} /></button>
        <button class="icon-btn" title={t('board.alignMiddle')} aria-label={t('board.alignMiddle')} onclick={() => doAlign('middle')}><Icon name="alignMiddle" size={15} /></button>
        <button class="icon-btn" title={t('board.alignBottom')} aria-label={t('board.alignBottom')} onclick={() => doAlign('bottom')}><Icon name="alignBottom" size={15} /></button>
        {#if selNodes.length >= 3}
          <button class="icon-btn" title={t('board.distH')} aria-label={t('board.distH')} onclick={() => doAlign('hdist')}><Icon name="distH" size={15} /></button>
          <button class="icon-btn" title={t('board.distV')} aria-label={t('board.distV')} onclick={() => doAlign('vdist')}><Icon name="distV" size={15} /></button>
        {/if}
      {/if}
      {#if selOne}
        <button class="btn small" title={t('board.layoutRight.d')} onclick={() => autoLayout('right')}><Icon name="tree" size={13} />{t('board.layoutRight')}</button>
        <button class="btn small" title={t('board.layoutBoth.d')} onclick={() => autoLayout('both')}>{t('board.layoutBoth')}</button>
      {/if}
      <button class="icon-btn danger" title={t('board.delete')} aria-label={t('board.delete')} onclick={deleteSelection}><Icon name="trash" size={15} /></button>
    {/if}
  </div>
  {#if colorOpen}
    <div class="bcolors" role="group" aria-label={t('board.color')}>
      <button class="bswatch none" title={t('color.none')} aria-label={t('color.none')} onclick={() => setColor('')}></button>
      {#each Object.entries(PRESET_COLORS) as [id, c] (id)}
        <button class="bswatch" style:background={c} title={tr('color.' + id)} aria-label={tr('color.' + id)} onclick={() => setColor(id)}></button>
      {/each}
      <input type="color" class="bcustom" aria-label={t('color.custom')} title={t('color.custom')} onchange={(e) => setColor(e.currentTarget.value)} />
    </div>
  {/if}

  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_static_element_interactions -->
  <div
    class="board"
    bind:this={root}
    tabindex="0"
    role="application"
    aria-label={t('board.label')}
    onpointerdown={bgDown}
    ondblclick={bgDouble}
    onkeydown={onKey}
    ondragover={onDragOver}
    ondrop={onDrop}
    style:--k={view.k}
    style:background-position="{view.x}px {view.y}px"
    style:background-size="{GRID * 2 * view.k}px {GRID * 2 * view.k}px"
  >
    <div class="bworld" style:transform="translate({view.x}px, {view.y}px) scale({view.k})">
      <svg class="bedges" width="1" height="1" overflow="visible">
        <defs>
          <marker id="barrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" orient="auto-start-reverse"><path d="M0 0L10 5L0 10z" fill="context-stroke" /></marker>
        </defs>
        {#each edges as g (g.e.id)}
          {@const col = colorOf(g.e.color)}
          <g class="bedge" class:sel={selEdge === g.e.id} style:--ecolor={col}>
            <path class="bedge-hit" d={g.d} onpointerdown={(e) => edgeDown(e, g.e)} role="presentation" />
            <path class="bedge-line" d={g.d} marker-end={(g.e.toEnd ?? 'arrow') === 'arrow' ? 'url(#barrow)' : undefined} marker-start={g.e.fromEnd === 'arrow' ? 'url(#barrow)' : undefined} />
          </g>
        {/each}
        {#if linkPath}<path class="bedge-line drag" d={linkPath} />{/if}
      </svg>

      {#each visible as n (n.id)}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="bnode bnode-{n.type}"
          class:selected={sel.has(n.id)}
          class:editing={editing === n.id}
          class:colored={!!cssColor(n.color)}
          style:left="{n.x}px"
          style:top="{n.y}px"
          style:width="{n.width}px"
          style:height="{n.height}px"
          style:--ncolor={cssColor(n.color)}
          data-id={n.id}
          onpointerdown={(e) => nodeDown(e, n)}
          ondblclick={(e) => nodeDouble(e, n)}
        >
          <!-- Far out, a card that is a few pixels wide is only its box: no component, no content. -->
          {#if !(lite && n.width * view.k < 44 && n.type !== 'group')}
            <BoardNode node={n} {path} selected={sel.has(n.id)} editing={editing === n.id} {lite} onEnd={endEdit} />
          {/if}
          {#if selOne?.id === n.id && editing !== n.id}
            {#each SIDES as s (s)}
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div class="bdot bdot-{s}" onpointerdown={(e) => dotDown(e, n, s)}></div>
            {/each}
            {#each HANDLES as h (h)}
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div class="bhandle bhandle-{h}" onpointerdown={(e) => resizeDown(e, n, h)}></div>
            {/each}
          {/if}
        </div>
      {/each}

      {#each edges as g (g.e.id)}
        {#if g.e.label || editingEdge === g.e.id}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div class="bedge-label" class:sel={selEdge === g.e.id} style:left="{g.mid.x}px" style:top="{g.mid.y}px" onpointerdown={(e) => edgeDown(e, g.e)} ondblclick={() => (editingEdge = g.e.id)}>
            {#if editingEdge === g.e.id}
              <!-- svelte-ignore a11y_autofocus -->
              <input
                class="bedge-input"
                autofocus
                value={g.e.label ?? ''}
                oninput={(e) => {
                  const v = e.currentTarget.value;
                  if (v) g.e.label = v;
                  else delete g.e.label;
                }}
                onblur={() => {
                  editingEdge = null;
                  commit();
                }}
                onkeydown={(e) => {
                  if (e.key === 'Enter' || e.key === 'Escape') {
                    e.preventDefault();
                    e.stopPropagation();
                    editingEdge = null;
                    commit();
                    root?.focus();
                  }
                }}
              />
            {:else}
              {g.e.label}
            {/if}
          </div>
        {/if}
      {/each}
      {#if marquee}
        <div class="bmarquee" style:left="{Math.min(marquee.x0, marquee.x1)}px" style:top="{Math.min(marquee.y0, marquee.y1)}px" style:width="{Math.abs(marquee.x1 - marquee.x0)}px" style:height="{Math.abs(marquee.y1 - marquee.y0)}px"></div>
      {/if}
    </div>

    {#if ready && !doc.nodes.length}
      <div class="board-empty muted-text">{t('board.emptyHint')}</div>
    {/if}
    {#if error}<div class="board-empty bad">{t('board.failed', { error })}</div>{/if}
  </div>
</div>
