<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import * as ops from '../state/ops';
  import { ui } from '../state/ui.svelte';
  import { vault } from '../state/vault.svelte';
  import type { Leaf } from '../state/panes.svelte';
  import { ws } from '../state/workspace.svelte';
  import BaseView from './BaseView.svelte';
  import BoardView from './BoardView.svelte';
  import CanvasView from './CanvasView.svelte';
  import EditorPane from './EditorPane.svelte';
  import StartPage from './StartPage.svelte';
  import TabStrip from './TabStrip.svelte';
  import Viewer from './Viewer.svelte';

  let { leaf }: { leaf: Leaf } = $props();

  const tab = $derived(leaf.tabs.active);
  const many = $derived(ws.leaves().length > 1);
  const isActive = $derived(ws.activeLeafId === leaf.id);

  // Dragging a tab over this pane: the edges split it, the middle moves the tab here.
  let zone = $state<'center' | 'left' | 'right' | 'top' | 'bottom' | null>(null);
  const drag = $derived(ui.dragTab);

  function zoneAt(e: DragEvent): 'center' | 'left' | 'right' | 'top' | 'bottom' {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const x = (e.clientX - r.left) / r.width;
    const y = (e.clientY - r.top) / r.height;
    const edge = 0.25;
    if (x < edge && x < y && x < 1 - y) return 'left';
    if (x > 1 - edge && 1 - x < y && 1 - x < 1 - y) return 'right';
    if (y < edge) return 'top';
    if (y > 1 - edge) return 'bottom';
    return 'center';
  }

  function over(e: DragEvent) {
    if (!drag) return;
    e.preventDefault();
    zone = zoneAt(e);
  }

  function drop(e: DragEvent) {
    if (!drag) return;
    e.preventDefault();
    e.stopPropagation();
    const z = zoneAt(e);
    ws.moveTab(drag.leafId, drag.tabId, leaf.id, z);
    ui.dragTab = null;
    zone = null;
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="pane" class:active={many && isActive} data-pane={leaf.id} onpointerdowncapture={() => ws.activateLeaf(leaf.id)} onfocusincapture={() => ws.activateLeaf(leaf.id)}>
  <TabStrip store={leaf.tabs} {leaf} />
  <div class="main-body" ondragover={over} ondragleave={() => (zone = null)} ondrop={drop}>
    {#if tab}
      {#key tab.id + '|' + tab.path + '|' + (tab.text ? 'text' : '')}
        {#if tab.kind === 'note' || tab.kind === 'code' || (tab.kind === 'base' && tab.text)}
          <EditorPane {tab} paneId={leaf.id} />
        {:else if tab.kind === 'base'}
          <BaseView {tab} />
        {:else if tab.kind === 'canvas'}
          <CanvasView {tab} />
        {:else if tab.kind === 'board'}
          <BoardView {tab} />
        {:else if tab.kind === 'start'}
          <StartPage />
        {:else}
          <Viewer {tab} />
        {/if}
      {/key}
    {:else}
      <div class="empty-main">
        <h2>{vault.info?.name}</h2>
        <div class="empty-actions">
          <button class="btn" onclick={() => void ops.newNote()}>{t('empty.newNote')}</button>
          <button class="btn" onclick={() => void ops.openDaily()}>{t('empty.today')}</button>
          <button class="btn" onclick={() => ops.openSearch()}>{t('empty.search')}</button>
        </div>
        <p class="muted-text">{t('empty.hint')}</p>
      </div>
    {/if}
    {#if drag && zone}
      <div class="drop-zone z-{zone}"></div>
    {/if}
  </div>
</div>
