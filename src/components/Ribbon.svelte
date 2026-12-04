<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import { commandById, effectiveKeys, commandPalette } from '../state/commands';
  import * as ops from '../state/ops';
  import { ui } from '../state/ui.svelte';
  import { vault } from '../state/vault.svelte';
  import { ws } from '../state/workspace.svelte';
  import { sync } from '../state/sync.svelte';
  import Icon from './Icon.svelte';

  const hint = (id: string) => {
    const c = commandById(id);
    const k = c ? effectiveKeys(c)[0] : '';
    return k ? ` (${k})` : '';
  };
</script>

<nav class="ribbon" aria-label={t('ribbon.label')}>
  <div class="ribbon-top">
    {#if vault.info}
      {#if !ws.leftOpen}
        <button class="rbtn" title={t('cmd.toggleLeft') + hint('view.toggleLeft')} aria-label={t('cmd.toggleLeft')} onclick={() => (ws.leftOpen = true)}><Icon name="panelLeft" size={18} /></button>
      {/if}
      <button class="rbtn" class:on={ws.tabs.active?.kind === 'start'} title={t('ribbon.start') + hint('view.start')} aria-label={t('ribbon.start')} onclick={() => ops.openStart()}><Icon name="dashboard" size={18} /></button>
      <button class="rbtn" title={t('ribbon.today') + hint('file.today')} aria-label={t('ribbon.today')} onclick={() => void ops.openDaily()}><Icon name="daily" size={18} /></button>
      <button class="rbtn" class:on={ui.searchOpen && ws.leftOpen} title={t('ribbon.search') + hint('app.search')} aria-label={t('ribbon.search')} onclick={() => ops.openSearch()}><Icon name="search" size={18} /></button>
      <button class="rbtn" title={t('menu.newCanvas')} aria-label={t('menu.newCanvas')} onclick={() => void ops.newCanvas()}><Icon name="canvas" size={18} /></button>
      <button class="rbtn" title={t('menu.newBoard')} aria-label={t('menu.newBoard')} onclick={() => void ops.newBoard()}><Icon name="board" size={18} /></button>
      <button class="rbtn" title={t('ribbon.palette') + ' (Ctrl+P)'} aria-label={t('ribbon.palette')} onclick={() => void commandPalette()}><Icon name="command" size={18} /></button>
    {/if}
  </div>
  <div class="ribbon-bottom">
    {#if vault.info && !ws.rightOpen}
      <button class="rbtn" title={t('cmd.toggleRight') + hint('view.toggleRight')} aria-label={t('cmd.toggleRight')} onclick={() => (ws.rightOpen = true)}><Icon name="panelRight" size={18} /></button>
    {/if}
    {#if ui.updateAvailable}
      <button class="rbtn accent" title={t('update.available', { version: ui.updateAvailable.tag.replace(/^v/, '') })} aria-label={t('update.available', { version: ui.updateAvailable.tag.replace(/^v/, '') })} onclick={() => ((ui.settingsTab = 'about'), (ui.settingsOpen = true))}><Icon name="refresh" size={18} /></button>
    {/if}
    {#if sync.info.connected}
      <button class="rbtn" class:syncing={sync.info.running} class:warn={sync.info.reauth || sync.info.offline} data-sync="ribbon" title={t('ribbon.sync')} aria-label={t('ribbon.sync')} onclick={() => ((ui.settingsTab = 'sync'), (ui.settingsOpen = true))}>{#if sync.info.running}<span class="sync-loader" role="status" aria-label={t('sync.running')}></span>{:else}<Icon name="cloud" size={18} />{/if}</button>
    {/if}
    <button class="rbtn" title={t('ribbon.settings') + hint('app.settings')} aria-label={t('ribbon.settings')} onclick={() => (ui.settingsOpen = true)}><Icon name="settings" size={18} /></button>
  </div>
</nav>
