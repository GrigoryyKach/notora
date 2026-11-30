import { ensureSyntaxTree } from '@codemirror/language';
import { EditorSelection, EditorState } from '@codemirror/state';
import type { Decoration, DecorationSet } from '@codemirror/view';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const store: Record<string, string> = {};
vi.mock('@tauri-apps/api/core', () => ({
  invoke: vi.fn(async (cmd: string, args: { name?: string; text?: string }) => {
    if (cmd === 'vault_state_read') return store[args.name!] ?? null;
    if (cmd === 'vault_state_write') {
      store[args.name!] = args.text!;
      return undefined;
    }
    return undefined;
  }),
}));
vi.mock('@tauri-apps/api/event', () => ({ listen: vi.fn(async () => () => undefined) }));

import { editCell, parseTyped } from './lib/baseEdit';
import { START_PATH, kindOf } from './lib/paths';
import { windowRange } from './lib/virtual';
import { defaultEnv, previewEnv } from './editor/env';
import { computeBlocks, computeInline, livePreview, previewOn } from './editor/livePreview';
import { markdownSupport } from './editor/markdown';
import { renderQuery, type RenderEnv } from './editor/queryRender';
import { cleanLayout, defaultLayout, startPage, WIDGET_TYPES } from './state/startpage.svelte';
import { countWords, writing } from './state/stats.svelte';
import { TabsStore } from './state/tabs.svelte';
import type { QueryOut, QVal } from './types';

const renderEnv = (calls: { link: string[]; task: [string, number][] } = { link: [], task: [] }): RenderEnv => ({
  openLink: (p) => calls.link.push(p),
  toggleTask: (p, l) => calls.task.push([p, l]),
  text: { empty: 'No results', results: (n, ms) => `${n} results in ${ms} ms`, error: 'Query error', where: (l, c) => `Line ${l}, column ${c}`, task: 'Task' },
});

const link = (name: string, exists = true): QVal => ({ t: 'link', path: `${name}.md`, name, exists });
const out = (o: Partial<QueryOut>): QueryOut => ({ kind: 'table', headers: [], rows: [], groups: null, total: 0, ms: 3, error: null, touched: [], touchedAll: false, ...o });

describe('query results are drawn as DOM', () => {
  it('draws a table with links, dates, lists and empty cells', () => {
    const calls = { link: [] as string[], task: [] as [string, number][] };
    const el = renderQuery(out({ headers: ['File', 'due', 'tags', 'n'], rows: [[link('Alpha'), { t: 'date', v: '2026-12-01' }, ['a', 'b'], null]], total: 1 }), 'TABLE due', renderEnv(calls));
    expect([...el.querySelectorAll('th')].map((t) => t.textContent)).toEqual(['File', 'due', 'tags', 'n']);
    const cells = [...el.querySelectorAll('td')];
    expect(cells[0].textContent).toBe('Alpha');
    expect(cells[1].querySelector('time')?.getAttribute('datetime')).toBe('2026-12-01');
    expect(cells[2].textContent).toBe('a, b');
    expect(cells[3].querySelector('.dv-null')).not.toBeNull();
    expect(el.querySelector('.dv-foot')?.textContent).toBe('1 results in 3 ms');
    (cells[0].querySelector('a') as HTMLElement).click();
    expect(calls.link).toEqual(['Alpha.md']);
  });

  it('marks links to notes that do not exist', () => {
    const el = renderQuery(out({ kind: 'list', rows: [[link('Ghost', false)]], total: 1 }), 'LIST', renderEnv());
    expect(el.querySelector('.cm-wikilink-unresolved')?.textContent).toBe('Ghost');
  });

  it('draws tasks grouped by note, and a click on a checkbox asks to toggle that line', () => {
    const calls = { link: [] as string[], task: [] as [string, number][] };
    const task = (path: string, line: number, text: string, done: boolean): QVal => ({ t: 'task', path, line, text, status: done ? 'x' : ' ', completed: done });
    const el = renderQuery(out({ kind: 'task', rows: [[task('A.md', 3, 'one', false)], [task('A.md', 4, 'two', true)], [task('B.md', 1, 'three', false)]], total: 3 }), 'TASK', renderEnv(calls));
    expect(el.querySelectorAll('.dv-task-group')).toHaveLength(2);
    const boxes = [...el.querySelectorAll<HTMLInputElement>('input[type=checkbox]')];
    expect(boxes.map((b) => b.checked)).toEqual([false, true, false]);
    expect(el.querySelectorAll('.dv-task.done')).toHaveLength(1);
    boxes[2].click();
    expect(calls.task).toEqual([['B.md', 1]]);
  });

  it('draws a calendar with the days that have notes', () => {
    const el = renderQuery(out({ kind: 'calendar', rows: [[{ t: 'date', v: '2026-01-05' }, link('Mon')], [{ t: 'date', v: '2026-01-07' }, link('Wed')]], total: 2 }), 'CALENDAR file.day', renderEnv());
    expect(el.querySelectorAll('.dv-cal-day')).toHaveLength(31);
    expect([...el.querySelectorAll('.dv-cal-day.has')].map((d) => d.textContent)).toEqual(['5', '7']);
  });

  it('draws a parse error with its position and a caret under the mistake, and an empty result politely', () => {
    const src = 'TABLE a\nFROM "x\nWHERE 1';
    const el = renderQuery(out({ kind: 'error', error: { message: 'the string is not closed', pos: 13, line: 2, col: 6 } }), src, renderEnv());
    expect(el.classList.contains('dv-error')).toBe(true);
    expect(el.querySelector('.dv-error-msg')?.textContent).toBe('the string is not closed');
    expect(el.querySelector('.dv-error-pos')?.textContent).toBe('Line 2, column 6');
    expect(el.querySelector('.dv-frame-line')?.textContent).toBe('FROM "x');
    expect(el.querySelector('.dv-frame-caret')?.textContent).toBe('     ^');
    expect(renderQuery(out({ kind: 'table' }), 'TABLE', renderEnv()).textContent).toBe('No results');
  });

  it('never turns note text into markup', () => {
    const el = renderQuery(out({ headers: ['x'], rows: [['<img src=x onerror=alert(1)>']], total: 1 }), 'TABLE x', renderEnv());
    expect(el.querySelector('img')).toBeNull();
    expect(el.querySelector('td')?.textContent).toBe('<img src=x onerror=alert(1)>');
  });
});

describe('dataview blocks in the editor', () => {
  const doc = 'Intro\n\n```dataview\nTABLE age\nFROM #person\n```\n\nText with `= this.file.name` inline and `plain code`.\n';
  const mk = (head: number, reading = false) => {
    const s = EditorState.create({ doc, selection: EditorSelection.cursor(head), extensions: [markdownSupport(), livePreview(), previewOn.of(true), previewEnv.of({ ...defaultEnv, reading })] });
    ensureSyntaxTree(s, s.doc.length, 5000);
    return s;
  };
  const list = (set: DecorationSet, s: EditorState) => {
    const out: { text: string; widget: boolean }[] = [];
    set.between(0, s.doc.length, (from, to, v: Decoration) => void out.push({ text: s.sliceDoc(from, to), widget: !!(v.spec as { widget?: unknown }).widget }));
    return out;
  };

  it('replaces the block by its result, and shows the source while the cursor is inside', () => {
    const away = mk(0);
    expect(list(computeBlocks(away), away).filter((b) => b.widget).map((b) => b.text)).toEqual(['```dataview\nTABLE age\nFROM #person\n```']);
    const inside = mk(doc.indexOf('FROM'));
    expect(list(computeBlocks(inside), inside).filter((b) => b.text.startsWith('```dataview'))).toHaveLength(0);
    const reading = mk(doc.indexOf('FROM'), true);
    expect(list(computeBlocks(reading), reading).filter((b) => b.text.startsWith('```dataview'))).toHaveLength(1);
  });

  it('turns an inline `= expr` into a result but leaves ordinary inline code alone', () => {
    const s = mk(0);
    const items = list(computeInline(s, [{ from: 0, to: s.doc.length }]), s);
    expect(items.filter((i) => i.widget).map((i) => i.text)).toEqual(['`= this.file.name`']);
    const onLine = mk(doc.indexOf('= this'));
    expect(list(computeInline(onLine, [{ from: 0, to: onLine.doc.length }]), onLine).filter((i) => i.widget)).toHaveLength(0);
  });
});

describe('virtual scrolling', () => {
  it('draws only the rows in view, plus a margin, and keeps the total height', () => {
    const w = windowRange(3400, 600, 34, 10_000, 5);
    expect(w.start).toBe(95);
    expect(w.end).toBe(100 + 19 + 5);
    expect(w.padTop).toBe(95 * 34);
    expect(w.padTop + (w.end - w.start) * 34 + w.padBottom).toBe(10_000 * 34);
    expect(w.end - w.start).toBeLessThan(40);
  });
  it('handles the ends and empty lists', () => {
    expect(windowRange(0, 600, 34, 10_000, 5).start).toBe(0);
    const last = windowRange(1_000_000, 600, 34, 100, 5);
    expect(last.end).toBe(100);
    expect(last.padBottom).toBe(0);
    expect(windowRange(0, 600, 34, 0)).toEqual({ start: 0, end: 0, padTop: 0, padBottom: 0 });
  });
});

describe('writing a base cell into the frontmatter', () => {
  const note = '---\n# keep this comment\ntags: [a, b]\nstatus: open\npriority: 2\ndone: false\n---\nBody text\n';
  it('changes only that key and keeps comments, order and the body', () => {
    const next = editCell(note, 'status', 'closed', 'open')!;
    expect(next).toContain('# keep this comment');
    expect(next).toContain('status: closed');
    expect(next).toContain('tags: [a, b]');
    expect(next).toContain('priority: 2');
    expect(next.endsWith('---\nBody text\n')).toBe(true);
    expect(next.indexOf('tags')).toBeLessThan(next.indexOf('status'));
    expect(next.split('\n').filter((l) => !l.startsWith('status')).join('\n')).toBe(note.split('\n').filter((l) => !l.startsWith('status')).join('\n'));
  });
  it('keeps the type of the old value', () => {
    expect(editCell(note, 'priority', parseTyped('5', 2), 2)).toContain('priority: 5');
    expect(editCell(note, 'done', true, false)).toContain('done: true');
    expect(editCell(note, 'tags', parseTyped('x, y ,z', ['a']), ['a'])).toContain('tags: [x, y, z]');
    expect(parseTyped('abc', 2)).toBe('abc');
  });
  it('adds a property the note does not have yet, and refuses a broken header', () => {
    expect(editCell('Just text', 'status', 'new', null)).toBe('---\nstatus: new\n---\nJust text');
    expect(editCell('---\na: [oops\n---\nB', 'status', 'x', null)).toBeNull();
  });
});

describe('the start page layout', () => {
  beforeEach(() => {
    for (const k of Object.keys(store)) delete store[k];
  });

  it('starts with every widget once, and a stored layout is cleaned', () => {
    expect(defaultLayout().widgets.map((w) => w.type)).toEqual(WIDGET_TYPES);
    const c = cleanLayout({ widgets: [{ type: 'tags', size: 2 }, { type: 'nope', size: 1 }, { type: 'tags', size: 3 }, { type: 'recent', size: 9 }] });
    expect(c.widgets).toEqual([{ id: 'tags', type: 'tags', size: 2 }, { id: 'recent', type: 'recent', size: 1 }]);
    expect(cleanLayout(null).widgets).toHaveLength(WIDGET_TYPES.length);
    expect(cleanLayout('garbage').widgets).toHaveLength(WIDGET_TYPES.length);
  });

  it('saves changes to .notora/startpage.json and loads them again', async () => {
    await startPage.load();
    startPage.remove('orphans');
    startPage.setSize('recent', 2);
    startPage.move('tags', 0);
    startPage.add('orphans');
    await new Promise((r) => setTimeout(r, 20));
    const saved = JSON.parse(store['startpage.json']);
    expect(saved.widgets[0].type).toBe('tags');
    expect(saved.widgets.at(-1).type).toBe('orphans');
    expect(saved.widgets.find((w: { type: string }) => w.type === 'recent').size).toBe(2);
    startPage.layout = defaultLayout();
    await startPage.load();
    expect(startPage.layout.widgets.map((w) => w.type)).toEqual(saved.widgets.map((w: { type: string }) => w.type));
    expect(startPage.layout.widgets.find((w) => w.type === 'recent')?.size).toBe(2);
    startPage.reset();
    expect(startPage.layout.widgets.map((w) => w.type)).toEqual(WIDGET_TYPES);
  });
});

describe('words written per day', () => {
  beforeEach(async () => {
    for (const k of Object.keys(store)) delete store[k];
    await writing.load();
  });

  it('counts the words of the body, not of the frontmatter', () => {
    expect(countWords('---\ntags: [a b c]\n---\none two\nthree')).toBe(3);
    expect(countWords('')).toBe(0);
  });

  it('adds only the words that were not there when the note was opened or last saved', () => {
    writing.baseline('a.md', 'one two three');
    writing.record('a.md', 'one two three four five', '2026-11-30');
    expect(writing.data.days['2026-11-30']).toBe(2);
    writing.record('a.md', 'one two three four five six', '2026-11-30');
    expect(writing.data.days['2026-11-30']).toBe(3);
    // Deleting words does not subtract, and the next addition counts from the lower mark.
    writing.record('a.md', 'one', '2026-11-30');
    writing.record('a.md', 'one two', '2026-11-30');
    expect(writing.data.days['2026-11-30']).toBe(4);
    writing.record('a.md', 'one two three', '2026-12-01');
    expect(writing.data.days['2026-12-01']).toBe(1);
    expect(writing.total()).toBe(5);
  });

  it('keeps the count of a renamed note, and writes the days (not the per-note counts) to the vault', async () => {
    writing.baseline('a.md', 'x y');
    writing.rename('a.md', 'b.md');
    writing.record('b.md', 'x y z', '2026-11-30');
    expect(writing.data.days['2026-11-30']).toBe(1);
    await writing.saveNow();
    expect(JSON.parse(store['stats.json'])).toEqual({ days: { '2026-11-30': 1 } });
  });
});

describe('start page and base tabs', () => {
  it('opens the start page as a tab of its own kind, next to notes', () => {
    expect(kindOf(START_PATH)).toBe('start');
    expect(kindOf('Projects/Tasks.base')).toBe('base');
    const s = new TabsStore();
    s.open('a.md');
    s.open(START_PATH, { newTab: true });
    expect(s.tabs.map((t) => t.kind)).toEqual(['note', 'start']);
    s.open(START_PATH, { newTab: true });
    expect(s.tabs).toHaveLength(2);
  });
});
