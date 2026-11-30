<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import { resizeDivider, type PaneNode, type Split } from '../state/panes.svelte';
  import { ws } from '../state/workspace.svelte';
  import Pane from './Pane.svelte';
  import PaneTree from './PaneTree.svelte';

  let { node }: { node: PaneNode } = $props();

  function dividerDown(e: PointerEvent, split: Split, i: number) {
    const handle = e.currentTarget as HTMLElement;
    const box = handle.parentElement!.getBoundingClientRect();
    const total = split.dir === 'row' ? box.width : box.height;
    let last = split.dir === 'row' ? e.clientX : e.clientY;
    handle.setPointerCapture(e.pointerId);
    const move = (ev: PointerEvent) => {
      const cur = split.dir === 'row' ? ev.clientX : ev.clientY;
      resizeDivider(split, i, (cur - last) / total);
      last = cur;
    };
    const up = () => {
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('pointerup', up);
      ws.saveSoon();
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', up);
  }

  function nudge(e: KeyboardEvent, split: Split, i: number) {
    const keys = split.dir === 'row' ? ['ArrowLeft', 'ArrowRight'] : ['ArrowUp', 'ArrowDown'];
    const d = e.key === keys[0] ? -0.03 : e.key === keys[1] ? 0.03 : 0;
    if (!d) return;
    e.preventDefault();
    resizeDivider(split, i, d);
    ws.saveSoon();
  }
</script>

{#if node.kind === 'leaf'}
  <Pane leaf={node} />
{:else}
  <div class="split" class:col={node.dir === 'col'}>
    {#each node.children as child, i (child.id)}
      <div class="split-cell" style:flex="{node.sizes[i]} 1 0">
        <PaneTree node={child} />
      </div>
      {#if i < node.children.length - 1}
        <div
          class="split-divider"
          class:col={node.dir === 'col'}
          role="separator"
          aria-orientation={node.dir === 'row' ? 'vertical' : 'horizontal'}
          aria-label={t('panel.resize')}
          tabindex="0"
          onpointerdown={(e) => dividerDown(e, node, i)}
          onkeydown={(e) => nudge(e, node, i)}
        ></div>
      {/if}
    {/each}
  </div>
{/if}
