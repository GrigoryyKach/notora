<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import { START_PATH, basename, kindOf, labelOf as labelName } from '../lib/paths';
  import { bridge } from '../state/bridge.svelte';
  import { docs } from '../state/docs.svelte';
  import * as ops from '../state/ops';
  import { ui, type MenuItem } from '../state/ui.svelte';
  import { vault } from '../state/vault.svelte';
  import { ws } from '../state/workspace.svelte';
  import type { TabState, ViewMode } from '../types';
  import Icon from './Icon.svelte';
  import { openSearchPanel } from '@codemirror/search';

  const tabs = $derived(ws.tabs.tabs);
  const active = $derived(ws.tabs.active);

  let dragId: string | null = null;
  let overIndex = $state<number | null>(null);
  let overSide = $state<'before' | 'after'>('before');

  const labelOf = (p: string) => (p === START_PATH ? t('start.tab') : labelName(basename(p)));
  const iconOf = (p: string) => (p === START_PATH ? 'star' : p.endsWith('.base') ? 'list' : kindOf(p) === 'canvas' ? 'canvas' : kindOf(p) === 'board' ? 'board' : kindOf(p) === 'note' ? 'fileText' : kindOf(p) === 'image' ? 'image' : 'fileCode');

  function close(tab: TabState) {
    const path = tab.path;
    if (ws.tabs.close(tab.id)) {
      if (!ws.tabs.find(path)) void docs.release(path);
    }
  }

  function closeMany(fn: () => void, before: string[]) {
    fn();
    for (const p of before) if (!ws.tabs.find(p)) void docs.release(p);
  }

  function tabMenu(e: MouseEvent, tab: TabState) {
    e.preventDefault();
    const items: MenuItem[] = [
      { label: t('tabs.close'), icon: 'x', hint: 'Ctrl+W', disabled: tab.pinned, onclick: () => close(tab) },
      { label: t('tabs.closeOthers'), onclick: () => closeMany(() => ws.tabs.closeOthers(tab.id), tabs.map((x) => x.path)) },
      { label: t('tabs.closeRight'), onclick: () => closeMany(() => ws.tabs.closeRight(tab.id), tabs.map((x) => x.path)) },
      { separator: true },
      { label: tab.pinned ? t('tabs.unpin') : t('tabs.pin'), icon: 'pin', onclick: () => ws.tabs.togglePin(tab.id) },
      { label: t('menu.reveal'), icon: 'files', onclick: () => ops.revealInTree(tab.path) },
      { label: t('menu.explorer'), icon: 'external', onclick: () => void ops.showInExplorer(tab.path) },
    ];
    ui.menu = { x: e.clientX, y: e.clientY, items };
  }

  function dragStart(e: DragEvent, tab: TabState) {
    dragId = tab.id;
    e.dataTransfer?.setData('text/plain', tab.path);
    if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
  }

  function dragOver(e: DragEvent, i: number) {
    if (!dragId) return;
    e.preventDefault();
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    overIndex = i;
    overSide = e.clientX < r.left + r.width / 2 ? 'before' : 'after';
  }

  function drop(e: DragEvent) {
    e.preventDefault();
    if (dragId && overIndex !== null) {
      const from = tabs.findIndex((x) => x.id === dragId);
      let to = overIndex + (overSide === 'after' ? 1 : 0);
      if (from < to) to--;
      ws.tabs.move(dragId, to);
    }
    dragEnd();
  }

  function dragEnd() {
    dragId = null;
    overIndex = null;
  }

  function setMode(mode: ViewMode) {
    if (active) active.mode = mode;
  }

  function moreMenu(e: MouseEvent) {
    if (!active) return;
    const tab = active;
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const soon = t('soon');
    const isNote = tab.kind === 'note';
    const editable = !!bridge.handle && !(isNote && tab.mode === 'reading');
    ui.menu = {
      x: r.right,
      y: r.bottom + 2,
      alignRight: true,
      items: [
        { label: t('menu.openNewTab'), icon: 'plus', onclick: () => ops.openFile(tab.path, { newTab: true }) },
        { label: t('menu.openRight'), icon: 'panelRight', disabled: true, hint: soon },
        { label: t('menu.openWindow'), icon: 'external', disabled: true, hint: soon },
        { separator: true },
        { label: t('menu.rename'), icon: 'rename', hint: 'F2', onclick: () => bridge.handle?.focusTitle() },
        { label: t('menu.moveFile'), icon: 'move', onclick: () => void ops.movePicker([tab.path]) },
        { label: vault.isBookmarked(tab.path) ? t('menu.unbookmark') : t('menu.bookmark'), icon: 'bookmark', onclick: () => ops.toggleBookmark(tab.path) },
        { label: t('menu.addProperty'), icon: 'list', disabled: !isNote, onclick: () => bridge.handle?.addProperty() },
        { separator: true },
        { label: t('menu.find'), icon: 'search', hint: 'Ctrl+F', disabled: !bridge.handle, onclick: () => bridge.run((h) => openSearchPanel(h.view) && h.view.focus()) },
        { label: t('menu.replace'), icon: 'edit', hint: 'Ctrl+H', disabled: !editable, onclick: () => bridge.run((h) => { openSearchPanel(h.view); setTimeout(() => h.view.dom.querySelector<HTMLInputElement>('input[name=replace]')?.focus(), 0); }) },
        { separator: true },
        { label: t('menu.pdf'), icon: 'file', disabled: true, hint: soon },
        { label: t('menu.explorer'), icon: 'external', onclick: () => void ops.showInExplorer(tab.path) },
        { label: t('menu.reveal'), icon: 'files', onclick: () => ops.revealInTree(tab.path) },
        { separator: true },
        { label: t('menu.deleteFile'), icon: 'trash', danger: true, onclick: () => void ops.deletePaths([tab.path]) },
      ],
    };
  }

  const MODES: { id: ViewMode; icon: string; label: 'mode.reading' | 'mode.live' | 'mode.source' }[] = [
    { id: 'reading', icon: 'book', label: 'mode.reading' },
    { id: 'live', icon: 'edit', label: 'mode.live' },
    { id: 'source', icon: 'code', label: 'mode.source' },
  ];
</script>

<div class="tabstrip">
  <div class="nav-btns">
    <button class="icon-btn" title={t('nav.back') + ' (Alt+←)'} aria-label={t('nav.back')} disabled={!ws.tabs.canBack()} onclick={() => ws.tabs.back()}><Icon name="back" size={16} /></button>
    <button class="icon-btn" title={t('nav.forward') + ' (Alt+→)'} aria-label={t('nav.forward')} disabled={!ws.tabs.canForward()} onclick={() => ws.tabs.forward()}><Icon name="forward" size={16} /></button>
  </div>
  <div class="tabs" role="tablist" ondragover={(e) => e.preventDefault()} ondrop={drop}>
    {#each tabs as tab, i (tab.id)}
      {@const flag = docs.flag(tab.path)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        class="tab"
        class:active={tab.id === ws.tabs.activeId}
        class:pinned={tab.pinned}
        class:before={overIndex === i && overSide === 'before'}
        class:after={overIndex === i && overSide === 'after'}
        role="tab"
        aria-selected={tab.id === ws.tabs.activeId}
        tabindex="0"
        title={tab.path}
        draggable="true"
        onclick={() => ws.tabs.activate(tab.id)}
        onkeydown={(e) => (e.key === 'Enter' || e.key === ' ') && ws.tabs.activate(tab.id)}
        onauxclick={(e) => {
          if (e.button === 1) {
            e.preventDefault();
            close(tab);
          }
        }}
        oncontextmenu={(e) => tabMenu(e, tab)}
        ondragstart={(e) => dragStart(e, tab)}
        ondragover={(e) => dragOver(e, i)}
        ondragend={dragEnd}
      >
        {#if tab.pinned}<span class="tab-pin"><Icon name="pin" size={11} /></span>{/if}
        <span class="tab-icon"><Icon name={iconOf(tab.path)} size={13} /></span>
        <span class="tab-name">{labelOf(tab.path)}</span>
        {#if flag.dirty}<span class="tab-dot" title={t('tabs.unsaved')}></span>{/if}
        {#if !tab.pinned}
          <button class="tab-close" aria-label={t('tabs.close')} title={t('tabs.close')} onclick={(e) => (e.stopPropagation(), close(tab))}><Icon name="x" size={12} /></button>
        {/if}
      </div>
    {/each}
  </div>
  {#if active && active.kind !== 'start'}
    <div class="view-actions">
      {#if active.kind === 'note'}
        <div class="mode-seg" role="group" aria-label={t('mode.label')}>
          {#each MODES as m (m.id)}
            <button class="seg-btn" class:on={active.mode === m.id} aria-pressed={active.mode === m.id} title={t(m.label)} aria-label={t(m.label)} onclick={() => setMode(m.id)}><Icon name={m.icon} size={14} /></button>
          {/each}
        </div>
      {/if}
      <button class="icon-btn" title={t('menu.more')} aria-label={t('menu.more')} aria-haspopup="menu" onclick={moreMenu}><Icon name="more" size={16} /></button>
    </div>
  {/if}
</div>
