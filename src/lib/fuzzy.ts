// Small fuzzy matcher for the quick switcher and the pickers: every query character must appear in order.
// Scores favour consecutive runs, word starts, the file-name part of a path and short candidates.

export interface FuzzyHit {
  score: number;
  /** Indices of the matched characters in the candidate. */
  positions: number[];
}

const isBoundary = (s: string, i: number) => i === 0 || /[\s/\-_.()[\]]/.test(s[i - 1]);

export function fuzzy(query: string, text: string): FuzzyHit | null {
  const q = query.toLowerCase().replace(/\s+/g, '');
  if (!q) return { score: 0, positions: [] };
  const t = text.toLowerCase();
  const nameStart = text.lastIndexOf('/') + 1;
  // An exact substring is the best possible kind of match.
  const sub = t.indexOf(q);
  if (sub >= 0) {
    const positions = Array.from({ length: q.length }, (_, i) => sub + i);
    let score = 1000 - sub - text.length * 0.1;
    if (isBoundary(text, sub)) score += 60;
    if (sub >= nameStart) score += 40;
    return { score, positions };
  }
  const positions: number[] = [];
  let ti = 0;
  let score = 0;
  let prev = -2;
  for (const ch of q) {
    const found = t.indexOf(ch, ti);
    if (found < 0) return null;
    positions.push(found);
    score += 10;
    if (found === prev + 1) score += 15;
    if (isBoundary(text, found)) score += 12;
    score -= Math.min(found - ti, 8) * 0.5;
    prev = found;
    ti = found + 1;
  }
  if (positions[0] >= nameStart) score += 20;
  score -= text.length * 0.1;
  return { score, positions };
}

export interface Ranked<T> {
  item: T;
  hit: FuzzyHit;
}

/** Items that match, best first. Stable for equal scores. */
export function rank<T>(query: string, items: T[], key: (t: T) => string, limit = 200): Ranked<T>[] {
  const out: Ranked<T>[] = [];
  for (const item of items) {
    const hit = fuzzy(query, key(item));
    if (hit) out.push({ item, hit });
  }
  if (query.trim()) out.sort((a, b) => b.hit.score - a.hit.score);
  return out.slice(0, limit);
}
