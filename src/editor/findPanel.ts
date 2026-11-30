// The find and replace bar of the editor: regular expression, match case, whole word, a match count, replace and replace all.
// It sits on CodeMirror's own search state (highlighting, next and previous come from `@codemirror/search`).

import {
  RegExpCursor, SearchCursor, SearchQuery, closeSearchPanel, findNext, findPrevious, getSearchQuery, replaceAll, replaceNext, search, setSearchQuery,
} from '@codemirror/search';
import { EditorView, type Panel, type ViewUpdate } from '@codemirror/view';
import { t } from '../i18n/index.svelte';

const MAX_COUNT = 5000;

/** `\n`, `\t` and `\\` in a plain search stand for a new line, a tab and a backslash (as in CodeMirror's own search). */
const unquote = (s: string) => s.replace(/\\([nrt\\])/g, (_, c: string) => (c === 'n' ? String.fromCharCode(10) : c === 'r' ? String.fromCharCode(13) : c === 't' ? String.fromCharCode(9) : String.fromCharCode(92)));

/** Counts the matches of `q` in the document and finds the one the selection is on (1-based, 0 for none). */
export function countMatches(view: EditorView, q: SearchQuery): { total: number; current: number; capped: boolean } {
  if (!q.search || !q.valid) return { total: 0, current: 0, capped: false };
  const doc = view.state.doc;
  const sel = view.state.selection.main;
  let total = 0;
  let current = 0;
  const cursor = q.regexp
    ? new RegExpCursor(doc, q.search, { ignoreCase: !q.caseSensitive }, 0, doc.length)
    : new SearchCursor(doc, unquote(q.search), 0, doc.length, q.caseSensitive ? undefined : (s) => s.toLowerCase());
  const accept = (from: number, to: number) => {
    if (!q.wholeWord) return true;
    const word = (ch: string) => /[\p{L}\p{N}_]/u.test(ch);
    const before = from > 0 ? doc.sliceString(from - 1, from) : '';
    const after = to < doc.length ? doc.sliceString(to, to + 1) : '';
    return !(before && word(before) && word(doc.sliceString(from, from + 1))) && !(after && word(after) && word(doc.sliceString(to - 1, to)));
  };
  while (!cursor.next().done) {
    const { from, to } = cursor.value;
    if (from === to && q.regexp) continue;
    if (!accept(from, to)) continue;
    total++;
    if (!current && from === sel.from && to === sel.to) current = total;
    if (total >= MAX_COUNT) return { total, current, capped: true };
  }
  return { total, current, capped: false };
}

function button(label: string, title: string, onclick: () => void, cls = ''): HTMLButtonElement {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = 'find-btn ' + cls;
  b.textContent = label;
  b.title = title;
  b.setAttribute('aria-label', title);
  b.addEventListener('click', onclick);
  return b;
}

export function createFindPanel(view: EditorView): Panel {
  let query = getSearchQuery(view.state);
  const dom = document.createElement('div');
  dom.className = 'cm-find';
  dom.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      e.preventDefault();
      closeSearchPanel(view);
      view.focus();
    }
  });

  const field = document.createElement('input');
  field.name = 'search';
  field.className = 'find-input';
  field.placeholder = t('find.search');
  field.setAttribute('aria-label', t('find.search'));
  field.setAttribute('main-field', 'true');
  field.spellcheck = false;
  const replace = document.createElement('input');
  replace.name = 'replace';
  replace.className = 'find-input';
  replace.placeholder = t('find.replace');
  replace.setAttribute('aria-label', t('find.replace'));
  replace.spellcheck = false;

  const toggles = { caseSensitive: false, regexp: false, wholeWord: false };
  const mkToggle = (key: keyof typeof toggles, text: string, title: string) => {
    const b = button(text, title, () => {
      toggles[key] = !toggles[key];
      commit();
    }, 'toggle');
    b.setAttribute('aria-pressed', 'false');
    return b;
  };
  const bCase = mkToggle('caseSensitive', 'Aa', t('find.matchCase'));
  const bRe = mkToggle('regexp', '.*', t('find.regex'));
  const bWord = mkToggle('wholeWord', 'ab', t('find.wholeWord'));
  const count = document.createElement('span');
  count.className = 'find-count';
  count.setAttribute('aria-live', 'polite');

  const commit = () => {
    const q = new SearchQuery({ search: field.value, replace: replace.value, caseSensitive: toggles.caseSensitive, regexp: toggles.regexp, wholeWord: toggles.wholeWord });
    if (!q.eq(getSearchQuery(view.state))) view.dispatch({ effects: setSearchQuery.of(q) });
    sync(q);
  };

  const sync = (q: SearchQuery) => {
    query = q;
    for (const [k, b] of [['caseSensitive', bCase], ['regexp', bRe], ['wholeWord', bWord]] as const) {
      toggles[k] = q[k];
      b.classList.toggle('on', q[k]);
      b.setAttribute('aria-pressed', String(q[k]));
    }
    field.classList.toggle('invalid', !!q.search && !q.valid);
    const c = countMatches(view, q);
    count.textContent = !q.search ? '' : !q.valid ? t('find.invalid') : c.total === 0 ? t('find.none') : c.current ? t('find.countOf', { n: c.current, total: c.total + (c.capped ? '+' : '') }) : t('find.count', { total: c.total + (c.capped ? '+' : '') });
  };

  field.addEventListener('input', commit);
  replace.addEventListener('input', commit);
  field.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      (e.shiftKey ? findPrevious : findNext)(view);
    }
  });
  replace.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      replaceNext(view);
    }
  });

  const prev = button('↑', t('find.prev'), () => findPrevious(view));
  const next = button('↓', t('find.next'), () => findNext(view));
  const close = button('×', t('find.close'), () => (closeSearchPanel(view), view.focus()), 'close');
  const bReplace = button(t('find.replaceOne'), t('find.replaceOne'), () => replaceNext(view), 'text');
  const bAll = button(t('find.replaceAll'), t('find.replaceAll'), () => replaceAll(view), 'text');

  const row1 = document.createElement('div');
  row1.className = 'find-row';
  row1.append(field, bCase, bRe, bWord, count, prev, next, close);
  const row2 = document.createElement('div');
  row2.className = 'find-row replace-row';
  row2.append(replace, bReplace, bAll);
  dom.append(row1, row2);

  const readOnly = () => view.state.readOnly;
  const applyReadOnly = () => {
    row2.style.display = readOnly() ? 'none' : '';
  };
  applyReadOnly();
  field.value = query.search;
  replace.value = query.replace;
  sync(query);

  return {
    dom,
    top: true,
    mount() {
      field.focus();
      field.select();
    },
    update(u: ViewUpdate) {
      const q = getSearchQuery(u.state);
      if (!q.eq(query) || u.docChanged || u.selectionSet) {
        if (!q.eq(query)) {
          field.value = q.search;
          replace.value = q.replace;
        }
        sync(q);
      }
      applyReadOnly();
    },
  };
}

/** The search extension with the bar above. */
export const findExtension = () => search({ top: true, createPanel: createFindPanel });
