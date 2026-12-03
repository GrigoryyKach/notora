<script lang="ts">
  import { api } from '../api';
  import { goToLine } from '../editor/actions';
  import { t } from '../i18n/index.svelte';
  import { basename, isMd, stemOf } from '../lib/paths';
  import { bridge } from '../state/bridge.svelte';
  import { docs } from '../state/docs.svelte';
  import * as ops from '../state/ops';
  import { ui } from '../state/ui.svelte';
  import { vault } from '../state/vault.svelte';
  import { ws } from '../state/workspace.svelte';
  import type { Backlinks, Heading } from '../types';
  import Calendar from './Calendar.svelte';
  import Icon from './Icon.svelte';

  const tab = $derived(ws.tabs.active);
  const note = $derived(tab && tab.kind === 'note' ? tab.path : null);

  // ───────────── outline ─────────────
  let headings = $state<Heading[]>([]);
  let headingTimer: ReturnType<typeof setTimeout> | null = null;
  $effect(() => {
    const p = note;
    docs.textTick;
    docs.flag(p ?? '').rev;
    docs.flag(p ?? '').dirty;
    if (headingTimer) clearTimeout(headingTimer);
    if (!p) {
      headings = [];
      return;
    }
    // The outline follows the text as it is typed, so it is read from the editor's document, not the index.
    headingTimer = setTimeout(() => (headings = parseHeadings(docs.get(p)?.text ?? '')), 120);
  });

  function parseHeadings(text: string): Heading[] {
    const out: Heading[] = [];
    let fence: string | null = null;
    const lines = text.split('\n');
    let start = 0;
    if (lines[0]?.trim() === '---') {
      const end = lines.findIndex((l, i) => i > 0 && (l.trim() === '---' || l.trim() === '...'));
      if (end > 0) start = end + 1;
    }
    for (let i = start; i < lines.length; i++) {
      const line = lines[i].replace(/\r$/, '');
      const f = /^ {0,3}(`{3,}|~{3,})/.exec(line);
      if (fence) {
        if (f && f[1][0] === fence[0]) fence = null;
        continue;
      }
      if (f) {
        fence = f[1];
        continue;
      }
      const m = /^ {0,3}(#{1,6})\s+(.*?)\s*#*\s*$/.exec(line);
      if (m && m[2]) out.push({ level: m[1].length, text: m[2], line: i });
    }
    return out;
  }

  function gotoHeading(h: Heading) {
    bridge.run((handle) => goToLine(handle.view, h.line));
  }

  function headingMenu(e: MouseEvent, h: Heading) {
    e.preventDefault();
    if (!note) return;
    const p = note;
    ui.menu = { x: e.clientX, y: e.clientY, items: [{ label: t('outline.bookmark'), icon: 'bookmark', onclick: () => ops.addBookmark({ type: 'heading', title: h.text, path: p, heading: h.text }) }] };
  }

  // ───────────── backlinks ─────────────
  let backlinks = $state<Backlinks>({ linked: [], unlinked: [] });
  let showUnlinked = $state(false);
  $effect(() => {
    const p = note;
    vault.indexTick;
    if (!p || ws.rightTab !== 'backlinks') return;
    let live = true;
    void api.backlinks(p).then((b) => live && (backlinks = b)).catch(() => undefined);
    return () => {
      live = false;
    };
  });

  const groupBy = (list: Backlinks['linked']) => {
    const m = new Map<string, Backlinks['linked']>();
    for (const b of list) m.set(b.source, [...(m.get(b.source) ?? []), b]);
    return [...m];
  };

  // ───────────── tags ─────────────
  const tagTree = $derived.by(() => {
    type N = { name: string; full: string; count: number; kids: Map<string, N> };
    const root: N = { name: '', full: '', count: 0, kids: new Map() };
    for (const { tag, count } of vault.tags) {
      let cur = root;
      let full = '';
      for (const part of tag.split('/')) {
        full = full ? `${full}/${part}` : part;
        if (!cur.kids.has(part)) cur.kids.set(part, { name: part, full, count: 0, kids: new Map() });
        cur = cur.kids.get(part)!;
        cur.count += count;
      }
    }
    return root;
  });
  let openTags = $state(new Set<string>());
  function flatTags(n: typeof tagTree, depth = 0): { name: string; full: string; count: number; depth: number; hasKids: boolean }[] {
    const out: ReturnType<typeof flatTags> = [];
    for (const k of [...n.kids.values()].sort((a, b) => a.name.localeCompare(b.name))) {
      out.push({ name: k.name, full: k.full, count: k.count, depth, hasKids: k.kids.size > 0 });
      if (openTags.has(k.full)) out.push(...flatTags(k, depth + 1));
    }
    return out;
  }
  const tagRows = $derived(flatTags(tagTree));
  function toggleTag(full: string) {
    const next = new Set(openTags);
    if (next.has(full)) next.delete(full);
    else next.add(full);
    openTags = next;
  }

  const name = (p: string) => (isMd(p) ? stemOf(basename(p)) : basename(p));
</script>

<aside class="right-panel">
  <div class="panel-tabs" role="tablist">
    <button class="ptab" role="tab" title={t('panel.outline')} class:on={ws.rightTab === 'outline'} aria-selected={ws.rightTab === 'outline'} onclick={() => ((ws.rightTab = 'outline'), ws.saveSoon())}><Icon name="outline" size={14} /><span class="ptab-label">{t('panel.outline')}</span></button>
    <button class="ptab" role="tab" title={t('panel.backlinks')} class:on={ws.rightTab === 'backlinks'} aria-selected={ws.rightTab === 'backlinks'} onclick={() => ((ws.rightTab = 'backlinks'), ws.saveSoon())}><Icon name="link" size={14} /><span class="ptab-label">{t('panel.backlinks')}</span></button>
    <button class="ptab" role="tab" title={t('panel.tags')} class:on={ws.rightTab === 'tags'} aria-selected={ws.rightTab === 'tags'} onclick={() => ((ws.rightTab = 'tags'), ws.saveSoon())}><Icon name="tag" size={14} /><span class="ptab-label">{t('panel.tags')}</span></button>
    <button class="ptab narrow" role="tab" class:on={ws.rightTab === 'calendar'} aria-selected={ws.rightTab === 'calendar'} title={t('panel.calendar')} aria-label={t('panel.calendar')} onclick={() => ((ws.rightTab = 'calendar'), ws.saveSoon())}><Icon name="calendar" size={14} /></button>
    <button class="icon-btn collapse-btn" title={t('panel.collapse')} aria-label={t('panel.collapse')} onclick={() => (ws.rightOpen = false)}><Icon name="panelRight" size={15} /></button>
  </div>

  <div class="right-body">
    {#if ws.rightTab === 'outline'}
      {#if !note}
        <div class="muted-text pad">{t('outline.none')}</div>
      {:else if headings.length === 0}
        <div class="muted-text pad">{t('outline.empty')}</div>
      {:else}
        {#each headings as h, i (i)}
          <button class="outline-row" style:padding-left="{10 + (h.level - 1) * 14}px" onclick={() => gotoHeading(h)} oncontextmenu={(e) => headingMenu(e, h)}>
            <span class="outline-level">H{h.level}</span><span class="outline-text">{h.text}</span>
          </button>
        {/each}
      {/if}
    {:else if ws.rightTab === 'backlinks'}
      {#if !note}
        <div class="muted-text pad">{t('outline.none')}</div>
      {:else}
        <div class="bl-title">{t('backlinks.linked')} <span class="count">{backlinks.linked.length}</span></div>
        {#each groupBy(backlinks.linked) as [src, items] (src)}
          <div class="bl-file">
            <button class="bl-name" onclick={() => ops.openFile(src, { line: items[0].line })}>{name(src)}</button>
            {#each items as b, i (i)}<button class="bl-ctx" onclick={() => ops.openFile(src, { line: b.line })}>{b.context}</button>{/each}
          </div>
        {:else}
          <div class="muted-text pad">{t('backlinks.noneLinked')}</div>
        {/each}
        <button class="bl-title toggle" onclick={() => (showUnlinked = !showUnlinked)}>
          <Icon name={showUnlinked ? 'chevronDown' : 'chevronRight'} size={12} />{t('backlinks.unlinked')} <span class="count">{backlinks.unlinked.length}</span>
        </button>
        {#if showUnlinked}
          {#each groupBy(backlinks.unlinked) as [src, items] (src)}
            <div class="bl-file">
              <button class="bl-name" onclick={() => ops.openFile(src, { line: items[0].line })}>{name(src)}</button>
              {#each items as b, i (i)}<button class="bl-ctx" onclick={() => ops.openFile(src, { line: b.line })}>{b.context}</button>{/each}
            </div>
          {:else}
            <div class="muted-text pad">{t('backlinks.noneUnlinked')}</div>
          {/each}
        {/if}
      {/if}
    {:else if ws.rightTab === 'calendar'}
      <Calendar />
    {:else}
      {#each tagRows as r (r.full)}
        <div class="tag-row" style:padding-left="{8 + r.depth * 14}px">
          <button class="tag-toggle" aria-label={r.name} onclick={() => r.hasKids && toggleTag(r.full)}>{#if r.hasKids}<Icon name={openTags.has(r.full) ? 'chevronDown' : 'chevronRight'} size={12} />{/if}</button>
          <button class="tag-name" onclick={() => ops.openSearch(`tag:${r.full}`)}>#{r.name}</button>
          <span class="count">{r.count}</span>
        </div>
      {:else}
        <div class="muted-text pad">{t('tags.empty')}</div>
      {/each}
    {/if}
  </div>
</aside>
