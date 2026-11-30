<script lang="ts">
  import { onMount } from 'svelte';
  import { i18n, t, tr } from '../i18n/index.svelte';
  import { basename, stemOf } from '../lib/paths';
  import * as ops from '../state/ops';
  import { startPage, WIDGET_TYPES } from '../state/startpage.svelte';
  import { dayKey, writing } from '../state/stats.svelte';
  import { onFilesChanged } from '../state/queries';
  import { ui } from '../state/ui.svelte';
  import { vault } from '../state/vault.svelte';
  import type { Bookmark, WidgetType } from '../types';
  import Icon from './Icon.svelte';

  const stats = $derived(startPage.stats);
  const name = (p: string) => stemOf(basename(p));
  let dragType: WidgetType | null = null;
  let overType = $state<WidgetType | null>(null);
  let randomPath = $state<string | null>(null);

  onMount(() => {
    void startPage.refresh();
    let timer: ReturnType<typeof setTimeout> | null = null;
    const stop = onFilesChanged(() => {
      if (timer) clearTimeout(timer);
      timer = setTimeout(() => void startPage.refresh(), 800);
    });
    return () => {
      stop();
      if (timer) clearTimeout(timer);
    };
  });

  function pickRandom() {
    const notes = vault.notes;
    if (notes.length) randomPath = notes[Math.floor(Math.random() * notes.length)];
  }
  $effect(() => {
    if (randomPath === null && vault.notes.length) pickRandom();
  });

  const pinned = $derived.by(() => {
    const out: string[] = [];
    const walk = (l: Bookmark[]) => {
      for (const b of l) {
        if (b.type === 'file' && b.path) out.push(b.path);
        if (b.children) walk(b.children);
      }
    };
    walk(vault.bookmarks);
    return out;
  });

  // ───────────── the heat map: 26 weeks of words added per day ─────────────
  const heat = $derived.by(() => {
    const days = writing.data.days;
    const end = new Date();
    end.setHours(0, 0, 0, 0);
    const lead = (end.getDay() + 6) % 7;
    const cells: { key: string; n: number; month: string | null }[] = [];
    const weeks = 26;
    const start = new Date(end);
    start.setDate(end.getDate() - lead - (weeks - 1) * 7);
    let lastMonth = -1;
    for (let i = 0; i < weeks * 7; i++) {
      const d = new Date(start);
      d.setDate(start.getDate() + i);
      if (d > end) {
        cells.push({ key: '', n: -1, month: null });
        continue;
      }
      const key = dayKey(d);
      let month: string | null = null;
      if (i % 7 === 0 && d.getMonth() !== lastMonth) {
        lastMonth = d.getMonth();
        month = d.toLocaleString(i18n.lang, { month: 'short' });
      }
      cells.push({ key, n: days[key] ?? 0, month });
    }
    const max = Math.max(1, ...cells.map((c) => c.n));
    return { cells, max, weeks };
  });
  const level = (n: number, max: number) => (n <= 0 ? 0 : Math.min(4, 1 + Math.floor((n / max) * 3.999)));
  const streak = $derived.by(() => {
    const days = writing.data.days;
    let n = 0;
    const d = new Date();
    if (!(days[dayKey(d)] > 0)) d.setDate(d.getDate() - 1);
    while ((days[dayKey(d)] ?? 0) > 0) {
      n++;
      d.setDate(d.getDate() - 1);
    }
    return n;
  });

  const when = (ms: number) => new Date(ms).toLocaleDateString(i18n.lang, { month: 'short', day: 'numeric' });

  // ───────────── editing the layout ─────────────
  function dragStart(e: DragEvent, type: WidgetType) {
    dragType = type;
    e.dataTransfer?.setData('text/plain', type);
    if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
  }
  function drop(e: DragEvent, target: WidgetType) {
    e.preventDefault();
    const from = dragType;
    dragType = null;
    overType = null;
    if (!from || from === target) return;
    startPage.move(from, startPage.layout.widgets.findIndex((w) => w.type === target));
  }
  function addMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const missing = WIDGET_TYPES.filter((w) => !startPage.has(w));
    ui.menu = {
      x: r.left,
      y: r.bottom + 2,
      items: missing.length
        ? missing.map((w) => ({ label: tr('widget.' + w), onclick: () => startPage.add(w) }))
        : [{ label: t('start.allShown'), disabled: true }],
    };
  }
</script>

<div class="start" data-start-ready={stats ? 'true' : 'false'}>
  <div class="start-col">
    <header class="start-head">
      <div>
        <h1>{vault.info?.name}</h1>
        <p class="muted-text">{t('start.subtitle')}</p>
      </div>
      <div class="start-actions">
        {#if startPage.editing}
          <button class="btn small" onclick={addMenu}><Icon name="plus" size={13} />{t('start.addWidget')}</button>
          <button class="btn small" onclick={() => startPage.reset()}>{t('start.reset')}</button>
          <button class="btn primary small" onclick={() => (startPage.editing = false)}><Icon name="check" size={13} />{t('start.done')}</button>
        {:else}
          <button class="btn small" onclick={() => (startPage.editing = true)}><Icon name="edit" size={13} />{t('start.edit')}</button>
        {/if}
      </div>
    </header>

    <div class="widgets" class:editing={startPage.editing}>
      {#each startPage.layout.widgets as w (w.type)}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <section
          class="widget"
          class:over={overType === w.type}
          style:grid-column="span {w.size}"
          aria-label={tr('widget.' + w.type)}
          draggable={startPage.editing}
          ondragstart={(e) => dragStart(e, w.type)}
          ondragover={(e) => {
            if (!startPage.editing) return;
            e.preventDefault();
            overType = w.type;
          }}
          ondragleave={() => (overType = null)}
          ondrop={(e) => drop(e, w.type)}
        >
          <div class="widget-head">
            {#if startPage.editing}<span class="grip" aria-hidden="true"><Icon name="grip" size={14} /></span>{/if}
            <h2>{tr('widget.' + w.type)}</h2>
            {#if startPage.editing}
              <div class="widget-tools">
                {#each [1, 2, 3] as s (s)}
                  <button class="icon-btn small-sq" class:on={w.size === s} aria-pressed={w.size === s} title={t('start.size', { n: s })} aria-label={t('start.size', { n: s })} onclick={() => startPage.setSize(w.type, s as 1 | 2 | 3)}>{s}</button>
                {/each}
                <button class="icon-btn small-sq" title={t('start.remove')} aria-label={t('start.remove')} onclick={() => startPage.remove(w.type)}><Icon name="x" size={12} /></button>
              </div>
            {/if}
          </div>

          <div class="widget-body">
            {#if w.type === 'stats'}
              <div class="big-num">{stats?.notes ?? '–'}</div>
              <div class="muted-text">{t('start.notes')}</div>
              <div class="big-num small">{stats ? stats.words.toLocaleString(i18n.lang) : '–'}</div>
              <div class="muted-text">{t('start.words')}</div>
              <div class="muted-text mt">{t('start.written', { n: writing.total().toLocaleString(i18n.lang) })}</div>
            {:else if w.type === 'today'}
              <p class="muted-text">{new Date().toLocaleDateString(i18n.lang, { weekday: 'long', day: 'numeric', month: 'long' })}</p>
              <button class="btn primary small" onclick={() => void ops.openDaily()}><Icon name="today" size={13} />{t('start.openToday')}</button>
            {:else if w.type === 'random'}
              {#if randomPath}
                <button class="link-row big" onclick={() => ops.openFile(randomPath!)}>{name(randomPath)}</button>
                <div class="muted-text">{randomPath.includes('/') ? randomPath.slice(0, randomPath.lastIndexOf('/')) : t('tree.root')}</div>
              {:else}
                <div class="muted-text">{t('start.noNotes')}</div>
              {/if}
              <button class="btn small mt" onclick={pickRandom}><Icon name="refresh" size={13} />{t('start.another')}</button>
            {:else if w.type === 'heatmap'}
              <div class="heat-wrap">
                <div class="heat-months" style:grid-template-columns="repeat({heat.weeks}, 14px)">
                  {#each Array.from({ length: heat.weeks }, (_, i) => heat.cells[i * 7]) as c, i (i)}<span>{c.month ?? ''}</span>{/each}
                </div>
                <div class="heat" style:grid-template-columns="repeat({heat.weeks}, 14px)" role="img" aria-label={t('start.heatLabel')}>
                  {#each heat.cells as c, i (i)}
                    <span class="heat-cell lv{c.n < 0 ? 'x' : level(c.n, heat.max)}" title={c.key ? t('start.heatDay', { day: c.key, n: c.n }) : ''}></span>
                  {/each}
                </div>
              </div>
              <div class="muted-text mt">{t('start.streak', { n: streak })}</div>
            {:else if w.type === 'recent'}
              {#each stats?.recent ?? [] as r (r.path)}
                <button class="link-row" onclick={() => ops.openFile(r.path)}><span class="lr-name">{name(r.path)}</span><span class="lr-meta">{when(r.time)}</span></button>
              {:else}<div class="muted-text">{t('start.nothing')}</div>{/each}
            {:else if w.type === 'created'}
              <div class="big-num small">{stats?.createdWeek ?? '–'}</div>
              <div class="muted-text">{t('start.createdWeek')}</div>
              {#each stats?.createdRecent.slice(0, 5) ?? [] as r (r.path)}
                <button class="link-row" onclick={() => ops.openFile(r.path)}><span class="lr-name">{name(r.path)}</span><span class="lr-meta">{when(r.time)}</span></button>
              {/each}
            {:else if w.type === 'tasks'}
              <div class="big-num small">{stats?.tasksOpen ?? '–'}</div>
              <div class="muted-text">{t('start.tasksOpen')}</div>
              {#each stats?.tasksDue ?? [] as d, i (i)}
                <button class="link-row" onclick={() => ops.openFile(d.path, { line: d.line })}><span class="lr-name">{d.text.replace(/\s*[[(]due::[^\])]*[\])]/, '')}</span><span class="lr-meta" class:late={d.overdue}>{d.due}</span></button>
              {/each}
            {:else if w.type === 'tags'}
              <div class="tag-cloud">
                {#each stats?.topTags ?? [] as [tag, n] (tag)}
                  <button class="chip" onclick={() => ops.openSearch(`tag:${tag}`)}>#{tag} <span class="chip-n">{n}</span></button>
                {:else}<div class="muted-text">{t('tags.empty')}</div>{/each}
              </div>
            {:else if w.type === 'orphans'}
              <div class="big-num small">{stats?.orphanCount ?? '–'}</div>
              <div class="muted-text">{t('start.orphans')}</div>
              {#each stats?.orphans.slice(0, 6) ?? [] as p (p)}
                <button class="link-row" onclick={() => ops.openFile(p)}><span class="lr-name">{name(p)}</span></button>
              {/each}
            {:else if w.type === 'unresolved'}
              <div class="big-num small">{stats?.unresolvedCount ?? '–'}</div>
              <div class="muted-text">{t('start.unresolved')}</div>
              {#each stats?.unresolved.slice(0, 6) ?? [] as u, i (i)}
                <button class="link-row" onclick={() => ops.openFile(u.source)}><span class="lr-name">{u.target}</span><span class="lr-meta">{name(u.source)}</span></button>
              {/each}
            {:else if w.type === 'pinned'}
              {#each pinned as p (p)}
                <button class="link-row" onclick={() => ops.openFile(p)}><span class="lr-name">{name(p)}</span></button>
              {:else}<div class="muted-text">{t('start.noPinned')}</div>{/each}
            {/if}
          </div>
        </section>
      {/each}
      {#if startPage.layout.widgets.length === 0}<div class="muted-text pad">{t('start.empty')}</div>{/if}
    </div>
  </div>
</div>
