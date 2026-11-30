// Live preview and reading mode.
//
// Source mode is plain CodeMirror with the Markdown highlighter. Live preview adds two layers on top:
//  - `inlineLayer`: a view plugin that, for the visible lines only, hides syntax marks (`**`, `[[`, `#`, `>`)
//    and styles what they mean, except on the lines the cursor or selection touches;
//  - `blockLayer`: a state field that swaps whole blocks (frontmatter, tables, math, embedded notes, folded
//    callouts) for rendered widgets, except while the cursor is inside the block.
// Reading mode is the same code with `env.reading`: no line is "active", so everything is rendered.
//
// `computeInline` and `computeBlocks` are pure functions of the editor state, which is how the tests check
// that syntax is hidden off the cursor line and shown on it.

import { syntaxTree } from '@codemirror/language';
import { EditorState, Facet, Range, StateField, type Extension } from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate } from '@codemirror/view';
import { parseWiki, previewEnv, type PreviewEnv } from './env';
import {
  BulletWidget, CalloutTitleWidget, CheckboxWidget, EmbedWidget, EmptyBlockWidget, ImageWidget, InlineQueryWidget, MathWidget, MermaidWidget, QueryWidget, RuleWidget, TableWidget, toggleCalloutFold,
  calloutKind,
} from './widgets';
import { isImage } from '../lib/paths';

const hide = Decoration.replace({});
const mark = (cls: string, attrs?: Record<string, string>) => Decoration.mark({ class: cls, attributes: attrs });
const lineDeco = (cls: string) => Decoration.line({ class: cls });

/** Whether the live-preview layers are on. A compartment toggles this per tab mode. */
export const previewOn = Facet.define<boolean, boolean>({ combine: (v) => v.some(Boolean) });

// ───────────── callout fold state ─────────────

/** Positions of callouts whose fold state differs from the default of their marker (`-` folded, `+` open). */
export const calloutToggles = StateField.define<Set<number>>({
  create: () => new Set(),
  update(value, tr) {
    let next = value;
    if (tr.docChanged) next = new Set([...value].map((p) => tr.changes.mapPos(p)));
    for (const e of tr.effects) {
      if (e.is(toggleCalloutFold)) {
        next = new Set(next);
        if (next.has(e.value)) next.delete(e.value);
        else next.add(e.value);
      }
    }
    return next;
  },
});

const CALLOUT_RE = /^(\s*>\s*)\[!([\w-]+)\]([+-]?)[ \t]*(.*)$/;

export interface CalloutInfo {
  type: string;
  marker: '' | '+' | '-';
  title: string;
  /** Length of `> [!type]+ ` before the title text. */
  prefixLen: number;
}

export function parseCallout(firstLine: string): CalloutInfo | null {
  const m = CALLOUT_RE.exec(firstLine);
  if (!m) return null;
  return { type: m[2], marker: m[3] as CalloutInfo['marker'], title: m[4].trim(), prefixLen: firstLine.length - m[4].length };
}

function isFolded(state: EditorState, start: number, info: CalloutInfo): boolean {
  if (!info.marker) return false;
  const toggled = state.field(calloutToggles, false)?.has(start) ?? false;
  return (info.marker === '-') !== toggled;
}

// ───────────── helpers ─────────────

export function activeLines(state: EditorState, reading: boolean): Set<number> {
  const out = new Set<number>();
  if (reading) return out;
  for (const r of state.selection.ranges) {
    const a = state.doc.lineAt(r.from).number;
    const b = state.doc.lineAt(r.to).number;
    for (let i = a; i <= b; i++) out.add(i);
  }
  return out;
}

function selectionTouches(state: EditorState, from: number, to: number): boolean {
  return state.selection.ranges.some((r) => r.from <= to && r.to >= from);
}

// ───────────── the inline layer ─────────────

/** The decorations of the given ranges (normally the visible ones), as a sorted set. */
export function computeInline(state: EditorState, ranges: readonly { from: number; to: number }[]): DecorationSet {
  const env = state.facet(previewEnv);
  const active = activeLines(state, env.reading);
  const out: Range<Decoration>[] = [];
  const doc = state.doc;
  const lineNo = (pos: number) => doc.lineAt(pos).number;
  // Inline elements (bold, links, code, math...) show their marks only while the cursor or a selection is
  // inside the element or right next to its marks. Line-level marks (headings, quotes, bullets) use the line.
  const elOn = (node: { from: number; to: number } | null) => !!node && !env.reading && selectionTouches(state, node.from, node.to);
  const on = (pos: number) => active.has(lineNo(pos));
  const tree = syntaxTree(state);

  const hideRange = (from: number, to: number) => {
    if (to > from) out.push(hide.range(from, to));
  };

  for (const { from, to } of ranges) {
    tree.iterate({
      from,
      to,
      enter(n) {
        const name = n.name;
        switch (name) {
          case 'ATXHeading1':
          case 'ATXHeading2':
          case 'ATXHeading3':
          case 'ATXHeading4':
          case 'ATXHeading5':
          case 'ATXHeading6':
            out.push(lineDeco('cm-heading cm-h' + name.slice(-1)).range(doc.lineAt(n.from).from));
            return;
          case 'HeaderMark': {
            const parent = n.node.parent?.name ?? '';
            if (!parent.startsWith('ATXHeading') || on(n.from)) return;
            // Hide the `#`s and the space after them (a closing run of `#` too).
            const end = Math.min(doc.lineAt(n.to).to, n.to + (doc.sliceString(n.to, n.to + 1) === ' ' ? 1 : 0));
            hideRange(n.from, end);
            return;
          }
          case 'EmphasisMark':
          case 'StrikethroughMark':
            if (!elOn(n.node.parent)) hideRange(n.from, n.to);
            return;
          case 'CodeMark':
            if (n.node.parent?.name === 'InlineCode') {
              if (!elOn(n.node.parent)) hideRange(n.from, n.to);
            }
            return;
          case 'InlineCode': {
            const raw = doc.sliceString(n.from, n.to).replace(/^`+|`+$/g, '').trim();
            if (/^\$?=\s/.test(raw) && !elOn(n)) {
              if (raw.startsWith('$=')) out.push(Decoration.replace({ widget: new InlineQueryWidget('"DataviewJS is not supported"', env) }).range(n.from, n.to));
              else out.push(Decoration.replace({ widget: new InlineQueryWidget(raw.slice(1).trim(), env) }).range(n.from, n.to));
              return false;
            }
            out.push(mark('cm-inline-code').range(n.from, n.to));
            return;
          }
          case 'FencedCode': {
            const first = lineNo(n.from);
            const last = lineNo(n.to);
            for (let l = first; l <= last; l++) {
              const isFence = l === first || (l === last && /^\s*(```|~~~)/.test(doc.line(l).text));
              const cls = 'cm-codeblock' + (l === first ? ' cm-codeblock-first' : '') + (l === last ? ' cm-codeblock-last' : '') + (isFence ? ' cm-fence' : '');
              out.push(lineDeco(cls).range(doc.line(l).from));
            }
            return;
          }
          case 'Link': {
            const marks = n.node.getChildren('LinkMark');
            if (marks.length < 2) return;
            const textFrom = marks[0].to;
            const textTo = marks[1].from;
            const urlNode = n.node.getChild('URL');
            const url = urlNode ? doc.sliceString(urlNode.from, urlNode.to) : '';
            out.push(mark('cm-link', { 'data-url': url }).range(textFrom, textTo));
            if (!elOn(n)) {
              hideRange(n.from, textFrom);
              hideRange(textTo, n.to);
            }
            return;
          }
          case 'Image': {
            if (elOn(n)) return;
            const marks = n.node.getChildren('LinkMark');
            const urlNode = n.node.getChild('URL');
            if (marks.length < 2 || !urlNode) return;
            const alt = doc.sliceString(marks[0].to, marks[1].from);
            const url = doc.sliceString(urlNode.from, urlNode.to);
            const target = decodeURIComponent(url.replace(/^<|>$/g, ''));
            out.push(Decoration.replace({ widget: new ImageWidget(target, alt, null, null, env) }).range(n.from, n.to));
            return false;
          }
          case 'Wikilink': {
            const text = doc.sliceString(n.from, n.to);
            const w = parseWiki(text);
            const resolved = env.isResolved(w.target);
            const cls = 'cm-wikilink' + (resolved ? '' : ' cm-wikilink-unresolved');
            const attrs: Record<string, string> = { 'data-link': w.target };
            if (w.anchor) attrs['data-anchor'] = w.anchor;
            const innerFrom = n.from + 2;
            const innerTo = n.to - 2;
            if (elOn(n)) {
              out.push(mark(cls, attrs).range(innerFrom, innerTo));
              return false;
            }
            if (w.aliasStart >= 0) {
              hideRange(n.from, n.from + w.aliasStart);
              out.push(mark(cls, attrs).range(n.from + w.aliasStart, innerTo));
            } else {
              hideRange(n.from, innerFrom);
              out.push(mark(cls, attrs).range(innerFrom, innerTo));
            }
            hideRange(innerTo, n.to);
            return false;
          }
          case 'Embed': {
            const text = doc.sliceString(n.from, n.to);
            const w = parseWiki(text);
            if (isImage(w.target)) {
              if (elOn(n)) {
                out.push(mark('cm-wikilink', { 'data-link': w.target }).range(n.from + 3, n.to - 2));
                return false;
              }
              // `![[image.png|300]]` or `|300x200`.
              const size = /^(\d+)(?:x(\d+))?$/.exec(w.alias ?? '');
              const img = new ImageWidget(w.target, w.alias && !size ? w.alias : '', size ? Number(size[1]) : null, size?.[2] ? Number(size[2]) : null, env);
              out.push(Decoration.replace({ widget: img }).range(n.from, n.to));
              return false;
            }
            const cls = 'cm-wikilink cm-embed-link' + (env.isResolved(w.target) ? '' : ' cm-wikilink-unresolved');
            const attrs: Record<string, string> = { 'data-link': w.target };
            if (w.anchor) attrs['data-anchor'] = w.anchor;
            out.push(mark(cls, attrs).range(n.from + 3, n.to - 2));
            if (!elOn(n)) {
              hideRange(n.from, n.from + 3);
              hideRange(n.to - 2, n.to);
            }
            return false;
          }
          case 'Highlight':
            out.push(mark('cm-hl').range(n.from, n.to));
            return;
          case 'HighlightMark':
            if (!elOn(n.node.parent)) hideRange(n.from, n.to);
            return;
          case 'Comment':
            if (env.reading) hideRange(n.from, n.to);
            else out.push(mark('cm-comment').range(n.from, n.to));
            return false;
          case 'Tag':
            out.push(mark('cm-tag', { 'data-tag': doc.sliceString(n.from + 1, n.to) }).range(n.from, n.to));
            return;
          case 'MathInline': {
            if (elOn(n)) return;
            const src = doc.sliceString(n.from, n.to);
            const display = src.startsWith('$$');
            const tex = display ? src.slice(2, -2) : src.slice(1, -1);
            out.push(Decoration.replace({ widget: new MathWidget(tex, false, env) }).range(n.from, n.to));
            return false;
          }
          case 'FootnoteRef':
            out.push(mark('cm-footref').range(n.from, n.to));
            return;
          case 'TaskMarker': {
            const text = doc.sliceString(n.from, n.to);
            out.push(Decoration.replace({ widget: new CheckboxWidget(/\[[xX]\]/.test(text)) }).range(n.from, n.to));
            if (/\[[xX]\]/.test(text)) {
              const line = doc.lineAt(n.from);
              out.push(lineDeco('cm-task-done').range(line.from));
            }
            return;
          }
          case 'ListMark': {
            const text = doc.sliceString(n.from, n.to);
            if (!on(n.from) && /^[-*+]$/.test(text) && n.node.parent?.parent?.name === 'BulletList') {
              // A task item shows only its checkbox.
              const next = doc.sliceString(n.to, n.to + 5);
              if (/^ \[[ xX]\]/.test(next)) hideRange(n.from, n.to + 1);
              else out.push(Decoration.replace({ widget: new BulletWidget() }).range(n.from, n.to));
            }
            return;
          }
          case 'HorizontalRule':
            if (!on(n.from)) out.push(Decoration.replace({ widget: new RuleWidget() }).range(n.from, n.to));
            return;
          case 'Blockquote': {
            const first = lineNo(n.from);
            const last = lineNo(n.to);
            const info = parseCallout(doc.line(first).text);
            const folded = info ? isFolded(state, doc.lineAt(n.from).from, info) : false;
            for (let l = first; l <= last; l++) {
              const ln = doc.line(l);
              if (info) {
                const kind = calloutKind(info.type);
                let cls = `cm-callout cm-callout-${kind}`;
                if (l === first) cls += ' cm-callout-first';
                if (l === last || (folded && l === first)) cls += ' cm-callout-last';
                if (l === first) cls += ' cm-callout-title';
                out.push(lineDeco(cls).range(ln.from));
              } else {
                out.push(lineDeco('cm-quote').range(ln.from));
              }
              // Hide the `>` of every line that is not being edited.
              if (!active.has(l)) {
                const m = /^(\s*>+ ?)/.exec(ln.text);
                if (m && !(info && l === first)) hideRange(ln.from, ln.from + m[1].length);
              }
            }
            if (info && !active.has(first)) {
              const start = doc.lineAt(n.from).from;
              const title = new CalloutTitleWidget(info.type, info.title, info.marker !== '', folded, start);
              const line = doc.line(first);
              out.push(Decoration.replace({ widget: title }).range(line.from, line.to));
            }
            return;
          }
          case 'Table':
          case 'Frontmatter':
          case 'MathBlock':
            return false;
        }
        return;
      },
    });
  }
  return Decoration.set(out, true);
}

const inlineLayer = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = this.build(view);
    }
    update(u: ViewUpdate) {
      if (u.docChanged || u.selectionSet || u.viewportChanged || u.startState.facet(previewEnv) !== u.state.facet(previewEnv) || u.transactions.some((t) => t.effects.some((e) => e.is(toggleCalloutFold)))) {
        this.decorations = this.build(u.view);
      }
    }
    build(view: EditorView): DecorationSet {
      if (!view.state.facet(previewOn)) return Decoration.none;
      return computeInline(view.state, view.visibleRanges);
    }
  },
  { decorations: (v) => v.decorations },
);

// ───────────── the block layer ─────────────

/** Block widgets for the top-level blocks of the document. */
export function computeBlocks(state: EditorState): DecorationSet {
  if (!state.facet(previewOn)) return Decoration.none;
  const env = state.facet(previewEnv);
  const out: Range<Decoration>[] = [];
  const doc = state.doc;
  const tree = syntaxTree(state);
  const editing = (from: number, to: number) => !env.reading && selectionTouches(state, from, to);

  for (let n = tree.topNode.firstChild; n; n = n.nextSibling) {
    const from = n.from;
    const to = n.to;
    switch (n.name) {
      case 'Frontmatter':
        out.push(Decoration.replace({ block: true, widget: new EmptyBlockWidget() }).range(from, to));
        break;
      case 'Table':
        if (!editing(from, to)) out.push(Decoration.replace({ block: true, widget: new TableWidget(doc.sliceString(from, to), env) }).range(from, to));
        break;
      case 'MathBlock': {
        if (editing(from, to)) break;
        const src = doc.sliceString(from, to);
        const tex = src.replace(/^\$\$/, '').replace(/\$\$$/, '').trim();
        out.push(Decoration.replace({ block: true, widget: new MathWidget(tex, true, env) }).range(from, to));
        break;
      }
      case 'Blockquote': {
        const firstLine = doc.lineAt(from);
        const info = parseCallout(firstLine.text);
        if (!info || !info.marker) break;
        const lastLine = doc.lineAt(to);
        if (lastLine.number === firstLine.number) break;
        if (isFolded(state, firstLine.from, info) && !editing(from, to)) {
          const bodyFrom = doc.line(firstLine.number + 1).from;
          out.push(Decoration.replace({ block: true, widget: new EmptyBlockWidget() }).range(bodyFrom, lastLine.to));
        }
        break;
      }
      case 'FencedCode': {
        const info = n.node.getChild('CodeInfo');
        const lang = info ? doc.sliceString(info.from, info.to).trim().toLowerCase() : '';
        if ((lang !== 'dataview' && lang !== 'mermaid') || editing(from, to)) break;
        const firstLine = doc.lineAt(from);
        const lastLine = doc.lineAt(to);
        const closed = lastLine.number > firstLine.number && /^\s*(```|~~~)/.test(lastLine.text);
        const bodyFrom = firstLine.to + 1;
        const bodyTo = closed ? Math.max(bodyFrom, lastLine.from - 1) : to;
        const source = bodyFrom <= bodyTo ? doc.sliceString(bodyFrom, bodyTo) : '';
        out.push(Decoration.replace({ block: true, widget: lang === 'mermaid' ? new MermaidWidget(source, env) : new QueryWidget(source, env) }).range(from, to));
        break;
      }
      case 'Paragraph': {
        // A paragraph that is only `![[Note]]` becomes the embedded note.
        const text = doc.sliceString(from, to).trim();
        const m = /^!\[\[([^\]|]+?)(?:\|[^\]]*)?\]\]$/.exec(text);
        if (!m || doc.lineAt(from).number !== doc.lineAt(to).number) break;
        const w = parseWiki(text);
        if (isImage(w.target) || /\.(pdf|mp3|mp4|webm|ogg|wav)$/i.test(w.target)) break;
        if (editing(from, to)) break;
        out.push(Decoration.replace({ block: true, widget: new EmbedWidget(w.target, w.anchor, env) }).range(from, to));
        break;
      }
    }
  }
  return Decoration.set(out, true);
}

const blockLayer = StateField.define<DecorationSet>({
  create: (state) => computeBlocks(state),
  update(value, tr) {
    const envChanged = tr.startState.facet(previewEnv) !== tr.state.facet(previewEnv) || tr.startState.facet(previewOn) !== tr.state.facet(previewOn);
    if (tr.docChanged || tr.selection || envChanged || tr.effects.some((e) => e.is(toggleCalloutFold))) return computeBlocks(tr.state);
    return value;
  },
  provide: (f) => [EditorView.decorations.from(f), EditorView.atomicRanges.of((view) => view.state.field(f))],
});

/** The extensions of live preview and reading mode. Turn them on with `previewOn.of(true)` and a `previewEnv`. */
export function livePreview(): Extension {
  return [calloutToggles, inlineLayer, blockLayer];
}

export type { PreviewEnv };
