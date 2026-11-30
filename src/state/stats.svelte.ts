// Words written per day, for the start page's heat map. Kept in `.notora/stats.json` of the vault and updated
// when a note is saved: the words added since the note was opened or last saved count for today. Nothing is
// derived from git or from file times.

import { api } from '../api';
import { findFrontmatter } from '../lib/properties';
import type { WritingStats } from '../types';

export function countWords(text: string): number {
  const fm = findFrontmatter(text);
  const body = fm ? text.slice(fm.to) : text;
  const m = body.match(/\S+/g);
  return m ? m.length : 0;
}

export const dayKey = (d = new Date()) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

class WritingStore {
  data = $state<WritingStats>({ days: {}, words: {} });
  private timer: ReturnType<typeof setTimeout> | null = null;
  private loaded = false;

  async load() {
    this.loaded = false;
    try {
      const text = await api.stateRead('stats.json');
      const j = text ? (JSON.parse(text) as Partial<WritingStats>) : null;
      this.data = { days: { ...(j?.days ?? {}) }, words: {} };
    } catch {
      this.data = { days: {}, words: {} };
    }
    this.loaded = true;
  }

  /** A note was opened: what it holds now is the starting point. */
  baseline(path: string, text: string) {
    this.data.words[path] = countWords(text);
  }

  /** A note was saved: add the words that were not there before to today. */
  record(path: string, text: string, today = dayKey()) {
    if (!this.loaded) return;
    const words = countWords(text);
    const prev = this.data.words[path] ?? words;
    if (words > prev) {
      this.data.days[today] = (this.data.days[today] ?? 0) + (words - prev);
      this.saveSoon();
    }
    this.data.words[path] = words;
  }

  rename(from: string, to: string) {
    const fix = (p: string) => (p === from ? to : p.startsWith(from + '/') ? to + p.slice(from.length) : p);
    for (const k of Object.keys(this.data.words)) {
      const n = fix(k);
      if (n !== k) {
        this.data.words[n] = this.data.words[k];
        delete this.data.words[k];
      }
    }
  }

  private saveSoon() {
    if (this.timer) clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.saveNow(), 5000);
  }

  async saveNow() {
    if (this.timer) clearTimeout(this.timer);
    this.timer = null;
    if (!this.loaded) return;
    try {
      await api.stateWrite('stats.json', JSON.stringify({ days: $state.snapshot(this.data.days) }));
    } catch {
      // Read-only vault: the numbers stay in memory.
    }
  }

  /** Words added today and in the last `n` days, for a quick look. */
  total(): number {
    return Object.values(this.data.days).reduce((a, b) => a + b, 0);
  }
}

export const writing = new WritingStore();
