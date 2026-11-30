// Draws the result of a Dataview query (a table, a list, tasks, a calendar, or a readable error) as DOM.
// Everything is built with `textContent` and elements, never HTML strings, so a note cannot inject markup.

import type { QueryOut, QVal } from '../types';

export interface RenderEnv {
  openLink(path: string, newTab: boolean): void;
  toggleTask(path: string, line: number): void;
  /** Words for the footer and the empty state, in the user's language. */
  text: {
    empty: string;
    results: (n: number, ms: number) => string;
    error: string;
    where: (line: number, col: number) => string;
    task: string;
  };
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

export function linkEl(v: Extract<QVal, { t: 'link' }>, env: Pick<RenderEnv, 'openLink'>): HTMLElement {
  const a = el('a', 'cm-wikilink dv-link' + (v.exists ? '' : ' cm-wikilink-unresolved'), v.name);
  a.dataset.link = v.path;
  a.addEventListener('click', (e) => {
    e.preventDefault();
    e.stopPropagation();
    env.openLink(v.path, e.ctrlKey || e.metaKey);
  });
  return a;
}

/** One value as an inline node. */
export function valueNode(v: QVal, env: RenderEnv): Node {
  if (v === null || v === undefined) return el('span', 'dv-null', '–');
  if (Array.isArray(v)) {
    const span = el('span', 'dv-list');
    v.forEach((x, i) => {
      if (i) span.append(', ');
      span.append(valueNode(x, env));
    });
    if (v.length === 0) span.append(el('span', 'dv-null', '–'));
    return span;
  }
  if (typeof v === 'object') {
    switch (v.t) {
      case 'link':
        return linkEl(v, env);
      case 'date': {
        const t = el('time', 'dv-date', v.v.replace('T', ' ').replace(/:00$/, ''));
        t.dateTime = v.v;
        return t;
      }
      case 'dur':
        return el('span', 'dv-dur', v.v);
      case 'task':
        return el('span', 'dv-task-text', v.text);
      case 'obj': {
        const span = el('span', 'dv-obj');
        Object.entries(v.v).forEach(([k, x], i) => {
          if (i) span.append(', ');
          span.append(`${k}: `, valueNode(x, env));
        });
        return span;
      }
    }
  }
  if (typeof v === 'boolean') return el('span', 'dv-bool', v ? 'true' : 'false');
  return document.createTextNode(String(v));
}

function taskItem(t: Extract<QVal, { t: 'task' }>, env: RenderEnv): HTMLElement {
  const li = el('li', 'dv-task' + (t.completed ? ' done' : ''));
  const box = el('input', 'cm-task-box');
  box.type = 'checkbox';
  box.checked = t.status !== ' ';
  box.setAttribute('aria-label', env.text.task);
  box.addEventListener('mousedown', (e) => e.stopPropagation());
  box.addEventListener('click', (e) => {
    e.preventDefault();
    e.stopPropagation();
    env.toggleTask(t.path, t.line);
  });
  li.append(box, ' ', el('span', 'dv-task-text', t.text));
  return li;
}

function monthGrid(rows: QVal[][], env: RenderEnv): HTMLElement {
  const dates = new Map<string, QVal[]>();
  for (const [d, f] of rows) {
    const key = typeof d === 'object' && d && 't' in d && d.t === 'date' ? d.v.slice(0, 10) : '';
    if (key) dates.set(key, [...(dates.get(key) ?? []), f]);
  }
  const first = [...dates.keys()].sort()[0] ?? new Date().toISOString().slice(0, 10);
  const [y, m] = first.split('-').map(Number);
  const start = new Date(Date.UTC(y, m - 1, 1));
  const lead = (start.getUTCDay() + 6) % 7;
  const days = new Date(Date.UTC(y, m, 0)).getUTCDate();
  const wrap = el('div', 'dv-cal');
  wrap.append(el('div', 'dv-cal-title', start.toLocaleString(undefined, { month: 'long', year: 'numeric', timeZone: 'UTC' })));
  const grid = el('div', 'dv-cal-grid');
  for (let i = 0; i < lead; i++) grid.append(el('span', 'dv-cal-empty'));
  for (let d = 1; d <= days; d++) {
    const key = `${y}-${String(m).padStart(2, '0')}-${String(d).padStart(2, '0')}`;
    const cell = el('span', 'dv-cal-day', String(d));
    const hits = dates.get(key);
    if (hits) {
      cell.classList.add('has');
      cell.title = hits.map((h) => (h && typeof h === 'object' && 't' in h && h.t === 'link' ? h.name : '')).join(', ');
      const first = hits[0];
      if (first && typeof first === 'object' && 't' in first && first.t === 'link') {
        const link = first;
        cell.addEventListener('click', (e) => env.openLink(link.path, e.ctrlKey || e.metaKey));
      }
    }
    grid.append(cell);
  }
  wrap.append(grid);
  return wrap;
}

/** The source of the query with a caret under the position of the error. */
function codeFrame(source: string, line: number, col: number): HTMLElement {
  const lines = source.split('\n');
  const pre = el('pre', 'dv-frame');
  const text = lines[line - 1] ?? '';
  pre.append(el('span', 'dv-frame-line', text), '\n', el('span', 'dv-frame-caret', ' '.repeat(Math.max(0, col - 1)) + '^'));
  return pre;
}

export function renderQuery(out: QueryOut, source: string, env: RenderEnv): HTMLElement {
  const root = el('div', 'dv-result');
  if (out.error) {
    root.classList.add('dv-error');
    root.append(el('div', 'dv-error-title', env.text.error), el('div', 'dv-error-msg', out.error.message), el('div', 'dv-error-pos', env.text.where(out.error.line, out.error.col)), codeFrame(source, out.error.line, out.error.col));
    return root;
  }
  const footer = () => el('div', 'dv-foot', env.text.results(out.total, out.ms));
  if (out.kind === 'table') {
    if (out.rows.length === 0) return (root.append(el('div', 'dv-empty', env.text.empty)), root);
    const wrap = el('div', 'dv-table-wrap');
    const table = el('table', 'dv-table');
    const head = el('tr');
    out.headers.forEach((h) => head.append(el('th', undefined, h)));
    const thead = el('thead');
    thead.append(head);
    const tbody = el('tbody');
    for (const r of out.rows) {
      const tr = el('tr');
      r.forEach((c) => {
        const td = el('td');
        td.append(valueNode(c, env));
        tr.append(td);
      });
      tbody.append(tr);
    }
    table.append(thead, tbody);
    wrap.append(table);
    root.append(wrap, footer());
  } else if (out.kind === 'list') {
    if (out.rows.length === 0) return (root.append(el('div', 'dv-empty', env.text.empty)), root);
    const ul = el('ul', 'dv-list-ul');
    for (const r of out.rows) {
      const li = el('li');
      r.forEach((c, i) => {
        if (i) li.append(': ');
        li.append(valueNode(c, env));
      });
      ul.append(li);
    }
    root.append(ul, footer());
  } else if (out.kind === 'task') {
    const groups: { head: QVal; tasks: Extract<QVal, { t: 'task' }>[] }[] = [];
    const asTask = (x: QVal) => (x && typeof x === 'object' && !Array.isArray(x) && x.t === 'task' ? x : null);
    if (out.groups) {
      for (const g of out.groups) groups.push({ head: g.key, tasks: g.tasks.map(asTask).filter((t): t is Extract<QVal, { t: 'task' }> => !!t) });
    } else {
      const byPath = new Map<string, Extract<QVal, { t: 'task' }>[]>();
      for (const r of out.rows) {
        const t = asTask(r[0]);
        if (t) byPath.set(t.path, [...(byPath.get(t.path) ?? []), t]);
      }
      for (const [path, tasks] of byPath) {
        const name = path.split('/').pop()!.replace(/\.md$/i, '');
        groups.push({ head: { t: 'link', path, name, exists: true }, tasks });
      }
    }
    if (groups.length === 0) return (root.append(el('div', 'dv-empty', env.text.empty)), root);
    for (const g of groups) {
      const box = el('div', 'dv-task-group');
      const h = el('div', 'dv-task-head');
      h.append(valueNode(g.head, env));
      const ul = el('ul', 'dv-tasks');
      g.tasks.forEach((t) => ul.append(taskItem(t, env)));
      box.append(h, ul);
      root.append(box);
    }
    root.append(footer());
  } else if (out.kind === 'calendar') {
    root.append(monthGrid(out.rows, env), footer());
  }
  return root;
}
