<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import { cfg, forgetVault } from '../state/config.svelte';
  import * as ops from '../state/ops';
  import { vault } from '../state/vault.svelte';
  import Icon from './Icon.svelte';

  let open = $state(false);
  let root: HTMLDivElement | undefined = $state();

  $effect(() => {
    if (!open) return;
    const down = (e: PointerEvent) => {
      if (root && !root.contains(e.target as Node)) open = false;
    };
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') open = false;
    };
    window.addEventListener('pointerdown', down, true);
    window.addEventListener('keydown', key, true);
    return () => {
      window.removeEventListener('pointerdown', down, true);
      window.removeEventListener('keydown', key, true);
    };
  });

  const others = $derived(cfg.recent.filter((r) => r.path !== vault.info?.root));

  async function pick(path: string) {
    open = false;
    await ops.openVault(path);
  }
</script>

<div class="vault-switcher" bind:this={root}>
  {#if open}
    <div class="vault-pop" role="menu">
      <div class="vault-pop-title">{t('vault.recent')}</div>
      <div class="vault-pop-list">
        {#each others as r (r.path)}
          <div class="vault-item">
            <button class="vault-open" onclick={() => pick(r.path)} title={r.path}>
              <span class="vault-name">{r.name}</span>
              <span class="vault-path">{r.path}</span>
            </button>
            <button class="icon-btn" title={t('vault.removeFromList')} aria-label={t('vault.removeFromList')} onclick={() => forgetVault(r.path)}><Icon name="x" size={12} /></button>
          </div>
        {:else}
          <div class="vault-none">{t('vault.noRecent')}</div>
        {/each}
      </div>
      <div class="menu-sep"></div>
      <button
        class="menu-item"
        onclick={() => {
          open = false;
          void ops.chooseFolder();
        }}><span class="menu-icon"><Icon name="folder" size={14} /></span><span class="menu-label">{t('vault.openOther')}</span></button
      >
      <button
        class="menu-item"
        onclick={() => {
          open = false;
          void ops.createVaultFlow();
        }}><span class="menu-icon"><Icon name="plus" size={14} /></span><span class="menu-label">{t('vault.createNew')}</span></button
      >
      <div class="vault-note">{t('vault.removeNote')}</div>
    </div>
  {/if}
  <button class="vault-btn" onclick={() => (open = !open)} title={vault.info?.root} aria-haspopup="menu" aria-expanded={open}>
    <Icon name="vault" size={15} />
    <span class="vault-btn-name">{vault.info?.name}</span>
    <Icon name="chevronDown" size={12} />
  </button>
</div>
