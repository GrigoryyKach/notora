import { EditorState } from '@codemirror/state';
import { SearchQuery } from '@codemirror/search';
import { beforeEach, describe, expect, it } from 'vitest';
import { countMatches } from '../editor/findPanel';
import { Leaf, Split, findLeaf, leavesOf, removeLeaf, resizeDivider, restorePane, serializePane, splitLeaf, type PaneNode } from './panes.svelte';
import { ws } from './workspace.svelte';

const pathsOf = (n: PaneNode) => leavesOf(n).map((l) => l.tabs.tabs.map((t) => t.path).join(','));

describe('split view: the pane tree', () => {
  it('splits a pane to the right and below, and nests', () => {
    const a = new Leaf();
    a.tabs.open('a.md');
    let root: PaneNode = a;
    const b = new Leaf();
    b.tabs.open('b.md');
    root = splitLeaf(root, a, 'row', false, b);
    expect(root.kind).toBe('split');
    expect(pathsOf(root)).toEqual(['a.md', 'b.md']);
    const c = new Leaf();
    c.tabs.open('c.md');
    root = splitLeaf(root, b, 'col', false, c);
    expect(leavesOf(root).map((l) => l.id)).toEqual([a.id, b.id, c.id]);
    // The nested split sits inside the row.
    const row = root as Split;
    expect(row.dir).toBe('row');
    expect(row.children[1].kind).toBe('split');
    expect((row.children[1] as Split).dir).toBe('col');
    // Same direction as the parent: the new pane joins it and takes half of the old share.
    const d = new Leaf();
    d.tabs.open('d.md');
    root = splitLeaf(root, a, 'row', true, d);
    expect((root as Split).children).toHaveLength(3);
    expect((root as Split).sizes.reduce((x, y) => x + y, 0)).toBeCloseTo(1);
    expect(pathsOf(root)[0]).toBe('d.md');
  });

  it('removing a pane collapses a split that is left with one child', () => {
    const a = new Leaf();
    a.tabs.open('a.md');
    const b = new Leaf();
    b.tabs.open('b.md');
    let root: PaneNode = splitLeaf(a, a, 'row', false, b);
    root = removeLeaf(root, b);
    expect(root).toBe(a);
    // and inside a nested tree
    const c = new Leaf();
    root = splitLeaf(root, a, 'row', false, b);
    root = splitLeaf(root, b, 'col', false, c);
    root = removeLeaf(root, c);
    expect((root as Split).children).toEqual([a, b]);
    expect((root as Split).sizes.reduce((x, y) => x + y, 0)).toBeCloseTo(1);
  });

  it('dividers move shares and keep every pane above the minimum', () => {
    const s = new Split('row', [new Leaf(), new Leaf()]);
    resizeDivider(s, 0, 0.2);
    expect(s.sizes[0]).toBeCloseTo(0.7);
    expect(s.sizes[1]).toBeCloseTo(0.3);
    resizeDivider(s, 0, 0.5);
    expect(s.sizes[0]).toBeCloseTo(0.7);
  });

  it('serialises and restores a layout, dropping files that are gone', () => {
    const a = new Leaf();
    a.tabs.open('a.md');
    a.tabs.open('gone.md', { newTab: true });
    const b = new Leaf();
    b.tabs.open('b.md');
    const c = new Leaf();
    c.tabs.open('gone2.md');
    let root: PaneNode = splitLeaf(a, a, 'row', false, b);
    root = splitLeaf(root, b, 'col', false, c);
    const saved = JSON.parse(JSON.stringify(serializePane(root)));
    const exists = new Set(['a.md', 'b.md']);
    const back = restorePane(saved, (t) => (exists.has(t.path) ? t : null))!;
    // The pane that had only a missing file is gone; the split around b collapsed.
    expect(pathsOf(back)).toEqual(['a.md', 'b.md']);
    expect(back.kind).toBe('split');
    expect((back as Split).dir).toBe('row');
    expect((back as Split).sizes.reduce((x, y) => x + y, 0)).toBeCloseTo(1);
    // Everything survives when all files exist.
    const all = restorePane(saved, (t) => t)!;
    expect(pathsOf(all)).toEqual(['a.md,gone.md', 'b.md', 'gone2.md']);
    expect(restorePane(null, (t) => t)).toBeNull();
    expect(restorePane({ t: 'l', id: 'x', tabs: [], active: null }, (t) => t)).toBeNull();
  });
});

describe('split view in the workspace', () => {
  beforeEach(() => {
    ws.root = new Leaf();
    (ws.root as Leaf).tabs.onEmpty = null;
    ws.activeLeafId = ws.root.id;
  });

  it('opens a file to the right and focuses the new pane; closing its last tab closes the pane', () => {
    ws.tabs.open('a.md');
    ws.openSplit('b.md', 'right');
    expect(ws.leaves()).toHaveLength(2);
    expect(ws.tabs.active?.path).toBe('b.md');
    const second = ws.activeLeaf;
    expect(second.tabs.close(second.tabs.active!.id)).toBe(true);
    expect(ws.leaves()).toHaveLength(1);
    expect(ws.tabs.active?.path).toBe('a.md');
  });

  it('the last pane is never closed', () => {
    ws.tabs.open('a.md');
    const t = ws.tabs.active!;
    ws.tabs.close(t.id);
    expect(ws.leaves()).toHaveLength(1);
  });

  it('the same file can be open in two panes, and tabs move between panes and onto edges', () => {
    ws.tabs.open('a.md');
    ws.tabs.open('x.md', { newTab: true });
    const first = ws.activeLeaf;
    ws.openSplit('a.md', 'below');
    expect(ws.leaves().map((l) => l.tabs.tabs.map((t) => t.path))).toEqual([['a.md', 'x.md'], ['a.md']]);
    const x = first.tabs.tabs[1];
    // Dragged onto the middle of the other pane: it moves there.
    ws.moveTab(first.id, x.id, ws.leaves()[1].id, 'center');
    expect(first.tabs.tabs.map((t) => t.path)).toEqual(['a.md']);
    expect(ws.leaves()[1].tabs.tabs.map((t) => t.path)).toEqual(['a.md', 'x.md']);
    // Dragged onto an edge: a new pane appears.
    const x2 = ws.leaves()[1].tabs.tabs[1];
    ws.moveTab(ws.leaves()[1].id, x2.id, first.id, 'right');
    expect(ws.leaves()).toHaveLength(3);
    expect(findLeaf(ws.root, ws.activeLeafId)?.tabs.active?.path).toBe('x.md');
    // A pane's only tab cannot split its own pane.
    const lone = ws.leaves()[2];
    const before = ws.leaves().length;
    ws.moveTab(lone.id, lone.tabs.tabs[0].id, lone.id, 'left');
    expect(ws.leaves()).toHaveLength(before);
    expect(ws.hasPath('a.md')).toBe(true);
    ws.renamePaths('a.md', 'b.md');
    expect(ws.allTabs().filter((t) => t.path === 'b.md')).toHaveLength(2);
    ws.removePaths(['b.md']);
    expect(ws.hasPath('b.md')).toBe(false);
  });
});

describe('find and replace counts', () => {
  const view = (doc: string, from = 0, to = 0) => ({ state: EditorState.create({ doc, selection: { anchor: from, head: to } }) }) as unknown as import('@codemirror/view').EditorView;
  const q = (o: ConstructorParameters<typeof SearchQuery>[0]) => new SearchQuery(o);

  it('plain, case and whole word', () => {
    const v = view('Cat cat concat CAT.');
    expect(countMatches(v, q({ search: 'cat' })).total).toBe(4);
    expect(countMatches(v, q({ search: 'cat', caseSensitive: true })).total).toBe(2);
    expect(countMatches(v, q({ search: 'cat', wholeWord: true })).total).toBe(3);
    expect(countMatches(v, q({ search: 'cat', wholeWord: true, caseSensitive: true })).total).toBe(1);
  });

  it('regular expressions, and an invalid one counts as nothing', () => {
    const v = view('a1 b22 c333 d');
    expect(countMatches(v, q({ search: '\\d+', regexp: true })).total).toBe(3);
    expect(countMatches(v, q({ search: '[a-c]\\d', regexp: true })).total).toBe(3);
    expect(countMatches(v, q({ search: '(', regexp: true })).total).toBe(0);
    expect(countMatches(v, q({ search: '' })).total).toBe(0);
  });

  it('knows which match the selection is on', () => {
    const v = view('ab ab ab', 3, 5);
    expect(countMatches(v, q({ search: 'ab' }))).toMatchObject({ total: 3, current: 2 });
    expect(countMatches(view('ab ab ab', 0, 1), q({ search: 'ab' })).current).toBe(0);
  });
});
