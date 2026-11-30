// Autocomplete: `[[` over notes, aliases, headings and blocks, and `#` over tags.

import { autocompletion, type Completion, type CompletionContext, type CompletionResult } from '@codemirror/autocomplete';
import type { Extension } from '@codemirror/state';
import { rank } from '../lib/fuzzy';
import { basename, isMd, stemOf } from '../lib/paths';
import type { NoteInfo } from '../types';

export interface CompletionSource {
  /** Every file of the vault. */
  files(): string[];
  aliases(): { path: string; alias: string }[];
  tags(): string[];
  /** The note a link target points at (for headings and blocks). */
  resolve(target: string): string | null;
  noteInfo(path: string): Promise<NoteInfo>;
}

function closing(context: CompletionContext, to: number): string {
  return context.state.sliceDoc(to, to + 2) === ']]' ? '' : ']]';
}

function applyWith(text: string, from: number, to: number, close: string) {
  return (view: import('@codemirror/view').EditorView) => {
    const insert = text + close;
    view.dispatch({ changes: { from, to, insert }, selection: { anchor: from + text.length + (close ? 2 : 2) }, userEvent: 'input.complete' });
  };
}

export function wikiCompletion(src: CompletionSource) {
  return async (context: CompletionContext): Promise<CompletionResult | null> => {
    const m = context.matchBefore(/\[\[[^\]\n]*$/);
    if (!m) return null;
    const from = m.from + 2;
    const typed = context.state.sliceDoc(from, context.pos);
    const close = closing(context, context.pos);
    const hash = typed.indexOf('#');
    if (hash >= 0) {
      const targetText = typed.slice(0, hash);
      const path = targetText ? src.resolve(targetText) : null;
      if (!path) return null;
      const info = await src.noteInfo(path);
      const q = typed.slice(hash + 1);
      const blocks = q.startsWith('^');
      const items: Completion[] = blocks
        ? rank(q.slice(1), info.blocks, (b) => b).map((r) => ({ label: '^' + r.item, detail: 'block', apply: applyWith(`${targetText}#^${r.item}`, from, context.pos, close) }))
        : rank(q, info.headings, (h) => h.text).map((r) => ({ label: r.item.text, detail: 'H' + r.item.level, apply: applyWith(`${targetText}#${r.item.text}`, from, context.pos, close) }));
      return { from, options: items, filter: false };
    }
    const options: Completion[] = [];
    const files = src.files();
    const nameCount = new Map<string, number>();
    for (const f of files) {
      const key = (isMd(f) ? stemOf(basename(f)) : basename(f)).toLowerCase();
      nameCount.set(key, (nameCount.get(key) ?? 0) + 1);
    }
    const labelOf = (f: string) => {
      const name = isMd(f) ? stemOf(basename(f)) : basename(f);
      return (nameCount.get(name.toLowerCase()) ?? 0) > 1 ? (isMd(f) ? f.slice(0, -3) : f) : name;
    };
    const items = [
      ...files.map((f) => ({ text: labelOf(f), path: f, alias: null as string | null })),
      ...src.aliases().map((a) => ({ text: labelOf(a.path), path: a.path, alias: a.alias })),
    ];
    for (const r of rank(typed, items, (i) => (i.alias ?? i.text) + ' ' + i.path, 60)) {
      const i = r.item;
      const insert = i.alias ? `${i.text}|${i.alias}` : i.text;
      options.push({
        label: i.alias ?? i.text,
        detail: i.alias ? `→ ${i.text}` : i.path.includes('/') ? i.path.slice(0, i.path.lastIndexOf('/')) : undefined,
        type: isMd(i.path) ? 'text' : 'file',
        apply: applyWith(insert, from, context.pos, close),
      });
    }
    return { from, options, filter: false };
  };
}

export function tagCompletion(src: CompletionSource) {
  return (context: CompletionContext): CompletionResult | null => {
    const m = context.matchBefore(/(?:^|[\s(])#[\p{L}\p{N}_\-/]*$/u);
    if (!m) return null;
    const hash = m.text.lastIndexOf('#');
    const from = m.from + hash + 1;
    const q = context.state.sliceDoc(from, context.pos);
    if (/^[0-9]+$/.test(q) && q.length > 0) return null;
    const options = rank(q, src.tags(), (t) => t, 40).map((r) => ({ label: r.item, type: 'keyword' }));
    return { from, options, filter: false };
  };
}

export function completionExtension(src: CompletionSource): Extension {
  return autocompletion({ override: [wikiCompletion(src), tagCompletion(src)], icons: false, activateOnTyping: true, maxRenderedOptions: 60 });
}
