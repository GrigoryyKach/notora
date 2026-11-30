<script lang="ts">
  import { t, i18n, LANGS } from '../i18n/index.svelte';
  import { cfg, forgetVault, setLanguage } from '../state/config.svelte';
  import * as ops from '../state/ops';
  import Icon from './Icon.svelte';

  const rel = (ts: number) => {
    const days = Math.floor((Date.now() - ts) / 86_400_000);
    return days <= 0 ? t('welcome.today') : t('welcome.daysAgo', { n: days });
  };
</script>

<main class="welcome">
  <div class="welcome-card">
    <div class="welcome-head">
      <img class="welcome-logo" src="./icon.png" alt="" width="56" height="56" />
      <div>
        <h1>Notora</h1>
        <p class="tagline">{t('welcome.tagline')}</p>
      </div>
    </div>

    <div class="welcome-actions">
      <button class="btn primary big" onclick={() => void ops.chooseFolder()}><Icon name="folder" size={16} />{t('welcome.open')}</button>
      <button class="btn big" onclick={() => void ops.createVaultFlow()}><Icon name="plus" size={16} />{t('welcome.create')}</button>
    </div>
    <p class="welcome-hint">{t('welcome.hint')}</p>

    <div class="welcome-recent">
      <div class="section-title">{t('welcome.recent')}</div>
      {#each cfg.recent as r (r.path)}
        <div class="recent-row">
          <button class="recent-open" onclick={() => void ops.openVault(r.path)} title={r.path}>
            <span class="recent-name">{r.name}</span>
            <span class="recent-path">{r.path}</span>
            <span class="recent-when">{rel(r.opened)}</span>
          </button>
          <button class="icon-btn" aria-label={t('vault.removeFromList')} title={t('vault.removeFromList')} onclick={() => forgetVault(r.path)}><Icon name="x" size={13} /></button>
        </div>
      {:else}
        <div class="muted-text">{t('welcome.noRecent')}</div>
      {/each}
    </div>

    <div class="welcome-foot">
      <label class="lang-pick">
        <span>{t('settings.language')}</span>
        <select value={i18n.lang} onchange={(e) => setLanguage(e.currentTarget.value as 'en' | 'ru' | 'uk')}>
          {#each LANGS as l (l.id)}<option value={l.id}>{l.name}</option>{/each}
        </select>
      </label>
    </div>
  </div>
</main>
