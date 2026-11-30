// Editing commands that the command palette and the hotkeys run on the active editor.

import { EditorSelection, type ChangeSpec } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { findFrontmatter } from '../lib/properties';
import type { Inserted } from '../types';

/** Wraps the selection in `mark` (`**`, `*`, `==`, ...), or removes the mark when it is already there. */
export function toggleWrap(view: EditorView, mark: string): boolean {
  const { state } = view;
  const tr = state.changeByRange((r) => {
    const n = mark.length;
    const before = state.sliceDoc(Math.max(0, r.from - n), r.from);
    const after = state.sliceDoc(r.to, r.to + n);
    if (before === mark && after === mark) {
      return {
        changes: [
          { from: r.from - n, to: r.from },
          { from: r.to, to: r.to + n },
        ],
        range: EditorSelection.range(r.from - n, r.to - n),
      };
    }
    const text = state.sliceDoc(r.from, r.to);
    if (text.length >= 2 * n && text.startsWith(mark) && text.endsWith(mark)) {
      return { changes: { from: r.from, to: r.to, insert: text.slice(n, -n) }, range: EditorSelection.range(r.from, r.to - 2 * n) };
    }
    return {
      changes: [
        { from: r.from, insert: mark },
        { from: r.to, insert: mark },
      ],
      range: r.empty ? EditorSelection.cursor(r.from + n) : EditorSelection.range(r.from + n, r.to + n),
    };
  });
  view.dispatch(state.update(tr, { scrollIntoView: true, userEvent: 'input' }));
  view.focus();
  return true;
}

/** `[text](url)` around the selection, with the cursor in the URL. */
export function insertLink(view: EditorView): boolean {
  const { state } = view;
  const tr = state.changeByRange((r) => {
    const text = state.sliceDoc(r.from, r.to);
    const insert = `[${text}]()`;
    return { changes: { from: r.from, to: r.to, insert }, range: EditorSelection.cursor(r.from + insert.length - 1) };
  });
  view.dispatch(state.update(tr, { scrollIntoView: true, userEvent: 'input' }));
  view.focus();
  return true;
}

/** Cycles the current line: text -> `- [ ] text` -> `- [x] text` -> `- [ ] text`. */
export function toggleTask(view: EditorView): boolean {
  const { state } = view;
  const changes: ChangeSpec[] = [];
  const seen = new Set<number>();
  for (const r of state.selection.ranges) {
    for (let n = state.doc.lineAt(r.from).number; n <= state.doc.lineAt(r.to).number; n++) {
      if (seen.has(n)) continue;
      seen.add(n);
      const line = state.doc.line(n);
      const task = /^(\s*(?:[-*+]|\d+[.)]) )\[([ xX])\]( ?)/.exec(line.text);
      if (task) {
        const at = line.from + task[1].length + 1;
        changes.push({ from: at, to: at + 1, insert: task[2] === ' ' ? 'x' : ' ' });
        continue;
      }
      const bullet = /^(\s*(?:[-*+]|\d+[.)]) )/.exec(line.text);
      if (bullet) changes.push({ from: line.from + bullet[1].length, insert: '[ ] ' });
      else {
        const indent = /^\s*/.exec(line.text)?.[0] ?? '';
        changes.push({ from: line.from + indent.length, insert: '- [ ] ' });
      }
    }
  }
  view.dispatch({ changes, userEvent: 'input' });
  view.focus();
  return true;
}

/** Moves the heading level of the current line up or down (0 = plain text, 1 to 6 = `#`s). */
export function changeHeading(view: EditorView, delta: number): boolean {
  const { state } = view;
  const line = state.doc.lineAt(state.selection.main.head);
  const m = /^(#{1,6}) /.exec(line.text);
  const level = m ? m[1].length : 0;
  const next = Math.max(0, Math.min(6, level + delta));
  if (next === level) return true;
  const from = line.from;
  const to = line.from + (m ? m[0].length : 0);
  view.dispatch({ changes: { from, to, insert: next ? '#'.repeat(next) + ' ' : '' }, userEvent: 'input' });
  view.focus();
  return true;
}

export function insertAtCursor(view: EditorView, text: string): void {
  view.dispatch(view.state.replaceSelection(text), { userEvent: 'input' });
  view.focus();
}

/** Inserts a rendered template: its body at the cursor, its properties merged into the note's header. */
export function insertTemplate(view: EditorView, ins: Inserted): void {
  const doc = view.state.doc.toString();
  const fm = findFrontmatter(doc);
  const changes: ChangeSpec[] = [];
  if (ins.frontmatter) changes.push({ from: 0, to: fm ? fm.to : 0, insert: ins.frontmatter });
  const head = view.state.selection.main.head;
  const at = fm ? Math.max(head, fm.to) : head;
  changes.push({ from: at, to: at, insert: ins.body });
  view.dispatch({ changes, userEvent: 'input' });
  view.focus();
}

/** Selects the start of a line and scrolls it into view (search results, outline, bookmarks). */
export function goToLine(view: EditorView, line0: number, center = true): void {
  const n = Math.min(view.state.doc.lines, Math.max(1, line0 + 1));
  const pos = view.state.doc.line(n).from;
  view.dispatch({ selection: { anchor: pos }, effects: [EditorView.scrollIntoView(pos, { y: center ? 'center' : 'nearest' })] });
}
