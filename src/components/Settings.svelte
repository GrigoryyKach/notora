<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../api';
  import { i18n, LANGS, t, tr, type Key } from '../i18n/index.svelte';
  import { comboOf, conflicts, formatCombo, isUsable } from '../lib/hotkeys';
  import { stemOf, basename } from '../lib/paths';
  import { allBindings, commandById, commands, effectiveKeys } from '../state/commands';
  import { applyTheme, cfg, saveConfigSoon, setLanguage } from '../state/config.svelte';
  import { ui } from '../state/ui.svelte';
  import { checkNow, startUpdate, upd } from '../state/update.svelte';
  import { vault } from '../state/vault.svelte';
  import { startPage, WIDGET_TYPES } from '../state/startpage.svelte';
  import { backUpNow, connect, disconnect, INTERVALS, refreshHistory, refreshSync, restoreFlow, setConfig, statusLine, sync } from '../state/sync.svelte';
  import { openFile } from '../state/ops';
  import type { VaultSettings } from '../types';
  import Icon from './Icon.svelte';

  type Control = 'select' | 'toggle' | 'number' | 'text' | 'lines' | 'date-format';
  interface Def {
    id: string;
    tab: string;
    control: Control;
    /** Where the value lives: the app config or the vault settings. */
    scope: 'app' | 'vault';
    key: string;
    options?: { value: string; label: Key }[];
    min?: number;
    max?: number;
    step?: number;
    show?: () => boolean;
    placeholder?: string;
  }

  const SITE_URL = 'https://grigoryykach.github.io/notora/';
  const PRIVACY_URL = 'https://grigoryykach.github.io/notora/privacy/';
  const TABS = ['general', 'editor', 'files', 'daily', 'templates', 'hotkeys', 'start', 'canvas', 'board', 'sync', 'about'] as const;
  const SOON = new Set<string>();

  const defs: Def[] = [
    { id: 'language', tab: 'general', control: 'select', scope: 'app', key: 'language', options: LANGS.map((l) => ({ value: l.id, label: ('lang.' + l.id) as Key })) },
    { id: 'theme', tab: 'general', control: 'select', scope: 'app', key: 'theme', options: [{ value: 'system', label: 'theme.system' }, { value: 'light', label: 'theme.light' }, { value: 'dark', label: 'theme.dark' }] },
    { id: 'startup', tab: 'general', control: 'select', scope: 'app', key: 'startup', options: [{ value: 'last', label: 'startup.last' }, { value: 'welcome', label: 'startup.welcome' }] },
    { id: 'checkUpdates', tab: 'general', control: 'toggle', scope: 'app', key: 'checkUpdates' },

    { id: 'defaultMode', tab: 'editor', control: 'select', scope: 'vault', key: 'defaultMode', options: [{ value: 'live', label: 'mode.live' }, { value: 'source', label: 'mode.source' }, { value: 'reading', label: 'mode.reading' }] },
    { id: 'fontFamily', tab: 'editor', control: 'text', scope: 'vault', key: 'fontFamily', placeholder: 'IBM Plex Sans' },
    { id: 'fontSize', tab: 'editor', control: 'number', scope: 'vault', key: 'fontSize', min: 10, max: 32, step: 1 },
    { id: 'lineWidth', tab: 'editor', control: 'number', scope: 'vault', key: 'lineWidth', min: 400, max: 2000, step: 20 },
    { id: 'monoSource', tab: 'editor', control: 'toggle', scope: 'vault', key: 'monoSource' },
    { id: 'spellcheck', tab: 'editor', control: 'toggle', scope: 'vault', key: 'spellcheck' },
    { id: 'autoPairBrackets', tab: 'editor', control: 'toggle', scope: 'vault', key: 'autoPairBrackets' },
    { id: 'autoPairMarkdown', tab: 'editor', control: 'toggle', scope: 'vault', key: 'autoPairMarkdown' },
    { id: 'autosaveMs', tab: 'editor', control: 'number', scope: 'vault', key: 'autosaveMs', min: 200, max: 10000, step: 100 },
    { id: 'linkFormat', tab: 'editor', control: 'select', scope: 'vault', key: 'linkFormat', options: [{ value: 'shortest', label: 'link.shortest' }, { value: 'relative', label: 'link.relative' }, { value: 'absolute', label: 'link.absolute' }] },
    { id: 'updateLinksOnRename', tab: 'editor', control: 'toggle', scope: 'vault', key: 'updateLinksOnRename' },
    { id: 'newNoteFolder', tab: 'editor', control: 'select', scope: 'vault', key: 'newNoteFolder', options: [{ value: 'root', label: 'folder.root' }, { value: 'current', label: 'folder.current' }, { value: 'fixed', label: 'folder.fixed' }] },
    { id: 'newNoteFixed', tab: 'editor', control: 'text', scope: 'vault', key: 'newNoteFixed', show: () => vault.settings.newNoteFolder === 'fixed' || vault.settings.unresolvedFolder === 'fixed', placeholder: 'Inbox' },
    { id: 'unresolvedFolder', tab: 'editor', control: 'select', scope: 'vault', key: 'unresolvedFolder', options: [{ value: 'same', label: 'folder.same' }, { value: 'root', label: 'folder.root' }, { value: 'fixed', label: 'folder.fixed' }] },

    { id: 'attachmentsFolder', tab: 'files', control: 'text', scope: 'vault', key: 'attachmentsFolder', placeholder: 'Attachments' },
    { id: 'excludedFolders', tab: 'files', control: 'lines', scope: 'vault', key: 'excludedFolders' },
    { id: 'trashMode', tab: 'files', control: 'select', scope: 'vault', key: 'trashMode', options: [{ value: 'system', label: 'trash.system' }, { value: 'folder', label: 'trash.folder' }, { value: 'permanent', label: 'trash.permanent' }] },
    { id: 'trashFolder', tab: 'files', control: 'text', scope: 'vault', key: 'trashFolder', show: () => vault.settings.trashMode === 'folder', placeholder: '.trash' },
    { id: 'confirmDelete', tab: 'files', control: 'toggle', scope: 'vault', key: 'confirmDelete' },

    { id: 'dailyFolder', tab: 'daily', control: 'text', scope: 'vault', key: 'dailyFolder', placeholder: 'Daily' },
    { id: 'dailyFormat', tab: 'daily', control: 'date-format', scope: 'vault', key: 'dailyFormat', placeholder: 'YYYY-MM-DD' },
    { id: 'dailyTemplate', tab: 'daily', control: 'text', scope: 'vault', key: 'dailyTemplate', placeholder: 'Templates/Daily.md' },
    { id: 'weeklyFolder', tab: 'daily', control: 'text', scope: 'vault', key: 'weeklyFolder', placeholder: 'Weekly' },
    { id: 'weeklyFormat', tab: 'daily', control: 'date-format', scope: 'vault', key: 'weeklyFormat', placeholder: 'gggg-[W]ww' },
    { id: 'weeklyTemplate', tab: 'daily', control: 'text', scope: 'vault', key: 'weeklyTemplate', placeholder: 'Templates/Weekly.md' },
    { id: 'weekStart', tab: 'daily', control: 'select', scope: 'vault', key: 'weekStart', options: [{ value: 'monday', label: 'weekstart.monday' }, { value: 'sunday', label: 'weekstart.sunday' }] },
    { id: 'calendarModified', tab: 'daily', control: 'toggle', scope: 'vault', key: 'calendarModified' },

    { id: 'startOnOpen', tab: 'start', control: 'toggle', scope: 'vault', key: 'startOnOpen' },

    { id: 'canvasGrid', tab: 'canvas', control: 'toggle', scope: 'vault', key: 'canvasGrid' },
    { id: 'canvasExportBackground', tab: 'canvas', control: 'toggle', scope: 'vault', key: 'canvasExportBackground' },
    { id: 'canvasExportScale', tab: 'canvas', control: 'select', scope: 'vault', key: 'canvasExportScale', options: [{ value: '1', label: 'scale.1' }, { value: '2', label: 'scale.2' }] },

    { id: 'boardSnap', tab: 'board', control: 'toggle', scope: 'vault', key: 'boardSnap' },
    { id: 'boardDefaultColor', tab: 'board', control: 'select', scope: 'vault', key: 'boardDefaultColor', options: [{ value: '', label: 'color.none' }, { value: '1', label: 'color.1' }, { value: '2', label: 'color.2' }, { value: '3', label: 'color.3' }, { value: '4', label: 'color.4' }, { value: '5', label: 'color.5' }, { value: '6', label: 'color.6' }] },

    { id: 'templatesFolder', tab: 'templates', control: 'text', scope: 'vault', key: 'templatesFolder', placeholder: 'Templates' },
    { id: 'templateDateFormat', tab: 'templates', control: 'date-format', scope: 'vault', key: 'templateDateFormat', placeholder: 'YYYY-MM-DD' },
    { id: 'templateTimeFormat', tab: 'templates', control: 'date-format', scope: 'vault', key: 'templateTimeFormat', placeholder: 'HH:mm' },
  ];

  let search = $state('');
  const tab = $derived(ui.settingsTab);

  const nameOf = (d: Def) => tr(`set.${d.id}`);
  const descOf = (d: Def) => {
    const k = `set.${d.id}.d`;
    const v = tr(k);
    return v === k ? '' : v;
  };

  const results = $derived.by(() => {
    const q = search.trim().toLowerCase();
    if (!q) return null;
    const hit = defs.filter((d) => (nameOf(d) + ' ' + descOf(d)).toLowerCase().includes(q));
    const extra = 'hotkeys keyboard shortcuts'.includes(q) || t('settings.hotkeys').toLowerCase().includes(q);
    return { hit, extra };
  });

  function getValue(d: Def): unknown {
    return d.scope === 'app' ? (cfg as unknown as Record<string, unknown>)[d.key] : (vault.settings as unknown as Record<string, unknown>)[d.key];
  }

  function setValue(d: Def, v: unknown) {
    if (d.scope === 'app') {
      if (d.key === 'language') setLanguage(v as 'en' | 'ru' | 'uk');
      else {
        (cfg as unknown as Record<string, unknown>)[d.key] = v;
        if (d.key === 'theme') applyTheme();
        saveConfigSoon();
      }
    } else {
      vault.patchSettings({ [d.key]: v } as Partial<VaultSettings>);
      if (d.key === 'excludedFolders') void api.setExcluded(v as string[]).then(() => vault.refreshMeta());
    }
  }

  // Live samples next to date and time formats.
  let samples = $state<Record<string, string>>({});
  $effect(() => {
    const lang = i18n.lang;
    for (const d of defs.filter((x) => x.control === 'date-format')) {
      const f = String(getValue(d) ?? '');
      void api.formatDate(f, lang).then((s) => (samples[d.id] = s)).catch(() => undefined);
    }
  });

  const noteFiles = $derived(vault.notes);

  // ───────────── hotkeys ─────────────
  let hkSearch = $state('');
  let recordingId = $state<string | null>(null);
  let pending = $state<{ id: string; combo: string; clash: string[] } | null>(null);

  const hkList = $derived(commands.filter((c) => !c.hidden || true).filter((c) => t(c.name).toLowerCase().includes(hkSearch.trim().toLowerCase())));

  function startRecord(id: string) {
    recordingId = id;
    pending = null;
    ui.recording = true;
  }

  function stopRecord() {
    recordingId = null;
    ui.recording = false;
  }

  function onRecordKey(e: KeyboardEvent) {
    if (!recordingId) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape') {
      stopRecord();
      return;
    }
    const combo = comboOf(e);
    if (!combo) return;
    if (!isUsable(combo)) {
      ui.toast(t('hotkeys.needModifier'), 'error');
      return;
    }
    const clash = conflicts(combo, recordingId, allBindings());
    if (clash.length) {
      pending = { id: recordingId, combo, clash };
      stopRecord();
      return;
    }
    addKey(recordingId, combo);
    stopRecord();
  }

  function addKey(id: string, combo: string) {
    const c = commandById(id);
    if (!c) return;
    const cur = effectiveKeys(c);
    if (!cur.includes(combo)) cfg.hotkeys[id] = [...cur, combo];
    saveConfigSoon();
  }

  function replaceClash() {
    if (!pending) return;
    for (const other of pending.clash) {
      const oc = commandById(other);
      if (oc) cfg.hotkeys[other] = effectiveKeys(oc).filter((k) => k !== pending!.combo);
    }
    addKey(pending.id, pending.combo);
    pending = null;
  }

  function removeKey(id: string, combo: string) {
    const c = commandById(id);
    if (!c) return;
    cfg.hotkeys[id] = effectiveKeys(c).filter((k) => k !== combo);
    saveConfigSoon();
  }

  function resetOne(id: string) {
    delete cfg.hotkeys[id];
    saveConfigSoon();
  }

  function resetAll() {
    cfg.hotkeys = {};
    saveConfigSoon();
  }

  onMount(() => {
    window.addEventListener('keydown', onRecordKey, true);
    return () => {
      window.removeEventListener('keydown', onRecordKey, true);
      ui.recording = false;
    };
  });

  // ───────────── Google Drive sync ─────────────
  $effect(() => {
    if (tab === 'sync' || results) {
      void refreshSync();
      void refreshHistory();
    }
  });
  let openRuns = $state<Set<number>>(new Set());
  const toggleRun = (id: number) => {
    const n = new Set(openRuns);
    if (n.has(id)) n.delete(id);
    else n.add(id);
    openRuns = n;
  };
  const when = (ms: number) => new Date(ms).toLocaleString(i18n.lang, { dateStyle: 'medium', timeStyle: 'short' });

  const restore = () => restoreFlow(when);

  const close = () => (ui.settingsOpen = false);
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && !recordingId && !ui.modal && !ui.menu && close()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="modal-backdrop" onmousedown={(e) => e.target === e.currentTarget && close()}>
  <div class="modal settings" role="dialog" aria-modal="true" aria-label={t('settings.title')}>
    <nav class="settings-nav">
      <div class="settings-search">
        <Icon name="search" size={13} />
        <input bind:value={search} placeholder={t('settings.search')} spellcheck="false" aria-label={t('settings.search')} />
      </div>
      {#each TABS as id (id)}
        <button class="snav" class:on={!results && tab === id} disabled={SOON.has(id)} onclick={() => ((ui.settingsTab = id), (search = ''))}>
          {t(('settings.' + id) as Key)}{#if SOON.has(id)}<span class="soon">{t('soon')}</span>{/if}
        </button>
      {/each}
    </nav>
    <div class="settings-body">
      <button class="icon-btn settings-x" aria-label={t('common.close')} title={t('common.close')} onclick={close}><Icon name="x" size={16} /></button>

      {#snippet row(d: Def)}
        {#if !d.show || d.show()}
          <div class="set-row">
            <div class="set-text">
              <div class="set-name">{nameOf(d)}</div>
              {#if descOf(d)}<div class="set-desc">{descOf(d)}</div>{/if}
              {#if d.control === 'date-format' && samples[d.id] !== undefined}<div class="set-desc">{t('settings.sample')}: <b>{samples[d.id]}</b></div>{/if}
            </div>
            <div class="set-control">
              {#if d.control === 'select'}
                <select value={String(getValue(d))} onchange={(e) => setValue(d, e.currentTarget.value)} aria-label={nameOf(d)}>
                  {#each d.options ?? [] as o (o.value)}<option value={o.value}>{t(o.label)}</option>{/each}
                </select>
              {:else if d.control === 'toggle'}
                <button class="toggle" class:on={!!getValue(d)} role="switch" aria-checked={!!getValue(d)} aria-label={nameOf(d)} onclick={() => setValue(d, !getValue(d))}><span></span></button>
              {:else if d.control === 'number'}
                <input class="input num" type="number" min={d.min} max={d.max} step={d.step} value={Number(getValue(d))} aria-label={nameOf(d)} onchange={(e) => setValue(d, Math.max(d.min ?? 0, Math.min(d.max ?? 1e9, Number(e.currentTarget.value) || d.min || 0)))} />
              {:else if d.control === 'lines'}
                <textarea class="input" rows="3" spellcheck="false" aria-label={nameOf(d)} value={(getValue(d) as string[]).join('\n')} onchange={(e) => setValue(d, e.currentTarget.value.split('\n').map((s) => s.trim().replace(/^\/+|\/+$/g, '')).filter(Boolean))}></textarea>
              {:else}
                <input class="input" type="text" spellcheck="false" placeholder={d.placeholder} aria-label={nameOf(d)} value={String(getValue(d) ?? '')} onchange={(e) => setValue(d, e.currentTarget.value)} list={d.id === 'dailyTemplate' ? 'dl-notes' : undefined} />
              {/if}
            </div>
          </div>
        {/if}
      {/snippet}

      {#if results}
        <h2>{t('settings.results')}</h2>
        {#each results.hit as d (d.id)}
          <div class="set-tab-label">{t(('settings.' + d.tab) as Key)}</div>
          {@render row(d)}
        {:else}
          {#if !results.extra}<div class="muted-text">{t('picker.empty')}</div>{/if}
        {/each}
        {#if results.extra}
          <button class="btn" onclick={() => ((ui.settingsTab = 'hotkeys'), (search = ''))}>{t('settings.hotkeys')}</button>
        {/if}
      {:else if tab === 'hotkeys'}
        <h2>{t('settings.hotkeys')}</h2>
        <div class="hk-tools">
          <input class="input" bind:value={hkSearch} placeholder={t('hotkeys.search')} spellcheck="false" aria-label={t('hotkeys.search')} />
          <button class="btn" onclick={resetAll}>{t('hotkeys.resetAll')}</button>
        </div>
        {#if pending}
          <div class="banner warn">
            <Icon name="alert" size={15} />
            <span class="grow">{t('hotkeys.conflict', { combo: formatCombo(pending.combo), name: pending.clash.map((c) => t(commandById(c)!.name)).join(', ') })}</span>
            <button class="btn small" onclick={replaceClash}>{t('hotkeys.replace')}</button>
            <button class="btn small" onclick={() => (pending = null)}>{t('common.cancel')}</button>
          </div>
        {/if}
        <div class="hk-list">
          {#each hkList as c (c.id)}
            <div class="hk-row">
              <span class="hk-name">{t(c.name)}</span>
              <span class="hk-keys">
                {#each effectiveKeys(c) as k (k)}
                  <span class="kbd">{formatCombo(k)}<button class="kbd-x" aria-label={t('hotkeys.remove')} title={t('hotkeys.remove')} onclick={() => removeKey(c.id, k)}><Icon name="x" size={10} /></button></span>
                {/each}
                {#if recordingId === c.id}
                  <span class="kbd rec">{t('hotkeys.press')}</span>
                {:else}
                  <button class="icon-btn" aria-label={t('hotkeys.add')} title={t('hotkeys.add')} onclick={() => startRecord(c.id)}><Icon name="plus" size={13} /></button>
                {/if}
              </span>
              {#if cfg.hotkeys[c.id]}<button class="icon-btn" aria-label={t('hotkeys.reset')} title={t('hotkeys.reset')} onclick={() => resetOne(c.id)}><Icon name="refresh" size={13} /></button>{:else}<span class="spacer"></span>{/if}
            </div>
          {/each}
        </div>
      {:else if tab === 'sync'}
        <h2>{t('settings.sync')}</h2>
        <div class="set-card sync-privacy">
          <div class="set-row"><div class="set-text"><div class="set-desc sync-privacy-text">{t('sync.privacy')} <button class="link-btn" data-sync="policy" onclick={() => void api.openUrl(PRIVACY_URL)}>{t('about.policy')}</button></div></div></div>
        </div>
        {#if !sync.info.available}
          <div class="banner warn sync-banner"><Icon name="alert" size={15} /><span class="grow"><b>{t('sync.unavailable')}</b> {t('sync.unavailable.d')}</span></div>
        {:else}
          {#if sync.info.mock}<div class="banner warn sync-banner"><Icon name="alert" size={15} /><span class="grow">{t('sync.mock')}</span></div>{/if}
          <div class="set-card">
            {#if !sync.info.connected}
              <div class="set-row">
                <div class="set-text">
                  <div class="set-name">{t('sync.connect')}</div>
                  <div class="set-desc">{sync.info.connecting ? t('sync.connecting') : t('sync.connect.d')}</div>
                </div>
                <div class="set-control">
                  {#if sync.info.connecting}
                    <button class="btn" onclick={() => void api.syncConnectCancel()}>{t('common.cancel')}</button>
                  {:else}
                    <button class="btn primary" data-sync="connect" onclick={() => void connect()}>{t('sync.connect')}</button>
                  {/if}
                </div>
              </div>
            {:else}
              <div class="set-row">
                <div class="set-text">
                  <div class="set-name">{t('sync.account')}</div>
                  <div class="set-desc sync-account" data-sync="account">{sync.info.account}</div>
                  {#if sync.info.reauth}<div class="set-desc sync-warn">{t('sync.reauth')}</div>{:else}<div class="set-desc">{t('sync.disconnect.d')}</div>{/if}
                </div>
                <div class="set-control">
                  {#if sync.info.reauth}<button class="btn primary" onclick={() => void connect()}>{t('sync.reauth.btn')}</button>{/if}
                  <button class="btn" data-sync="disconnect" onclick={() => void disconnect()}>{t('sync.disconnect')}</button>
                </div>
              </div>
            {/if}
          </div>

          {#if sync.info.connected && !sync.info.reauth}
            {#if !sync.info.vaultOpen}
              <div class="muted-text sync-gap">{t('sync.needVault')}</div>
            {:else}
              <div class="section-title">{sync.info.vaultName}</div>
              <div class="set-card">
                <div class="set-row">
                  <div class="set-text">
                    <div class="set-name" data-sync="status">{statusLine(sync.info)}</div>
                    <div class="set-desc">{t('sync.now.d')}</div>
                    {#if sync.info.running && sync.info.progress && sync.info.progress.total > 0}
                      <div class="sync-bar" role="progressbar" aria-valuemin="0" aria-valuemax={sync.info.progress.total} aria-valuenow={sync.info.progress.done}><span style:width={(100 * sync.info.progress.done) / sync.info.progress.total + '%'}></span></div>
                      <div class="set-desc sync-current">{sync.info.progress.current}</div>
                    {/if}
                  </div>
                  <div class="set-control">
                    {#if sync.info.running}
                      <button class="btn" onclick={() => void api.syncCancel()}>{t('sync.stop')}</button>
                    {:else}
                      <button class="btn primary" data-sync="now" onclick={() => void backUpNow()}>{t('sync.now')}</button>
                    {/if}
                  </div>
                </div>
                <div class="set-row">
                  <div class="set-text">
                    <div class="set-name">{t('sync.restore')}</div>
                    <div class="set-desc">{t('sync.restore.d')}</div>
                  </div>
                  <div class="set-control"><button class="btn" data-sync="restore" disabled={sync.info.running} onclick={() => void restore()}>{t('sync.restore')}</button></div>
                </div>
                <div class="set-row">
                  <div class="set-text">
                    <div class="set-name">{t('sync.interval')}</div>
                    <div class="set-desc">{t('sync.interval.d')}</div>
                  </div>
                  <div class="set-control">
                    <select value={sync.info.config.interval} aria-label={t('sync.interval')} onchange={(e) => void setConfig({ interval: e.currentTarget.value })}>
                      {#each INTERVALS as i (i)}<option value={i}>{t(('sync.interval.' + i) as Key)}</option>{/each}
                    </select>
                  </div>
                </div>
                <div class="set-row">
                  <div class="set-text">
                    <div class="set-name">{t('sync.excludes')}</div>
                    <div class="set-desc">{t('sync.excludes.d')}</div>
                  </div>
                  <div class="set-control">
                    <textarea class="input" rows="3" spellcheck="false" aria-label={t('sync.excludes')} value={sync.info.config.excludes.join('\n')} onchange={(e) => void setConfig({ excludes: e.currentTarget.value.split('\n').map((x) => x.trim()).filter(Boolean) })}></textarea>
                  </div>
                </div>
              </div>

              {#if sync.conflicts.length}
                <div class="banner warn sync-banner sync-conflicts" data-sync="conflicts">
                  <Icon name="alert" size={15} />
                  <div class="grow">
                    <div>{t('sync.conflictBanner')}</div>
                    <ul>
                      {#each sync.conflicts as f (f)}<li><button class="link-btn" onclick={() => (openFile(f, { newTab: true }), (ui.settingsOpen = false))}>{f}</button></li>{/each}
                    </ul>
                  </div>
                  <button class="btn small" onclick={() => (sync.conflicts = [])}>{t('common.ok')}</button>
                </div>
              {/if}

              <div class="section-title">{t('sync.history')}</div>
              <div class="set-card sync-history" data-sync="history">
                {#each sync.history as r (r.id)}
                  <div class="sync-run" class:bad={r.status !== 'ok'}>
                    <button class="sync-run-head" aria-expanded={openRuns.has(r.id)} onclick={() => toggleRun(r.id)}>
                      <Icon name={openRuns.has(r.id) ? 'chevronDown' : 'chevronRight'} size={13} />
                      <span class="sync-when">{when(r.started)}</span>
                      <span class="sync-status">{tr('sync.status.' + r.status)}</span>
                      <span class="sync-counts">
                        <span title={t('sync.up')}>↑ {r.uploaded}</span>
                        <span title={t('sync.down')}>↓ {r.downloaded}</span>
                        <span title={t('sync.conflicts')} class:hot={r.conflicts > 0}>⇄ {r.conflicts}</span>
                        <span title={t('sync.errors')} class:hot={r.errors > 0}>! {r.errors}</span>
                      </span>
                    </button>
                    {#if openRuns.has(r.id)}
                      <div class="sync-details">
                        <div class="muted-text">{tr('sync.trigger.' + r.trigger)}{r.deleted ? ` · ${t('sync.deleted')} ${r.deleted}` : ''}</div>
                        {#each r.details as d, i (i)}
                          <div class="sync-detail" class:bad={d.kind === 'error'} class:conf={d.kind === 'conflict'}><span class="k">{tr('sync.kind.' + d.kind)}</span><span class="p">{d.path}</span>{#if d.note}<span class="n">{d.note}</span>{/if}</div>
                        {:else}
                          <div class="muted-text">–</div>
                        {/each}
                      </div>
                    {/if}
                  </div>
                {:else}
                  <div class="muted-text sync-empty">{t('sync.history.empty')}</div>
                {/each}
              </div>
            {/if}
          {/if}
        {/if}
      {:else if tab === 'about'}
        <h2>{t('settings.about')}</h2>
        <div class="set-card">
          <div class="about-head">
            <img src="./icon.png" alt="" width="48" height="48" />
            <div>
              <div class="set-name">Notora {upd.version}</div>
              <div class="set-desc">{t('about.text')}</div>
            </div>
          </div>
          <div class="set-row">
            <div class="set-text">
              <div class="set-name">{t('about.updates')}</div>
              <div class="set-desc">
                {#if upd.checking}{t('update.checking')}
                {:else if upd.latest}{t('update.available', { version: upd.latest.tag.replace(/^v/, '') })}
                {:else if upd.checked && !upd.failed}{t('update.upToDate')}
                {:else if upd.failed}{t('update.checkFailed')}
                {:else}{t('update.notChecked')}{/if}
              </div>
            </div>
            <div class="set-control">
              {#if upd.latest}<button class="btn primary" onclick={() => void startUpdate()}>{t('update.install')}</button>{/if}
              <button class="btn" disabled={upd.checking} onclick={() => void checkNow()}>{t('update.checkNow')}</button>
            </div>
          </div>
          <div class="set-row">
            <div class="set-text">
              <div class="set-name">{t('about.privacy')}</div>
              <div class="set-desc">{t('about.privacyText')}</div>
            </div>
            <div class="set-control">
              <button class="btn" data-about="privacy" onclick={() => void api.openUrl(PRIVACY_URL)}>{t('about.policy')}</button>
              <button class="btn" data-about="website" onclick={() => void api.openUrl(SITE_URL)}>{t('about.website')}</button>
            </div>
          </div>
        </div>

        <div class="section-title">{t('support.title')}</div>
        <div class="set-card">
          <div class="set-row support-row">
            <div class="set-text">
              <div class="set-desc">{t('support.text')}</div>
              <button class="btn primary small support-btn" onclick={() => void api.openUrl('https://donatello.to/MicsGame')}><Icon name="heart" size={13} />{t('support.button')}</button>
            </div>
            <figure class="support-qr">
              <img src="./support-qr.png" width="128" height="128" alt="https://donatello.to/MicsGame" />
              <figcaption>{t('support.scan')}</figcaption>
            </figure>
          </div>
        </div>
      {:else}
        <h2>{t(('settings.' + tab) as Key)}</h2>
        {#each defs.filter((d) => d.tab === tab) as d (d.id)}
          {@render row(d)}
        {/each}
        {#if tab === 'start'}
          <div class="section-title">{t('start.widgets')}</div>
          <div class="set-card">
            {#each WIDGET_TYPES as wt (wt)}
              {@const idx = startPage.layout.widgets.findIndex((w) => w.type === wt)}
              {@const on = idx >= 0}
              <div class="set-row">
                <div class="set-text"><div class="set-name">{tr('widget.' + wt)}</div></div>
                <div class="set-control">
                  {#if on}
                    <select value={String(startPage.layout.widgets[idx].size)} aria-label={t('start.sizeLabel')} onchange={(e) => startPage.setSize(wt, Number(e.currentTarget.value) as 1 | 2 | 3)}>
                      <option value="1">{t('start.size', { n: 1 })}</option>
                      <option value="2">{t('start.size', { n: 2 })}</option>
                      <option value="3">{t('start.size', { n: 3 })}</option>
                    </select>
                    <button class="icon-btn" aria-label={t('start.up')} title={t('start.up')} disabled={idx === 0} onclick={() => startPage.move(wt, idx - 1)}>↑</button>
                    <button class="icon-btn" aria-label={t('start.down')} title={t('start.down')} disabled={idx === startPage.layout.widgets.length - 1} onclick={() => startPage.move(wt, idx + 1)}>↓</button>
                  {/if}
                  <button class="toggle" class:on role="switch" aria-checked={on} aria-label={tr('widget.' + wt)} onclick={() => (on ? startPage.remove(wt) : startPage.add(wt))}><span></span></button>
                </div>
              </div>
            {/each}
          </div>
          <button class="btn mt-btn" onclick={() => startPage.reset()}>{t('start.reset')}</button>
        {/if}
        {#if tab === 'editor' && !vault.info}<div class="muted-text">{t('settings.needVault')}</div>{/if}
      {/if}
      <datalist id="dl-notes">{#each noteFiles as p (p)}<option value={p}>{stemOf(basename(p))}</option>{/each}</datalist>
    </div>
  </div>
</div>
