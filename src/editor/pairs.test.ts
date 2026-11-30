import { EditorSelection, EditorState } from '@codemirror/state';
import { EditorView, runScopeHandlers } from '@codemirror/view';
import { describe, expect, it } from 'vitest';
import { markdownSupport } from './markdown';
import { pairExtensions, type PairOptions } from './pairs';

// jsdom has no layout: give CodeMirror's measuring the empty answers it asks for.
const proto = Range.prototype as unknown as Record<string, unknown>;
proto.getClientRects = () => [];
proto.getBoundingClientRect = () => ({ left: 0, right: 0, top: 0, bottom: 0, width: 0, height: 0 });

function make(doc = '', o: PairOptions = { brackets: true, markdown: true }, sel?: [number, number]) {
  const state = EditorState.create({
    doc,
    selection: sel ? EditorSelection.range(sel[0], sel[1]) : EditorSelection.cursor(doc.length),
    extensions: [markdownSupport(), pairExtensions(o)],
  });
  return new EditorView({ state, parent: document.body });
}

/** Types characters the way the browser reports them: input handlers first, then a plain insert. */
function type(view: EditorView, text: string) {
  for (const ch of text) {
    const { from, to } = view.state.selection.main;
    const handled = view.state.facet(EditorView.inputHandler).some((h) => h(view, from, to, ch, () => view.state.update({ changes: { from, to, insert: ch } })));
    if (!handled) view.dispatch({ changes: { from, to, insert: ch }, selection: { anchor: from + ch.length }, userEvent: 'input.type' });
  }
}

const backspace = (view: EditorView) => runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'Backspace' }), 'editor');
const text = (v: EditorView) => v.state.doc.toString();
const head = (v: EditorView) => v.state.selection.main.head;

describe('auto-pairing brackets', () => {
  it('closes ( [ { and " and steps over the closing character', () => {
    for (const [open, close] of [['(', ')'], ['[', ']'], ['{', '}'], ['"', '"']]) {
      const v = make('');
      type(v, open);
      expect(text(v), open).toBe(open + close);
      expect(head(v)).toBe(1);
      type(v, 'x' + close);
      expect(text(v), open).toBe(open + 'x' + close);
      expect(head(v)).toBe(3);
    }
  });

  it('typing [[ gives [[]]', () => {
    const v = make('');
    type(v, '[[');
    expect(text(v)).toBe('[[]]');
    expect(head(v)).toBe(2);
    type(v, 'Note]]');
    expect(text(v)).toBe('[[Note]]');
    expect(head(v)).toBe(8);
  });

  it('Backspace right after an opener removes the empty pair', () => {
    const v = make('');
    type(v, '(');
    expect(backspace(v)).toBe(true);
    expect(text(v)).toBe('');
    type(v, '[[');
    backspace(v);
    expect(text(v)).toBe('');
  });

  it('wraps a selection', () => {
    const v = make('xaby', { brackets: true, markdown: true }, [1, 3]);
    type(v, '(');
    expect(text(v)).toBe('x(ab)y');
    const w = make('xaby', { brackets: true, markdown: true }, [1, 3]);
    type(w, '"');
    expect(text(w)).toBe('x"ab"y');
  });

  it('does nothing when the setting is off', () => {
    const v = make('', { brackets: false, markdown: true });
    type(v, '([{"');
    expect(text(v)).toBe('([{"');
  });
});

describe('auto-pairing Markdown syntax', () => {
  it('pairs the backtick and $', () => {
    const v = make('');
    type(v, '`code`');
    expect(text(v)).toBe('`code`');
    const w = make('');
    type(w, '$');
    expect(text(w)).toBe('$$');
    expect(head(w)).toBe(1);
  });

  it('turns ** == ~~ into a pair, and typing the closing marks steps over them', () => {
    for (const m of ['*', '=', '~']) {
      const v = make('');
      type(v, m + m);
      expect(text(v), m).toBe(m.repeat(4));
      expect(head(v)).toBe(2);
      type(v, 'bold' + m + m);
      expect(text(v), m).toBe(m.repeat(2) + 'bold' + m.repeat(2));
      expect(head(v)).toBe(8);
    }
  });

  it('a single * or = is left alone', () => {
    const v = make('');
    type(v, '*');
    expect(text(v)).toBe('*');
    const w = make('a');
    type(w, '=');
    expect(text(w)).toBe('a=');
  });

  it('Backspace inside an empty ** pair removes it', () => {
    const v = make('');
    type(v, '**');
    expect(backspace(v)).toBe(true);
    expect(text(v)).toBe('');
  });

  it('wraps a selection, once per press', () => {
    const v = make('a word b', { brackets: true, markdown: true }, [2, 6]);
    type(v, '*');
    expect(text(v)).toBe('a *word* b');
    expect([v.state.selection.main.from, v.state.selection.main.to]).toEqual([3, 7]);
    type(v, '*');
    expect(text(v)).toBe('a **word** b');
    const w = make('a word b', { brackets: true, markdown: true }, [2, 6]);
    type(w, '=');
    type(w, '=');
    expect(text(w)).toBe('a ==word== b');
    const c = make('a word b', { brackets: true, markdown: true }, [2, 6]);
    type(c, '`');
    expect(text(c)).toBe('a `word` b');
  });

  it('does nothing when the setting is off', () => {
    const v = make('', { brackets: true, markdown: false });
    type(v, '**`$');
    expect(text(v)).toBe('**`$');
    const w = make('', { brackets: false, markdown: false });
    type(w, '([**');
    expect(text(w)).toBe('([**');
  });
});
