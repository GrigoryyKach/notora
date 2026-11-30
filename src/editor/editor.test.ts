import { ensureSyntaxTree, syntaxTree } from '@codemirror/language';
import { EditorSelection, EditorState } from '@codemirror/state';
import type { Decoration, DecorationSet } from '@codemirror/view';
import { describe, expect, it } from 'vitest';
import { defaultEnv, parseWiki, previewEnv } from './env';
import { activeLines, calloutToggles, computeBlocks, computeInline, livePreview, parseCallout, previewOn } from './livePreview';
import { markdownSupport } from './markdown';
import { toggleCalloutFold } from './widgets';
import { parseTable, splitRow } from './inlineRender';

function stateOf(doc: string, head = 0, reading = false, on = true): EditorState {
  const s = EditorState.create({
    doc,
    selection: EditorSelection.cursor(head),
    extensions: [markdownSupport(), livePreview(), previewOn.of(on), previewEnv.of({ ...defaultEnv, reading, isResolved: (t) => t !== 'Missing' })],
  });
  ensureSyntaxTree(s, s.doc.length, 5000);
  return s;
}

interface Item {
  from: number;
  to: number;
  kind: 'hide' | 'widget' | 'mark' | 'line';
  cls?: string;
  text: string;
}

function items(set: DecorationSet, s: EditorState): Item[] {
  const out: Item[] = [];
  set.between(0, s.doc.length, (from, to, v: Decoration) => {
    const spec = v.spec as { widget?: unknown; class?: string; block?: boolean };
    const kind = spec.widget ? 'widget' : (v as unknown as { point?: boolean }).point ? 'hide' : from === to ? 'line' : 'mark';
    out.push({ from, to, kind: spec.class ? (from === to ? 'line' : 'mark') : kind, cls: spec.class, text: s.sliceDoc(from, to) });
  });
  return out;
}

const hidden = (it: Item[]) => it.filter((i) => i.kind === 'hide').map((i) => i.text);

describe('Obsidian syntax is parsed', () => {
  it('finds wiki links, embeds, highlights, comments, tags, math and footnotes', () => {
    const doc = 'A [[Note|alias]] and ![[pic.png|200]] ==hot== %%hidden%% #tag/sub $x^2$ [^1]\n\n$$\na+b\n$$\n';
    const s = stateOf(doc);
    const names = new Set<string>();
    syntaxTree(s).iterate({ enter: (n) => void names.add(n.name) });
    for (const n of ['Wikilink', 'Embed', 'Highlight', 'Comment', 'Tag', 'MathInline', 'FootnoteRef', 'MathBlock']) expect(names.has(n), n).toBe(true);
  });

  it('does not treat prices, URL fragments or numbers as math or tags', () => {
    const s = stateOf('It costs $5 and $6, see #123 and http://x.y/#frag.\n');
    const names = new Set<string>();
    syntaxTree(s).iterate({ enter: (n) => void names.add(n.name) });
    expect(names.has('MathInline')).toBe(false);
    expect(names.has('Tag')).toBe(false);
  });

  it('recognises the frontmatter block only at the start', () => {
    const a = stateOf('---\ntags: [a]\n---\n# T\n');
    const b = stateOf('# T\n\n---\ntags: [a]\n---\n');
    const has = (s: EditorState) => {
      let f = false;
      syntaxTree(s).iterate({ enter: (n) => void (f ||= n.name === 'Frontmatter') });
      return f;
    };
    expect(has(a)).toBe(true);
    expect(has(b)).toBe(false);
  });

  it('splits wiki link text', () => {
    expect(parseWiki('[[Folder/Note#Part|shown]]')).toMatchObject({ target: 'Folder/Note', anchor: 'Part', alias: 'shown' });
    expect(parseWiki('![[pic.png|300]]')).toMatchObject({ target: 'pic.png', alias: '300', anchor: null });
    expect(parseWiki('[[Note#^blk]]')).toMatchObject({ target: 'Note', anchor: '^blk' });
  });
});

describe('live preview hides syntax off the cursor line and shows it on the cursor line', () => {
  const doc = '# Title\n\nSome **bold** text with [[Note|alias]] and `code`\n\n- item\n';
  const line3 = doc.indexOf('Some');

  it('hides marks on other lines', () => {
    const s = stateOf(doc, 0);
    const it = items(computeInline(s, [{ from: 0, to: s.doc.length }]), s);
    // The cursor is on the heading line: its `#` stays, the marks of line 3 are hidden.
    expect(hidden(it)).not.toContain('# ');
    expect(hidden(it)).toContain('**');
    expect(hidden(it).filter((h) => h === '**')).toHaveLength(2);
    expect(hidden(it)).toContain('[[Note|');
    expect(hidden(it)).toContain(']]');
    expect(hidden(it)).toContain('`');
  });

  it('shows them again when the cursor is on that line', () => {
    const s = stateOf(doc, line3 + 3);
    const it = items(computeInline(s, [{ from: 0, to: s.doc.length }]), s);
    expect(hidden(it)).not.toContain('**');
    expect(hidden(it)).not.toContain(']]');
    expect(hidden(it)).not.toContain('`');
    // The heading line is now off the cursor line: its marks go.
    expect(hidden(it)).toContain('# ');
  });

  it('a selection across lines reveals all of them', () => {
    const s = EditorState.create({
      doc,
      selection: EditorSelection.range(0, line3 + 5),
      extensions: [markdownSupport(), livePreview(), previewOn.of(true), previewEnv.of(defaultEnv)],
    });
    ensureSyntaxTree(s, s.doc.length, 5000);
    expect([...activeLines(s, false)]).toEqual([1, 2, 3]);
    expect(hidden(items(computeInline(s, [{ from: 0, to: s.doc.length }]), s))).not.toContain('**');
  });

  it('reading mode renders everything, whatever the selection', () => {
    const s = stateOf(doc, line3 + 3, true);
    expect(activeLines(s, true).size).toBe(0);
    const it = items(computeInline(s, [{ from: 0, to: s.doc.length }]), s);
    expect(hidden(it)).toContain('**');
    expect(hidden(it)).toContain('# ');
  });

  it('styles resolved and unresolved links differently', () => {
    const t = '[[Note]] and [[Missing]]\n\nx';
    const s = stateOf(t, t.length);
    const it = items(computeInline(s, [{ from: 0, to: s.doc.length }]), s);
    const marks = it.filter((i) => i.cls?.includes('cm-wikilink'));
    expect(marks.map((m) => [m.text, m.cls!.includes('unresolved')])).toEqual([['Note', false], ['Missing', true]]);
  });

  it('gives headings, highlights, tags and task checkboxes their own decorations', () => {
    const s = stateOf('## H2\n\n==hl== #t\n\n- [ ] open\n- [x] done\n', 40);
    const it = items(computeInline(s, [{ from: 0, to: s.doc.length }]), s);
    expect(it.some((i) => i.cls?.includes('cm-h2'))).toBe(true);
    expect(it.some((i) => i.cls === 'cm-hl' && i.text === '==hl==')).toBe(true);
    expect(it.some((i) => i.cls === 'cm-tag')).toBe(true);
    expect(it.filter((i) => i.kind === 'widget' && i.text.startsWith('[')).map((i) => i.text)).toEqual(['[ ]', '[x]']);
    expect(it.some((i) => i.cls?.includes('cm-task-done'))).toBe(true);
  });

  it('is off in source mode', () => {
    const s = stateOf(doc, 0, false, false);
    expect(computeBlocks(s).size).toBe(0);
  });
});

describe('callouts', () => {
  const doc = 'Intro\n\n> [!warning] Careful\n> Body text\n\n> [!note]- Folded\n> hidden body\n> more\n\nEnd\n';

  it('parses the first line of a callout', () => {
    expect(parseCallout('> [!tip]+ A title')).toMatchObject({ type: 'tip', marker: '+', title: 'A title' });
    expect(parseCallout('> [!note]')).toMatchObject({ type: 'note', marker: '', title: '' });
    expect(parseCallout('> just a quote')).toBeNull();
  });

  it('styles every line of a callout and replaces the title line off the cursor', () => {
    const s = stateOf(doc, 0);
    const it = items(computeInline(s, [{ from: 0, to: s.doc.length }]), s);
    expect(it.filter((i) => i.cls?.includes('cm-callout-warning')).length).toBe(2);
    expect(it.some((i) => i.kind === 'widget' && i.text.startsWith('> [!warning]'))).toBe(true);
    // The cursor on the title line shows the Markdown.
    const s2 = stateOf(doc, doc.indexOf('> [!warning]') + 4);
    const it2 = items(computeInline(s2, [{ from: 0, to: s2.doc.length }]), s2);
    expect(it2.some((i) => i.kind === 'widget' && i.text.startsWith('> [!warning]'))).toBe(false);
  });

  it('folds callouts marked `-` and unfolds them with the toggle', () => {
    const s = stateOf(doc, 0);
    const blocks = items(computeBlocks(s), s);
    expect(blocks).toHaveLength(1);
    expect(blocks[0].text).toBe('> hidden body\n> more');
    const s2 = s.update({ effects: toggleCalloutFold.of(doc.indexOf('> [!note]-')) }).state;
    expect(items(computeBlocks(s2), s2)).toHaveLength(0);
    expect(s2.field(calloutToggles).size).toBe(1);
  });
});

describe('block widgets', () => {
  const doc = '---\ntags: [a]\n---\n# T\n\n| a | b |\n| - | - |\n| 1 | 2 |\n\n$$\nx^2\n$$\n\n![[Other note]]\n\nend\n';

  it('hides the frontmatter and renders tables, math and embedded notes away from the cursor', () => {
    const s = stateOf(doc, doc.indexOf('end'));
    const blocks = items(computeBlocks(s), s);
    expect(blocks.map((b) => b.text.split('\n')[0])).toEqual(['---', '| a | b |', '$$', '![[Other note]]']);
  });

  it('shows the Markdown of the block the cursor is in', () => {
    const s = stateOf(doc, doc.indexOf('| 1 |'));
    const blocks = items(computeBlocks(s), s);
    expect(blocks.some((b) => b.text.startsWith('| a'))).toBe(false);
    expect(blocks.some((b) => b.text.startsWith('---'))).toBe(true);
    const s2 = stateOf(doc, doc.indexOf('x^2'));
    expect(items(computeBlocks(s2), s2).some((b) => b.text.startsWith('$$'))).toBe(false);
  });

  it('reading mode renders every block', () => {
    const s = stateOf(doc, doc.indexOf('| 1 |'), true);
    expect(items(computeBlocks(s), s)).toHaveLength(4);
  });
});

describe('tables', () => {
  it('splits rows on unescaped pipes outside code', () => {
    expect(splitRow('| a | b \\| c | `x|y` |')).toEqual(['a', 'b | c', '`x|y`']);
  });
  it('reads alignment and rows', () => {
    const t = parseTable('| a | b | c |\n|:-|:-:|-:|\n| 1 | 2 | 3 |\n| 4 |')!;
    expect(t.align).toEqual(['left', 'center', 'right']);
    expect(t.rows).toEqual([['1', '2', '3'], ['4']]);
    expect(parseTable('| a |\n| not a delimiter |')).toBeNull();
  });
});
