// Widgets of live preview and reading mode: checkboxes, bullets, images, math, tables, embedded notes, callout titles.

import { CALLOUT_LUCIDE } from '../components/lucide';
import { StateEffect } from '@codemirror/state';
import { EditorView, WidgetType } from '@codemirror/view';
import { parseTable, renderInline } from './inlineRender';
import { previewEnv, type PreviewEnv } from './env';
import { renderQuery, valueNode } from './queryRender';

/** Toggles a callout between folded and open. The value is the position where the callout starts. */
export const toggleCalloutFold = StateEffect.define<number>({ map: (pos, change) => change.mapPos(pos) });

function span(cls: string, text = ''): HTMLSpanElement {
  const e = document.createElement('span');
  e.className = cls;
  if (text) e.textContent = text;
  return e;
}

// ───────────── lists ─────────────

export class CheckboxWidget extends WidgetType {
  constructor(readonly checked: boolean) {
    super();
  }
  eq(o: CheckboxWidget) {
    return o.checked === this.checked;
  }
  toDOM(view: EditorView) {
    const box = document.createElement('input');
    box.type = 'checkbox';
    box.checked = this.checked;
    box.className = 'cm-task-box';
    box.setAttribute('aria-label', 'task');
    box.addEventListener('mousedown', (e) => e.preventDefault());
    box.addEventListener('click', (e) => {
      e.preventDefault();
      const pos = view.posAtDOM(box);
      const cur = view.state.sliceDoc(pos, pos + 3);
      if (!/^\[[ xX]\]$/.test(cur)) return;
      view.dispatch({ changes: { from: pos + 1, to: pos + 2, insert: cur[1] === ' ' ? 'x' : ' ' } });
    });
    return box;
  }
  ignoreEvent() {
    return true;
  }
}

export class BulletWidget extends WidgetType {
  eq() {
    return true;
  }
  toDOM() {
    return span('cm-bullet', '•');
  }
}

export class RuleWidget extends WidgetType {
  eq() {
    return true;
  }
  toDOM() {
    const hr = document.createElement('hr');
    hr.className = 'cm-hr';
    return hr;
  }
}

/// Nothing: hides frontmatter and folded callout bodies as a block.
export class EmptyBlockWidget extends WidgetType {
  eq() {
    return true;
  }
  toDOM() {
    const d = document.createElement('div');
    d.className = 'cm-empty-block';
    return d;
  }
}

// ───────────── images ─────────────

export class ImageWidget extends WidgetType {
  constructor(
    readonly target: string,
    readonly alt: string,
    readonly width: number | null,
    readonly height: number | null,
    readonly env: PreviewEnv,
  ) {
    super();
  }
  eq(o: ImageWidget) {
    return o.target === this.target && o.alt === this.alt && o.width === this.width && o.height === this.height;
  }
  toDOM() {
    const wrap = span('cm-image');
    const img = document.createElement('img');
    img.alt = this.alt || this.target;
    img.loading = 'lazy';
    if (this.width) img.style.width = `${this.width}px`;
    if (this.height) img.style.height = `${this.height}px`;
    if (/^(https?:|data:)/.test(this.target)) {
      // Remote images are not loaded: the app makes no network calls besides the update check.
      wrap.classList.add('cm-image-missing');
      wrap.textContent = this.alt || this.target;
      return wrap;
    }
    wrap.append(img);
    void this.env.imageUrl(this.target).then((url) => {
      if (url) img.src = url;
      else {
        wrap.classList.add('cm-image-missing');
        wrap.textContent = this.alt || this.target;
      }
    });
    return wrap;
  }
}

// ───────────── math ─────────────

export class MathWidget extends WidgetType {
  constructor(
    readonly tex: string,
    readonly display: boolean,
    readonly env: PreviewEnv,
  ) {
    super();
  }
  eq(o: MathWidget) {
    return o.tex === this.tex && o.display === this.display;
  }
  toDOM(view: EditorView) {
    const host = document.createElement(this.display ? 'div' : 'span');
    host.className = this.display ? 'cm-math cm-math-block' : 'cm-math';
    this.env.renderMath(host, this.tex, this.display);
    if (!this.env.reading) {
      host.addEventListener('mousedown', (e) => {
        // Clicking a formula moves the cursor into it, which shows the source.
        e.preventDefault();
        const pos = view.posAtDOM(host);
        view.dispatch({ selection: { anchor: pos + 1 }, scrollIntoView: true });
        view.focus();
      });
    }
    return host;
  }
  ignoreEvent() {
    return !this.env.reading;
  }
}

// ───────────── tables ─────────────

export class TableWidget extends WidgetType {
  constructor(
    readonly source: string,
    readonly env: PreviewEnv,
  ) {
    super();
  }
  eq(o: TableWidget) {
    return o.source === this.source && o.env.reading === this.env.reading;
  }
  toDOM(view: EditorView) {
    const wrap = document.createElement('div');
    wrap.className = 'cm-table-wrap';
    const t = parseTable(this.source);
    if (!t) {
      wrap.textContent = this.source;
      return wrap;
    }
    const table = document.createElement('table');
    table.className = 'cm-table';
    const cell = (tag: 'th' | 'td', text: string, i: number) => {
      const c = document.createElement(tag);
      c.append(renderInline(text, this.env));
      const a = t.align[i];
      if (a) c.style.textAlign = a;
      return c;
    };
    const head = document.createElement('tr');
    t.header.forEach((h, i) => head.append(cell('th', h, i)));
    const thead = document.createElement('thead');
    thead.append(head);
    const tbody = document.createElement('tbody');
    for (const row of t.rows) {
      const tr = document.createElement('tr');
      t.header.forEach((_, i) => tr.append(cell('td', row[i] ?? '', i)));
      tbody.append(tr);
    }
    table.append(thead, tbody);
    wrap.append(table);
    if (!this.env.reading) {
      wrap.title = '';
      wrap.addEventListener('mousedown', (e) => {
        if ((e.target as HTMLElement).closest('a')) return;
        // A click puts the cursor into the table, which shows the Markdown source for editing.
        e.preventDefault();
        const pos = view.posAtDOM(wrap);
        view.dispatch({ selection: { anchor: pos }, scrollIntoView: true });
        view.focus();
      });
    }
    return wrap;
  }
  ignoreEvent() {
    return !this.env.reading;
  }
}

// ───────────── embedded notes ─────────────

export class EmbedWidget extends WidgetType {
  private cleanup: (() => void) | void = undefined;
  constructor(
    readonly target: string,
    readonly anchor: string | null,
    readonly env: PreviewEnv,
  ) {
    super();
  }
  eq(o: EmbedWidget) {
    return o.target === this.target && o.anchor === this.anchor && o.env.path === this.env.path;
  }
  toDOM() {
    const box = document.createElement('div');
    box.className = 'cm-embed';
    const head = document.createElement('a');
    head.className = 'cm-embed-title cm-wikilink';
    head.textContent = this.anchor ? `${this.target} > ${this.anchor}` : this.target;
    head.addEventListener('click', (e) => {
      e.preventDefault();
      this.env.openLink(this.target, this.anchor, e.ctrlKey || e.metaKey);
    });
    const body = document.createElement('div');
    body.className = 'cm-embed-body';
    box.append(head, body);
    if (this.env.depth >= 3) body.textContent = '…';
    else this.cleanup = this.env.mountEmbed(body, this.target, this.anchor, this.env.depth + 1);
    return box;
  }
  destroy() {
    if (typeof this.cleanup === 'function') this.cleanup();
  }
  ignoreEvent() {
    return true;
  }
}

// ───────────── callouts ─────────────

// Callout icons: Lucide (lucide-static 1.88.0, ISC), original elements; see lucide.ts.
const ICONS = CALLOUT_LUCIDE;

const ALIASES: Record<string, string> = {
  summary: 'abstract', tldr: 'abstract', hint: 'tip', important: 'tip', check: 'success', done: 'success', help: 'question', faq: 'question',
  caution: 'warning', attention: 'warning', fail: 'failure', missing: 'failure', error: 'danger', cite: 'quote',
};

/** The canonical callout type for any of Obsidian's names (unknown names look like "note"). */
export function calloutKind(type: string): string {
  const t = type.toLowerCase();
  const k = ALIASES[t] ?? t;
  return ICONS[k] ? k : 'note';
}

function iconSvg(kind: string): SVGSVGElement {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('width', '16');
  svg.setAttribute('height', '16');
  svg.setAttribute('fill', 'none');
  svg.setAttribute('stroke', 'currentColor');
  svg.setAttribute('stroke-width', '2');
  svg.setAttribute('stroke-linecap', 'round');
  svg.setAttribute('stroke-linejoin', 'round');
  svg.innerHTML = ICONS[kind] ?? ICONS.note;
  return svg;
}

/** Replaces `> [!type]+ ` on the title line: the icon, the title (or the type name) and a fold chevron. */
export class CalloutTitleWidget extends WidgetType {
  constructor(
    readonly type: string,
    readonly title: string,
    readonly foldable: boolean,
    readonly folded: boolean,
    readonly start: number,
  ) {
    super();
  }
  eq(o: CalloutTitleWidget) {
    return o.type === this.type && o.title === this.title && o.foldable === this.foldable && o.folded === this.folded;
  }
  toDOM(view: EditorView) {
    const box = span('cm-callout-head');
    box.append(iconSvg(calloutKind(this.type)));
    const text = this.title || this.type.charAt(0).toUpperCase() + this.type.slice(1).toLowerCase();
    box.append(span('cm-callout-name', text));
    if (this.foldable) {
      const chev = span('cm-callout-chevron' + (this.folded ? ' cm-folded' : ''), '▾');
      box.append(chev);
      box.classList.add('cm-callout-foldable');
      box.addEventListener('mousedown', (e) => {
        e.preventDefault();
        const pos = view.posAtDOM(box);
        const line = view.state.doc.lineAt(pos);
        view.dispatch({ effects: toggleCalloutFold.of(line.from) });
      });
    }
    return box;
  }
  ignoreEvent() {
    return true;
  }
}

/** The facet is read here so a widget created before a configuration change still gets the current environment. */
export function envOf(view: EditorView): PreviewEnv {
  return view.state.facet(previewEnv);
}

// ───────────── Mermaid ─────────────

/** A ```mermaid block drawn as its diagram. The cursor inside the block shows the code instead. */
export class MermaidWidget extends WidgetType {
  constructor(
    readonly source: string,
    readonly env: PreviewEnv,
  ) {
    super();
  }
  eq(o: MermaidWidget) {
    return o.source === this.source;
  }
  toDOM() {
    const host = document.createElement('div');
    host.className = 'cm-mermaid';
    host.textContent = '…';
    this.env.renderMermaid(host, this.source);
    return host;
  }
  ignoreEvent() {
    return false;
  }
}

// ───────────── Dataview ─────────────

/** A ```dataview block drawn as its result. It runs again when files it read from change. */
export class QueryWidget extends WidgetType {
  private stop: (() => void) | null = null;
  private timer: ReturnType<typeof setTimeout> | null = null;
  constructor(
    readonly source: string,
    readonly env: PreviewEnv,
  ) {
    super();
  }
  eq(o: QueryWidget) {
    return o.source === this.source && o.env.path === this.env.path;
  }
  toDOM() {
    const host = document.createElement('div');
    host.className = 'dv-block';
    let known: { touched: Set<string>; all: boolean; failed: boolean } = { touched: new Set(), all: true, failed: true };
    const q = this.env.query;
    const run = async () => {
      try {
        const out = await q.run(this.source);
        known = { touched: new Set(out.touched), all: out.touchedAll, failed: !!out.error };
        host.replaceChildren(renderQuery(out, this.source, q.render));
      } catch (e) {
        host.textContent = String(e);
      }
    };
    void run();
    this.stop = q.onChanged((c) => {
      // Only queries that read from a changed note, or that may now see a new or removed one, run again.
      if (!(known.all || known.failed || c.structural || c.paths.some((p) => known.touched.has(p)))) return;
      if (this.timer) clearTimeout(this.timer);
      this.timer = setTimeout(() => void run(), 250);
    });
    return host;
  }
  destroy() {
    this.stop?.();
    if (this.timer) clearTimeout(this.timer);
  }
  ignoreEvent() {
    return true;
  }
}

/** An inline query: `= this.file.name` inside backticks. */
export class InlineQueryWidget extends WidgetType {
  private stop: (() => void) | null = null;
  constructor(
    readonly expr: string,
    readonly env: PreviewEnv,
  ) {
    super();
  }
  eq(o: InlineQueryWidget) {
    return o.expr === this.expr && o.env.path === this.env.path;
  }
  toDOM() {
    const span = document.createElement('span');
    span.className = 'dv-inline';
    const q = this.env.query;
    const run = () =>
      void q.inline(this.expr).then((r) => {
        span.classList.toggle('dv-inline-error', !r.ok);
        if (!r.ok) span.textContent = r.error?.message ?? 'error';
        else span.replaceChildren(valueNode(r.value as never, q.render));
      });
    run();
    this.stop = q.onChanged(() => run());
    return span;
  }
  destroy() {
    this.stop?.();
  }
  ignoreEvent() {
    return false;
  }
}
