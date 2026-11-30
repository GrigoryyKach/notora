// The start page: which widgets it shows and in what order (saved per vault in `.notora/startpage.json`),
// and the numbers the widgets draw.

import { api } from '../api';
import type { StartLayout, StartStats, WidgetState, WidgetType } from '../types';
import { vault } from './vault.svelte';

export const WIDGET_TYPES: WidgetType[] = ['stats', 'today', 'random', 'heatmap', 'recent', 'created', 'tasks', 'tags', 'orphans', 'unresolved', 'pinned'];

const DEFAULT_SIZES: Record<WidgetType, 1 | 2 | 3> = {
  stats: 1, today: 1, random: 1, heatmap: 3, recent: 1, created: 1, tasks: 1, tags: 1, orphans: 1, unresolved: 1, pinned: 1,
};

export function defaultLayout(): StartLayout {
  return { widgets: WIDGET_TYPES.map((type) => ({ id: type, type, size: DEFAULT_SIZES[type] })) };
}

/** A stored layout made safe: unknown types and repeats dropped, sizes clamped. */
export function cleanLayout(stored: unknown): StartLayout {
  const list = (stored as { widgets?: unknown } | null)?.widgets;
  if (!Array.isArray(list)) return defaultLayout();
  const seen = new Set<string>();
  const widgets: WidgetState[] = [];
  for (const w of list as Partial<WidgetState>[]) {
    if (!w || !WIDGET_TYPES.includes(w.type as WidgetType) || seen.has(w.type as string)) continue;
    seen.add(w.type as string);
    const size = w.size === 2 || w.size === 3 ? w.size : 1;
    widgets.push({ id: w.type as string, type: w.type as WidgetType, size });
  }
  return { widgets };
}

class StartPage {
  layout = $state<StartLayout>(defaultLayout());
  editing = $state(false);
  stats = $state<StartStats | null>(null);
  loading = $state(false);

  async load() {
    try {
      const text = await api.stateRead('startpage.json');
      this.layout = cleanLayout(text ? JSON.parse(text) : null);
    } catch {
      this.layout = defaultLayout();
    }
    this.editing = false;
    this.stats = null;
  }

  async refresh() {
    if (!vault.info) return;
    this.loading = true;
    try {
      this.stats = await api.startStats();
    } catch {
      this.stats = null;
    } finally {
      this.loading = false;
    }
  }

  private async save() {
    try {
      await api.stateWrite('startpage.json', JSON.stringify($state.snapshot(this.layout), null, 2));
    } catch {
      // Read-only vault.
    }
  }

  has(type: WidgetType) {
    return this.layout.widgets.some((w) => w.type === type);
  }

  add(type: WidgetType) {
    if (this.has(type)) return;
    this.layout.widgets.push({ id: type, type, size: DEFAULT_SIZES[type] });
    void this.save();
  }

  remove(type: WidgetType) {
    this.layout.widgets = this.layout.widgets.filter((w) => w.type !== type);
    void this.save();
  }

  setSize(type: WidgetType, size: 1 | 2 | 3) {
    const w = this.layout.widgets.find((x) => x.type === type);
    if (w) w.size = size;
    void this.save();
  }

  /** Moves a widget to the place of another one (drag and drop) or by one step (the buttons in Settings). */
  move(type: WidgetType, toIndex: number) {
    const from = this.layout.widgets.findIndex((w) => w.type === type);
    if (from < 0) return;
    const to = Math.max(0, Math.min(this.layout.widgets.length - 1, toIndex));
    if (to === from) return;
    const copy = [...this.layout.widgets];
    const [w] = copy.splice(from, 1);
    copy.splice(to, 0, w);
    this.layout.widgets = copy;
    void this.save();
  }

  reset() {
    this.layout = defaultLayout();
    void this.save();
  }
}

export const startPage = new StartPage();
