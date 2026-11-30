// Auto-closing pairs, as in Obsidian.
//
// "Brackets": `(`, `[`, `{` and `"` insert their closing partner; typing `[[` gives `[[]]` and opens the link
// suggestions. "Markdown syntax": the backtick and `$` pair too, and `**`, `==` and `~~` insert a closing pair.
// In both groups typing the closing character steps over it, Backspace right after an opener removes the
// empty pair, and with a selection a pair character wraps the selection.

import { closeBrackets, closeBracketsKeymap, startCompletion } from '@codemirror/autocomplete';
import { EditorSelection, EditorState, Prec, type Extension } from '@codemirror/state';
import { EditorView, keymap } from '@codemirror/view';

export interface PairOptions {
  brackets: boolean;
  markdown: boolean;
}

/** `*`, `=` and `~` come in doubled pairs (`**`, `==`, `~~`) and wrap a selection with one character per press. */
const DOUBLE = new Set(['*', '=', '~']);

export function markdownPairHandler(view: EditorView, from: number, to: number, text: string): boolean {
  if (text.length !== 1 || !DOUBLE.has(text)) return false;
  const state = view.state;
  const sel = state.selection.main;
  const c = text;
  if (!sel.empty && sel.from === from && sel.to === to) {
    view.dispatch({
      changes: [{ from: sel.from, insert: c }, { from: sel.to, insert: c }],
      selection: EditorSelection.range(sel.from + 1, sel.to + 1),
      userEvent: 'input.type',
    });
    return true;
  }
  if (from !== to) return false;
  const before = from > 0 ? state.sliceDoc(from - 1, from) : '';
  const after = state.sliceDoc(to, to + 1);
  // Typing the closing marks of a pair that is already there steps over them.
  if (after === c && (state.sliceDoc(to, to + 2) === c + c || before === c)) {
    view.dispatch({ selection: EditorSelection.cursor(to + 1), userEvent: 'input.type' });
    return true;
  }
  // The second mark of an opening pair: `*|` becomes `**|**`.
  if (before === c && after !== c) {
    view.dispatch({
      changes: { from: from - 1, to, insert: c + c + c + c },
      selection: EditorSelection.cursor(from + 1),
      userEvent: 'input.type',
    });
    return true;
  }
  return false;
}

/** Backspace between the halves of an empty `**|**`, `==|==`, `~~|~~` or `[[|]]` removes all of it. */
export function deleteEmptyPair(view: EditorView): boolean {
  const s = view.state.selection.main;
  if (!s.empty) return false;
  const h = s.head;
  const b2 = h >= 2 ? view.state.sliceDoc(h - 2, h) : '';
  const a2 = view.state.sliceDoc(h, h + 2);
  const doubled = (b2 === '**' || b2 === '==' || b2 === '~~') && a2 === b2;
  if (doubled || (b2 === '[[' && a2 === ']]')) {
    view.dispatch({ changes: { from: h - 2, to: h + 2 }, userEvent: 'delete.backward' });
    return true;
  }
  return false;
}

/** Opens the link suggestions right after `[[` is typed. */
const openSuggestions = EditorView.updateListener.of((u) => {
  if (!u.docChanged || !u.transactions.some((t) => t.isUserEvent('input.type'))) return;
  const h = u.state.selection.main.head;
  if (h >= 2 && u.state.sliceDoc(h - 2, h) === '[[') setTimeout(() => startCompletion(u.view), 0);
});

export function pairExtensions(o: PairOptions): Extension {
  const list = [...(o.brackets ? ['(', '[', '{', '"'] : []), ...(o.markdown ? ['`', '$'] : [])];
  const ext: Extension[] = [];
  if (list.length) {
    ext.push(Prec.highest(EditorState.languageData.of(() => [{ closeBrackets: { brackets: list } }])), closeBrackets(), keymap.of(closeBracketsKeymap));
  }
  if (o.markdown) {
    ext.push(Prec.high(EditorView.inputHandler.of(markdownPairHandler)));
    ext.push(Prec.high(keymap.of([{ key: 'Backspace', run: deleteEmptyPair }])));
  }
  if (o.brackets) ext.push(openSuggestions);
  return ext;
}
