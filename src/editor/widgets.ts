// Widgets of live preview and reading mode: checkboxes, bullets, images, math, tables, embedded notes, callout titles.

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

const ICONS: Record<string, string> = {
  note: 'M12 20h9M16.5 3.5a2.1 2.1 0 013 3L7 19l-4 1 1-4z',
  info: 'M12 16v-4M12 8h.01M22 12a10 10 0 11-20 0 10 10 0 0120 0z',
  tip: 'M9 18h6M10 22h4M12 2a7 7 0 00-4 12.7c.6.5 1 1.3 1 2.3h6c0-1 .4-1.8 1-2.3A7 7 0 0012 2z',
  warning: 'M10.3 3.9L1.8 18a2 2 0 001.7 3h17a2 2 0 001.7-3L13.7 3.9a2 2 0 00-3.4 0zM12 9v4M12 17h.01',
  danger: 'M13 2L3 14h9l-1 8 10-12h-9z',
  success: 'M20 6L9 17l-5-5',
  question: 'M9.1 9a3 3 0 015.8 1c0 2-3 3-3 3M12 17h.01M22 12a10 10 0 11-20 0 10 10 0 0120 0z',
  failure: 'M18 6L6 18M6 6l12 12',
  bug: 'M8 2l1.9 1.9M16 2l-1.9 1.9M9 7.1V6a3 3 0 016 0v1.1M12 20a6 6 0 01-6-6v-3a4 4 0 014-4h4a4 4 0 014 4v3a6 6 0 01-6 6zM12 20v-9M6.5 13H2M17.5 13H22',
  example: 'M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01',
  quote: 'M3 21c3 0 7-1 7-8V5c0-1.1-.9-2-2-2H4a2 2 0 00-2 2v6a2 2 0 002 2h3M15 21c3 0 7-1 7-8V5c0-1.1-.9-2-2-2h-4a2 2 0 00-2 2v6a2 2 0 002 2h3',
  abstract: 'M8 2h8v4H8zM16 4h2a2 2 0 012 2v14a2 2 0 01-2 2H6a2 2 0 01-2-2V6a2 2 0 012-2h2M12 11h4M12 16h4M8 11h.01M8 16h.01',
  todo: 'M22 12a10 10 0 11-20 0 10 10 0 0120 0zM9 12l2 2 4-4',
};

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
  const p = document.createElementNS(ns, 'path');
  p.setAttribute('d', ICONS[kind] ?? ICONS.note);
  svg.append(p);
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
