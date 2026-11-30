<script lang="ts">
  import { api } from '../api';
  import { mountReader } from '../editor/reader';
  import { sliceForAnchor } from '../lib/anchor';
  import { basename, isImage, isMd, stemOf } from '../lib/paths';
  import { fileUrl, makeEnv } from '../state/env';
  import { ui } from '../state/ui.svelte';
  import { vault } from '../state/vault.svelte';

  let host: HTMLDivElement | undefined = $state();
  let img = $state<string | null>(null);
  let missing = $state(false);
  let title = $state('');
  let left = $state(0);
  let top = $state(0);

  const h = $derived(ui.hover);

  $effect(() => {
    const cur = h;
    if (!cur || !host) return;
    img = null;
    missing = false;
    host.replaceChildren();
    const path = vault.links.resolve(cur.target, cur.from).path;
    if (!path) {
      missing = true;
      title = cur.target;
      return;
    }
    title = isMd(path) ? stemOf(basename(path)) : basename(path);
    let cleanup: (() => void) | null = null;
    let live = true;
    if (isImage(path)) {
      void fileUrl(path).then((u) => live && (img = u));
    } else if (isMd(path)) {
      void api.read(path).then(({ text }) => {
        if (live && host) cleanup = mountReader(host, sliceForAnchor(text, cur.anchor).slice(0, 4000), makeEnv(path, 1));
      });
    }
    // Place below the link, kept inside the window.
    left = Math.max(8, Math.min(cur.rect.left, window.innerWidth - 440));
    top = cur.rect.bottom + 6 + 300 > window.innerHeight ? Math.max(8, cur.rect.top - 306) : cur.rect.bottom + 6;
    return () => {
      live = false;
      cleanup?.();
    };
  });
</script>

<div class="hover-preview" class:hidden={!h} style:left="{left}px" style:top="{top}px" role="tooltip">
  <div class="hover-title">{title}</div>
  {#if missing}<div class="muted-text">{ui.hover?.target}</div>{/if}
  {#if img}<img src={img} alt={title} />{/if}
  <div class="hover-body" bind:this={host}></div>
</div>
