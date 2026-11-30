<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import { ui } from '../state/ui.svelte';
  import type { PdfSettings } from '../state/pdfExport';

  const dlg = $derived(ui.pdfDialog);
  let s = $state<PdfSettings>({ paper: 'a4', landscape: false, margin: 'normal', pageNumbers: true, title: true, scale: 100 });
  let seen: object | null = null;
  $effect(() => {
    if (dlg && dlg !== seen) {
      seen = dlg;
      s = { ...dlg.initial };
    }
  });

  const cancel = () => dlg?.resolve(null);
  const ok = () => dlg?.resolve({ ...s, scale: Math.max(50, Math.min(150, Math.round(Number(s.scale) || 100))) });
</script>

<svelte:window onkeydown={(e) => dlg && e.key === 'Escape' && (e.stopPropagation(), cancel())} />

{#if dlg}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="modal-backdrop" onmousedown={(e) => e.target === e.currentTarget && cancel()}>
    <form class="modal pdf-dialog" role="dialog" aria-modal="true" aria-label={t('pdf.title')} onsubmit={(e) => (e.preventDefault(), ok())}>
      <h2>{t('pdf.title')}</h2>
      <div class="pdf-grid">
        <label for="pdf-paper">{t('pdf.paper')}</label>
        <select id="pdf-paper" bind:value={s.paper}>
          <option value="a4">A4</option>
          <option value="letter">Letter</option>
          <option value="a5">A5</option>
        </select>
        <label for="pdf-orient">{t('pdf.orientation')}</label>
        <select id="pdf-orient" value={s.landscape ? 'landscape' : 'portrait'} onchange={(e) => (s.landscape = e.currentTarget.value === 'landscape')}>
          <option value="portrait">{t('pdf.portrait')}</option>
          <option value="landscape">{t('pdf.landscape')}</option>
        </select>
        <label for="pdf-margin">{t('pdf.margins')}</label>
        <select id="pdf-margin" bind:value={s.margin}>
          <option value="none">{t('pdf.marginNone')}</option>
          <option value="narrow">{t('pdf.marginNarrow')}</option>
          <option value="normal">{t('pdf.marginNormal')}</option>
          <option value="wide">{t('pdf.marginWide')}</option>
        </select>
        <label for="pdf-scale">{t('pdf.scale')}</label>
        <span class="pdf-scale"><input id="pdf-scale" type="number" min="50" max="150" step="5" bind:value={s.scale} /> %</span>
        <span class="pdf-check-label">{t('pdf.pageNumbers')}</span>
        <button type="button" class="toggle" class:on={s.pageNumbers} role="switch" aria-checked={s.pageNumbers} aria-label={t('pdf.pageNumbers')} onclick={() => (s.pageNumbers = !s.pageNumbers)}><span></span></button>
        <span class="pdf-check-label">{t('pdf.titleOnTop')}</span>
        <button type="button" class="toggle" class:on={s.title} role="switch" aria-checked={s.title} aria-label={t('pdf.titleOnTop')} onclick={() => (s.title = !s.title)}><span></span></button>
      </div>
      <p class="muted-text pdf-note">{t('pdf.note')}</p>
      <div class="modal-actions">
        <button type="button" class="btn" onclick={cancel}>{t('common.cancel')}</button>
        <button type="submit" class="btn primary">{t('pdf.export')}</button>
      </div>
    </form>
  </div>
{/if}
