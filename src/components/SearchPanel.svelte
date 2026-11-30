<script lang="ts">
  import { api } from '../api';
  import { t } from '../i18n/index.svelte';
  import { buildQuery } from '../lib/searchQuery';
  import { basename, dirname, isMd, stemOf } from '../lib/paths';
  import * as ops from '../state/ops';
  import { ui } from '../state/ui.svelte';
  import { vault } from '../state/vault.svelte';
  import type { FileResult, SearchResult } from '../types';
  import Icon from './Icon.svelte';

  let input: HTMLInputElement | undefined = $state();
  let matchCase = $state(false);
  let useRegex = $state(false);
  let wholeWord = $state(false);
  let result = $state<SearchResult | null>(null);
  let busy = $state(false);
  let collapsed = $state(new Set<string>());
  let timer: ReturnType<typeof setTimeout> | null = null;
  let seq = 0;

  $effect(() => {
    ui.searchFocusTick;
    queueMicrotask(() => {
      input?.focus();
      input?.setSelectionRange(input.value.length, input.value.length);
    });
  });

  // Search as you type, after a short pause. Results of an older query are dropped.
  $effect(() => {
    const q = ui.searchQuery;
    const mc = matchCase;
    const rx = useRegex;
    const ww = wholeWord;
    vault.indexTick;
    if (timer) clearTimeout(timer);
    if (!q.trim()) {
      result = null;
      return;
    }
    timer = setTimeout(async () => {
      const mine = ++seq;
      busy = true;
      try {
        const r = await api.search(buildQuery(q, { regex: rx, word: ww }), mc);
        if (mine === seq) result = r;
      } catch (e) {
        if (mine === seq) result = { files: [], totalFiles: 0, totalMatches: 0, truncated: false, ms: 0, error: String(e) };
      } finally {
        if (mine === seq) busy = false;
      }
    }, 120);
  });

  function toggle(path: string) {
    const next = new Set(collapsed);
    if (next.has(path)) next.delete(path);
    else next.add(path);
    collapsed = next;
  }

  function segments(text: string, ranges: [number, number][]): { text: string; hit: boolean }[] {
    const chars = [...text];
    const out: { text: string; hit: boolean }[] = [];
    let pos = 0;
    for (const [a, b] of [...ranges].sort((x, y) => x[0] - y[0])) {
      if (a < pos) continue;
      if (a > pos) out.push({ text: chars.slice(pos, a).join(''), hit: false });
      out.push({ text: chars.slice(a, b).join(''), hit: true });
      pos = b;
    }
    if (pos < chars.length) out.push({ text: chars.slice(pos).join(''), hit: false });
    return out;
  }

  const labelOf = (f: FileResult) => (isMd(f.path) ? stemOf(basename(f.path)) : basename(f.path));

  const hints = ['"phrase"', '-word', 'path:', 'file:', 'tag:', 'line:', '/regex/'];
</script>

<div class="search-panel">
  <div class="search-box">
    <Icon name="search" size={14} />
    <input
      class="search-input"
      bind:this={input}
      bind:value={ui.searchQuery}
      placeholder={t('search.placeholder')}
      spellcheck="false"
      onkeydown={(e) => {
        if (e.key === 'Escape') ui.searchOpen = false;
      }}
    />
    {#if ui.searchQuery}<button class="icon-btn" aria-label={t('search.clear')} title={t('search.clear')} onclick={() => ((ui.searchQuery = ''), input?.focus())}><Icon name="x" size={12} /></button>{/if}
    {#if ui.searchQuery.trim()}<button class="icon-btn" title={t('search.bookmark')} aria-label={t('search.bookmark')} onclick={() => ops.addBookmark({ type: 'search', title: ui.searchQuery.trim(), query: ui.searchQuery.trim() })}><Icon name="bookmark" size={12} /></button>{/if}
    <button class="icon-btn case" class:on={matchCase} aria-pressed={matchCase} title={t('search.matchCase')} aria-label={t('search.matchCase')} onclick={() => (matchCase = !matchCase)}>Aa</button>
    <button class="icon-btn case" class:on={wholeWord} aria-pressed={wholeWord} title={t('search.wholeWord')} aria-label={t('search.wholeWord')} onclick={() => (wholeWord = !wholeWord)}>ab</button>
    <button class="icon-btn case" class:on={useRegex} aria-pressed={useRegex} title={t('search.regex')} aria-label={t('search.regex')} onclick={() => (useRegex = !useRegex)}>.*</button>
  </div>
  <div class="search-body">
    {#if !ui.searchQuery.trim()}
      <div class="search-help">
        <div class="hint-title">{t('search.operators')}</div>
        <div class="chips">
          {#each hints as h (h)}
            <button class="chip" onclick={() => ((ui.searchQuery = (ui.searchQuery + ' ' + h).trimStart()), input?.focus())}>{h}</button>
          {/each}
        </div>
        <p class="muted-text">{t('search.help')}</p>
      </div>
    {:else if result?.error}
      <div class="search-error">{t('search.badQuery')}</div>
    {:else if result}
      <div class="search-summary">
        {t('search.summary', { matches: result.totalMatches, files: result.totalFiles, ms: result.ms })}{result.truncated ? ' ' + t('search.truncated') : ''}
      </div>
      {#each result.files as f (f.path)}
        <div class="res-file">
          <button class="res-head" onclick={() => toggle(f.path)}>
            <Icon name={collapsed.has(f.path) ? 'chevronRight' : 'chevronDown'} size={12} />
            <span class="res-name">{labelOf(f)}</span>
            {#if dirname(f.path)}<span class="res-dir">{dirname(f.path)}</span>{/if}
            <span class="res-count">{f.count || ''}</span>
          </button>
          {#if !collapsed.has(f.path)}
            {#if f.hits.length === 0}
              <button class="res-hit" onclick={() => ops.openFile(f.path)}><span class="res-line-text muted-text">{t('search.nameMatch')}</span></button>
            {/if}
            {#each f.hits as h (h.line)}
              <button class="res-hit" onclick={() => ops.openFile(f.path, { line: h.line })}>
                <span class="res-line">{h.line + 1}</span>
                <span class="res-line-text">{#each segments(h.text, h.ranges) as s}{#if s.hit}<mark>{s.text}</mark>{:else}{s.text}{/if}{/each}</span>
              </button>
            {/each}
          {/if}
        </div>
      {:else}
        <div class="muted-text pad">{t('search.none')}</div>
      {/each}
    {:else if busy}
      <div class="muted-text pad">{t('search.searching')}</div>
    {/if}
  </div>
</div>
