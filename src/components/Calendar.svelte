<script lang="ts">
  import { api } from '../api';
  import { i18n, t } from '../i18n/index.svelte';
  import { dayAndMonth, fromIso, monthGrid, monthName, shiftMonth, toIso, weekdayNames } from '../lib/calendar';
  import { join } from '../lib/paths';
  import * as ops from '../state/ops';
  import { vault } from '../state/vault.svelte';
  import Icon from './Icon.svelte';

  const today = () => toIso(new Date());
  let view = $state((() => ({ year: new Date().getFullYear(), month0: new Date().getMonth() }))());
  let todayIso = $state(today());

  const s = $derived(vault.settings);
  const grid = $derived(monthGrid(view.year, view.month0, s.weekStart));
  const names = $derived(weekdayNames(i18n.lang, s.weekStart));
  const title = $derived(`${monthName(i18n.lang, view.month0)} ${view.year}`);

  // The note name each visible day and week would have, to find the ones that exist.
  let dailyNames = $state<Record<string, string>>({});
  let weeklyNames = $state<Record<string, string>>({});
  $effect(() => {
    const dates = grid.flatMap((w) => w.days.map((d) => d.date));
    const mondays = grid.map((w) => w.monday);
    const lang = i18n.lang;
    const df = s.dailyFormat;
    const wf = s.weeklyFormat;
    let live = true;
    void api.formatDates(df, lang, dates).then((r) => live && (dailyNames = Object.fromEntries(dates.map((d, i) => [d, r[i]]))));
    void api.formatDates(wf, lang, mondays).then((r) => live && (weeklyNames = Object.fromEntries(mondays.map((d, i) => [d, r[i]]))));
    return () => {
      live = false;
    };
  });

  const fileSet = $derived(new Set(vault.files));
  const notePath = (folder: string, name: string) => join(folder.trim().replace(/^\/+|\/+$/g, ''), name + '.md');
  const dailyPath = (date: string) => (dailyNames[date] ? notePath(s.dailyFolder, dailyNames[date]) : '');
  const weeklyPath = (monday: string) => (weeklyNames[monday] ? notePath(s.weeklyFolder, weeklyNames[monday]) : '');

  // Days on which a note was changed (the file's modified time), for the second, muted dot.
  const touched = $derived.by(() => {
    const out = new Set<string>();
    if (!s.calendarModified) return out;
    for (const e of vault.entries) if (!e.dir && e.path.endsWith('.md')) out.add(toIso(new Date(e.mtime)));
    return out;
  });

  const hasDaily = (date: string) => fileSet.has(dailyPath(date));
  const hasWeekly = (monday: string) => fileSet.has(weeklyPath(monday));

  function go(delta: number) {
    view = shiftMonth(view.year, view.month0, delta);
  }
  function goToday() {
    todayIso = today();
    const d = new Date();
    view = { year: d.getFullYear(), month0: d.getMonth() };
  }

  // The first line of the note, shown when the pointer rests on a day.
  let tips = $state<Record<string, string>>({});
  async function tip(path: string, key: string) {
    if (!path || !fileSet.has(path) || tips[key] !== undefined) return;
    try {
      const r = await api.read(path);
      const body = r.text.replace(/^---\r?\n[\s\S]*?\r?\n---\r?\n?/, '');
      const line = body.split('\n').map((l) => l.replace(/^#+\s*/, '').trim()).find((l) => l) ?? '';
      tips[key] = line.slice(0, 120);
    } catch {
      tips[key] = '';
    }
  }
  const longDate = (date: string) => dayAndMonth(i18n.lang, fromIso(date));
  const dayTitle = (date: string) => (tips[date] ? `${longDate(date)}\n${tips[date]}` : longDate(date));
</script>

<div class="cal" aria-label={t('cal.label')}>
  <div class="cal-head">
    <button class="icon-btn" title={t('cal.prev')} aria-label={t('cal.prev')} onclick={() => go(-1)}><Icon name="chevronLeft" size={15} /></button>
    <div class="cal-title">{title}</div>
    <button class="btn small" onclick={goToday}>{t('cal.today')}</button>
    <button class="icon-btn" title={t('cal.next')} aria-label={t('cal.next')} onclick={() => go(1)}><Icon name="chevronRight" size={15} /></button>
  </div>
  <div class="cal-grid">
    <div class="cal-wk head" title={t('cal.week')}>{t('cal.weekShort')}</div>
    {#each names as n, i (i)}<div class="cal-dow">{n}</div>{/each}
    {#each grid as w (w.monday)}
      <button class="cal-wk" class:has={hasWeekly(w.monday)} title={t('cal.openWeek', { week: w.week })} aria-label={t('cal.openWeek', { week: w.week })} onmouseenter={() => void tip(weeklyPath(w.monday), w.monday + 'w')} onclick={() => void ops.openWeekly(w.monday)}>{w.week}</button>
      {#each w.days as d (d.date)}
        <button
          class="cal-day"
          class:out={!d.inMonth}
          class:today={d.date === todayIso}
          title={dayTitle(d.date)}
          aria-label={longDate(d.date)}
          onmouseenter={() => void tip(dailyPath(d.date), d.date)}
          onclick={() => void ops.openDaily(d.date)}
        >
          <span class="cal-num">{d.day}</span>
          <span class="cal-dots"><i class="dot" class:on={hasDaily(d.date)}></i><i class="dot soft" class:on={touched.has(d.date)}></i></span>
        </button>
      {/each}
    {/each}
  </div>
  <div class="cal-legend muted-text"><i class="dot on"></i>{t('cal.legendDaily')}<i class="dot soft on"></i>{t('cal.legendTouched')}</div>
</div>
