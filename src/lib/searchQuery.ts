// The vault-search toggles "regular expression" and "whole word" are applied by rewriting the query into the operators the
// Rust search already has: a plain term becomes `/regex/`. Operators (`path:`, `tag:`, `file:`, `line:`), exclusions and
// quoted phrases keep their meaning.

const escapeRe = (s: string) => s.replace(/[.*+?^${}()|[\]\\/]/g, '\\$&');

/** Splits on spaces outside quotes, `/…/` and `(…)`. */
function tokens(q: string): string[] {
  const out: string[] = [];
  let cur = '';
  let quote = false;
  let slash = false;
  let paren = 0;
  for (const ch of q) {
    if (ch === '"' && !slash) quote = !quote;
    else if (ch === '/' && !quote && (cur === '' || cur === '-')) slash = true;
    else if (ch === '/' && slash) slash = false;
    else if (ch === '(' && !quote && !slash) paren++;
    else if (ch === ')' && !quote && !slash && paren > 0) paren--;
    if (/\s/.test(ch) && !quote && !slash && paren === 0) {
      if (cur) out.push(cur);
      cur = '';
    } else cur += ch;
  }
  if (cur) out.push(cur);
  return out;
}

const isOperator = (t: string) => /^-?(path|file|tag|line):/i.test(t);

export interface SearchToggles {
  regex: boolean;
  word: boolean;
}

export function buildQuery(q: string, o: SearchToggles): string {
  if (!o.regex && !o.word) return q;
  return tokens(q)
    .map((tok) => {
      if (isOperator(tok)) return tok;
      const neg = tok.startsWith('-');
      let body = neg ? tok.slice(1) : tok;
      if (!body) return tok;
      if (body.startsWith('/') && body.endsWith('/') && body.length > 2) body = body.slice(1, -1);
      else if (body.startsWith('"') && body.endsWith('"') && body.length > 2) body = o.regex ? body.slice(1, -1) : escapeRe(body.slice(1, -1));
      else if (!o.regex) body = escapeRe(body);
      if (o.word) body = `\\b(?:${body})\\b`;
      // A space inside a `/…/` term would end it: write it as `\s`.
      return `${neg ? '-' : ''}/${body.replace(/ /g, '\\s')}/`;
    })
    .join(' ');
}
