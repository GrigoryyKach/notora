<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import { basename } from '../lib/paths';
  import { fileUrl } from '../state/env';
  import * as ops from '../state/ops';
  import type { TabState } from '../types';
  import Icon from './Icon.svelte';

  let { tab }: { tab: TabState } = $props();

  // svelte-ignore state_referenced_locally
  const path = tab.path;
  let url = $state<string | null>(null);
  let failed = $state(false);
  let fit = $state(true);

  $effect(() => {
    let live = true;
    if (tab.kind === 'image' || tab.kind === 'pdf') {
      void fileUrl(path).then((u) => {
        if (!live) return;
        url = u;
        failed = !u;
      });
    }
    return () => {
      live = false;
    };
  });
</script>

<div class="viewer">
  <div class="viewer-bar">
    <span class="viewer-name">{basename(path)}</span>
    <button class="btn small" onclick={() => void ops.openExternal(path)}><Icon name="external" size={13} />{t('viewer.openExternal')}</button>
  </div>
  <div class="viewer-body">
    {#if tab.kind === 'image'}
      {#if url}
        <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
        <img class="viewer-img" class:fit src={url} alt={basename(path)} onclick={() => (fit = !fit)} />
      {:else if failed}
        <div class="muted-text pad">{t('viewer.failed')}</div>
      {/if}
    {:else if tab.kind === 'pdf'}
      {#if url}
        <iframe class="viewer-pdf" src={url} title={basename(path)}></iframe>
      {:else if failed}
        <div class="muted-text pad">{t('viewer.failed')}</div>
      {/if}
      <div class="viewer-note">{t('viewer.pdfNote')}</div>
    {:else}
      <div class="viewer-empty">
        <Icon name="file" size={36} />
        <p>{t('viewer.noPreview')}</p>
      </div>
    {/if}
  </div>
</div>
