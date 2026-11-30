// A tiny inline-Markdown renderer for table cells: bold, italic, strike, highlight, code, links, wiki links.
// It builds DOM nodes (never HTML strings), so text from a note cannot inject markup.

import { parseWiki, type PreviewEnv } from './env';

const TOKEN =
  /(`[^`]+`)|(\*\*[^*]+\*\*|__[^_]+__)|(\*[^*\s][^*]*\*|_[^_\s][^_]*_)|(~~[^~]+~~)|(==[^=]+==)|(!?\[\[[^\]]+\]\])|(\[[^\]]*\]\([^)\s]+\))|(\$[^$\s][^$]*\$)/g;

export function renderInline(text: string, env: Pick<PreviewEnv, 'isResolved' | 'openLink' | 'openUrl' | 'renderMath'>): DocumentFragment {
  const frag = document.createDocumentFragment();
  let last = 0;
  for (const m of text.matchAll(TOKEN)) {
    const i = m.index ?? 0;
    if (i > last) frag.append(text.slice(last, i));
    last = i + m[0].length;
    const s = m[0];
    if (m[1]) frag.append(el('code', s.slice(1, -1)));
    else if (m[2]) frag.append(wrap('strong', s.slice(2, -2), env));
    else if (m[3]) frag.append(wrap('em', s.slice(1, -1), env));
    else if (m[4]) frag.append(wrap('del', s.slice(2, -2), env));
    else if (m[5]) frag.append(wrap('mark', s.slice(2, -2), env));
    else if (m[6]) {
      const w = parseWiki(s);
      const a = el('a', w.alias ?? (w.anchor ? `${w.target} > ${w.anchor}` : w.target));
      a.className = env.isResolved(w.target) ? 'cm-wikilink' : 'cm-wikilink cm-wikilink-unresolved';
      a.dataset.link = w.target;
      if (w.anchor) a.dataset.anchor = w.anchor;
      a.addEventListener('click', (e) => {
        e.preventDefault();
        e.stopPropagation();
        env.openLink(w.target, w.anchor, e.ctrlKey || e.metaKey);
      });
      frag.append(a);
    } else if (m[7]) {
      const close = s.indexOf('](');
      const label = s.slice(1, close);
      const url = s.slice(close + 2, -1);
      const a = el('a', label);
      a.className = 'cm-link';
      a.addEventListener('click', (e) => {
        e.preventDefault();
        e.stopPropagation();
        if (/^https?:\/\//.test(url)) env.openUrl(url);
        else env.openLink(decodeURIComponent(url.split('#')[0]), null, e.ctrlKey || e.metaKey);
      });
      frag.append(a);
    } else if (m[8]) {
      const span = el('span', '');
      env.renderMath(span, s.slice(1, -1), false);
      frag.append(span);
    }
  }
  if (last < text.length) frag.append(text.slice(last));
  return frag;
}

function el(tag: string, text: string): HTMLElement {
  const e = document.createElement(tag);
  e.textContent = text;
  return e;
}

function wrap(tag: string, inner: string, env: Parameters<typeof renderInline>[1]): HTMLElement {
  const e = document.createElement(tag);
  e.append(renderInline(inner, env));
  return e;
}

/** Splits a table row on `|` that are not escaped and not inside backticks. */
export function splitRow(line: string): string[] {
  let s = line.trim();
  if (s.startsWith('|')) s = s.slice(1);
  if (s.endsWith('|') && !s.endsWith('\\|')) s = s.slice(0, -1);
  const cells: string[] = [];
  let cur = '';
  let inCode = false;
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (c === '\\' && s[i + 1] === '|') {
      cur += '|';
      i++;
    } else if (c === '`') {
      inCode = !inCode;
      cur += c;
    } else if (c === '|' && !inCode) {
      cells.push(cur.trim());
      cur = '';
    } else cur += c;
  }
  cells.push(cur.trim());
  return cells;
}

export interface ParsedTable {
  header: string[];
  align: ('left' | 'center' | 'right' | null)[];
  rows: string[][];
}

export function parseTable(text: string): ParsedTable | null {
  const lines = text.split('\n').map((l) => l.replace(/\r$/, '')).filter((l) => l.trim() !== '');
  if (lines.length < 2) return null;
  const header = splitRow(lines[0]);
  const delim = splitRow(lines[1]);
  if (!delim.every((d) => /^:?-+:?$/.test(d))) return null;
  const align = delim.map((d) => (d.startsWith(':') && d.endsWith(':') ? 'center' : d.endsWith(':') ? 'right' : d.startsWith(':') ? 'left' : null));
  const rows = lines.slice(2).map(splitRow);
  return { header, align, rows };
}
