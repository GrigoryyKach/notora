<script lang="ts">
  import { api } from '../api';
  import { t, tr } from '../i18n/index.svelte';
  import { dismissUpdateError, startUpdate, upd } from '../state/update.svelte';

  const p = $derived(upd.phase);
  const mb = (n: number) => (n / 1048576).toFixed(1);
  const frac = $derived(p && p.phase === 'downloading' && p.total > 0 ? Math.min(1, p.done / p.total) : 1);
  const line = $derived.by(() => {
    if (!p) return '';
    if (p.phase === 'downloading') return p.total > 0 ? `${t('update.downloading')} ${mb(p.done)} / ${mb(p.total)} MB` : t('update.downloading');
    if (p.phase === 'verifying') return t('update.verifying');
    if (p.phase === 'installing') return t('update.installing');
    if (p.phase === 'restarting') return t('update.restarting');
    return '';
  });
</script>

{#if p && p.phase !== 'idle'}
  <div class="modal-backdrop">
    <div class="modal small upd-modal" role="dialog" aria-modal="true" aria-label={t('update.title')}>
      <div class="modal-title">{t('update.title')}</div>
      {#if p.phase === 'failed'}
        <p class="modal-text">{tr('update.err.' + (p.error ?? 'download'))}</p>
        <div class="modal-actions">
          <button class="btn" onclick={() => void api.openUrl('https://github.com/GrigoryyKach/notora/releases/latest')}>{t('update.manual')}</button>
          <button class="btn" onclick={dismissUpdateError}>{t('common.close')}</button>
          <button class="btn primary" onclick={() => void startUpdate()}>{t('update.retry')}</button>
        </div>
      {:else}
        <div class="hint">{upd.version} → {upd.latest?.tag.replace(/^v/, '') ?? ''}</div>
        <div class="upd-line">{line}</div>
        <div class="upd-bar"><div class="upd-fill" style:transform="scaleX({frac})"></div></div>
      {/if}
    </div>
  </div>
{/if}
