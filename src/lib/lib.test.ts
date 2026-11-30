import { describe, expect, it } from 'vitest';
import { comboOf, conflicts, isUsable } from './hotkeys';
import { fuzzy, rank } from './fuzzy';
import { validateName, kindOf, reparent } from './paths';
import { LinkIndex } from './resolve';
import { applyChange, findFrontmatter, inferType, readProps, removeProp, renameProp, setProp } from './properties';
import { buildTree, canDrop, clickSelect, emptySelection, topLevel, visibleRows, ancestors } from './tree';
import type { Entry } from '../types';

const f = (path: string): Entry => ({ path, dir: false, size: 1, mtime: 0 });
const d = (path: string): Entry => ({ path, dir: true, size: 0, mtime: 0 });

describe('tree', () => {
  const entries = [d('b'), f('b/x.md'), d('a'), f('a/2.md'), f('a/10.md'), f('a/1.md'), f('z.md'), f('A top.md'), d('b/inner'), f('b/inner/deep.md')];
  const root = buildTree(entries);

  it('puts folders first and sorts naturally', () => {
    expect(root.children.map((n) => n.name)).toEqual(['a', 'b', 'A top.md', 'z.md']);
    expect(root.children[0].children.map((n) => n.name)).toEqual(['1.md', '2.md', '10.md']);
    expect(root.children[1].children.map((n) => n.name)).toEqual(['inner', 'x.md']);
  });

  it('shows only the children of expanded folders', () => {
    expect(visibleRows(root, new Set()).map((r) => r.node.path)).toEqual(['a', 'b', 'A top.md', 'z.md']);
    const rows = visibleRows(root, new Set(['b', 'b/inner']));
    expect(rows.map((r) => [r.node.path, r.depth])).toEqual([['a', 0], ['b', 0], ['b/inner', 1], ['b/inner/deep.md', 2], ['b/x.md', 1], ['A top.md', 0], ['z.md', 0]]);
  });

  it('selects with plain, Ctrl and Shift clicks', () => {
    const rows = visibleRows(root, new Set(['a']));
    let s = clickSelect(emptySelection(), rows, 'a/1.md', { ctrl: false, shift: false });
    expect([...s.paths]).toEqual(['a/1.md']);
    s = clickSelect(s, rows, 'z.md', { ctrl: true, shift: false });
    expect([...s.paths].sort()).toEqual(['a/1.md', 'z.md']);
    s = clickSelect(s, rows, 'a/1.md', { ctrl: true, shift: false });
    expect([...s.paths]).toEqual(['z.md']);
    s = clickSelect(clickSelect(emptySelection(), rows, 'a/1.md', { ctrl: false, shift: false }), rows, 'a/10.md', { ctrl: false, shift: true });
    expect([...s.paths]).toEqual(['a/1.md', 'a/2.md', 'a/10.md']);
  });

  it('keeps only top-level paths for move and delete', () => {
    expect(topLevel(['a', 'a/1.md', 'b/x.md', 'ab'])).toEqual(['a', 'b/x.md', 'ab']);
  });

  it('allows only useful drops', () => {
    expect(canDrop(['a/1.md'], '')).toBe(true);
    expect(canDrop(['a/1.md'], 'a')).toBe(false);
    expect(canDrop(['a'], 'a')).toBe(false);
    expect(canDrop(['a'], 'a/sub')).toBe(false);
    expect(canDrop(['a'], 'b')).toBe(true);
    expect(canDrop(['a', 'z.md'], 'a')).toBe(true);
    expect(ancestors('a/b/c.md')).toEqual(['a', 'a/b']);
  });
});

describe('link index', () => {
  const idx = new LinkIndex(['Home.md', 'People/Anna.md', 'Work/Plans/Roadmap.md', 'Work/Roadmap.md', 'Archive/Roadmap.md', 'img/pic.PNG']);
  it('resolves by name, case-insensitively', () => {
    expect(idx.resolve('anna', 'Home.md').path).toBe('People/Anna.md');
    expect(idx.resolve('pic.png', 'Home.md').path).toBe('img/pic.PNG');
    expect(idx.resolve('Nope', 'Home.md').path).toBeNull();
    expect(idx.resolve('', 'Home.md').path).toBe('Home.md');
  });
  it('prefers the closest note when a name is ambiguous', () => {
    const r = idx.resolve('Roadmap', 'Work/Plans/X.md');
    expect(r).toEqual({ path: 'Work/Plans/Roadmap.md', ambiguous: true });
    expect(idx.resolve('Roadmap', 'Work/X.md').path).toBe('Work/Roadmap.md');
    expect(idx.resolve('Roadmap', 'Home.md').path).toBe('Archive/Roadmap.md');
  });
  it('matches paths by their end and relative links', () => {
    expect(idx.resolve('Plans/Roadmap', 'Home.md').path).toBe('Work/Plans/Roadmap.md');
    expect(idx.resolve('../People/Anna', 'Work/Roadmap.md').path).toBe('People/Anna.md');
  });
  it('writes the shortest unambiguous link', () => {
    expect(idx.shortest('People/Anna.md', 'Home.md')).toBe('Anna');
    expect(idx.shortest('Work/Roadmap.md', 'Home.md')).toBe('Work/Roadmap');
  });
});

describe('properties', () => {
  const doc = '---\n# a comment\ntags: [a, b]\nstatus: open\ndone: false\ndue: 2026-12-01\n---\nBody\n';

  it('finds the block and reads typed values', () => {
    const fm = findFrontmatter(doc)!;
    expect(doc.slice(fm.to)).toBe('Body\n');
    const props = readProps(doc)!;
    expect(props.map((p) => [p.key, p.type])).toEqual([['tags', 'tags'], ['status', 'text'], ['done', 'checkbox'], ['due', 'date']]);
    expect(props[0].value).toEqual(['a', 'b']);
    expect(findFrontmatter('no header')).toBeNull();
    expect(readProps('plain')).toEqual([]);
    expect(findFrontmatter('---\n---\nx')).not.toBeNull();
  });

  it('infers types, a remembered type wins', () => {
    expect(inferType('n', 3)).toBe('number');
    expect(inferType('when', '2026-01-01T10:00')).toBe('datetime');
    expect(inferType('x', 'a', { x: 'list' })).toBe('list');
    expect(inferType('Aliases', [])).toBe('aliases');
  });

  it('sets a value and keeps comments and order', () => {
    const out = applyChange(doc, setProp(doc, 'status', 'closed')!);
    expect(out).toContain('# a comment');
    expect(out).toContain('status: closed');
    expect(out.indexOf('tags')).toBeLessThan(out.indexOf('status'));
    expect(out.endsWith('---\nBody\n')).toBe(true);
  });

  it('adds a header to a note that has none, and a property to one that has', () => {
    expect(applyChange('Text', setProp('Text', 'k', 'v')!)).toBe('---\nk: v\n---\nText');
    const out = applyChange(doc, setProp(doc, 'rating', 4)!);
    expect(out).toContain('rating: 4');
    const list = applyChange('x', setProp('x', 'tags', ['one', 'two'])!);
    expect(list).toContain('tags: [ one, two ]');
  });

  it('removes and renames', () => {
    const removed = applyChange(doc, removeProp(doc, 'done')!);
    expect(removed).not.toContain('done');
    const renamed = applyChange(doc, renameProp(doc, 'status', 'state')!);
    expect(renamed).toContain('state: open');
    expect(renameProp(doc, 'status', 'tags')).toBeNull();
    // Removing the last property removes the header.
    const one = '---\na: 1\n---\nB';
    expect(applyChange(one, removeProp(one, 'a')!)).toBe('B');
  });

  it('refuses a broken header instead of rewriting it', () => {
    const broken = '---\na: [unclosed\n---\nB';
    expect(readProps(broken)).toBeNull();
    expect(setProp(broken, 'x', 1)).toBeNull();
  });

  it('keeps CRLF line endings', () => {
    const crlf = '---\r\na: 1\r\n---\r\nB';
    const out = applyChange(crlf, setProp(crlf, 'b', 2)!);
    expect(out).toBe('---\r\na: 1\r\nb: 2\r\n---\r\nB');
  });
});

describe('hotkeys', () => {
  const ev = (key: string, o: Partial<{ code: string; ctrlKey: boolean; shiftKey: boolean; altKey: boolean }> = {}) => ({ key, code: o.code, ctrlKey: !!o.ctrlKey, shiftKey: !!o.shiftKey, altKey: !!o.altKey, metaKey: false });
  it('names combos', () => {
    expect(comboOf(ev('f', { ctrlKey: true, shiftKey: true, code: 'KeyF' }))).toBe('Ctrl+Shift+F');
    expect(comboOf(ev('ArrowLeft', { ctrlKey: true, altKey: true }))).toBe('Ctrl+Alt+Left');
    expect(comboOf(ev('Control', { ctrlKey: true }))).toBeNull();
    expect(comboOf(ev('å', { altKey: true, ctrlKey: true, code: 'KeyA' }))).toBe('Ctrl+Alt+A');
    expect(comboOf(ev(',', { ctrlKey: true, code: 'Comma' }))).toBe('Ctrl+,');
    expect(comboOf(ev('F2'))).toBe('F2');
  });
  it('knows what can be bound and finds conflicts', () => {
    expect(isUsable('F2')).toBe(true);
    expect(isUsable('A')).toBe(false);
    expect(isUsable('Ctrl+A')).toBe(true);
    expect(conflicts('Ctrl+O', 'x', [{ id: 'a', keys: ['Ctrl+O'] }, { id: 'x', keys: ['Ctrl+O'] }, { id: 'b', keys: [] }])).toEqual(['a']);
  });
});

describe('names, kinds and fuzzy search', () => {
  it('validates names like the Rust side', () => {
    expect(validateName('Note.md')).toBeNull();
    expect(validateName('Заметка')).toBeNull();
    for (const bad of ['', 'a/b', 'a:b', 'a?', 'con', 'x.', 'a\tb']) expect(validateName(bad), bad).not.toBeNull();
  });
  it('classifies files', () => {
    expect(kindOf('a.md')).toBe('note');
    expect(kindOf('a.PNG')).toBe('image');
    expect(kindOf('a.pdf')).toBe('pdf');
    expect(kindOf('a.rs')).toBe('code');
    expect(kindOf('a.bin')).toBe('other');
    expect(reparent('a/b/c.md', 'a/b', 'x')).toBe('x/c.md');
    expect(reparent('a/bc.md', 'a/b', 'x')).toBe('a/bc.md');
  });
  it('ranks substrings and subsequences', () => {
    expect(fuzzy('xyz', 'abc')).toBeNull();
    const items = ['Projects/Notora roadmap.md', 'Notes/Notora.md', 'Random.md'];
    expect(rank('notora', items, (s) => s).map((r) => r.item)[0]).toBe('Notes/Notora.md');
    expect(rank('nrm', items, (s) => s).map((r) => r.item)).toContain('Projects/Notora roadmap.md');
    expect(rank('', items, (s) => s)).toHaveLength(3);
  });
});
