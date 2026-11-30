<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { onMount } from 'svelte';
  import { api, onIndexReady, onVaultChanged } from './api';
  import ContextMenu from './components/ContextMenu.svelte';
  import EditorPane from './components/EditorPane.svelte';
  import HoverPreview from './components/HoverPreview.svelte';
  import LeftPanel from './components/LeftPanel.svelte';
  import Modals from './components/Modals.svelte';
  import RightPanel from './components/RightPanel.svelte';
  import Ribbon from './components/Ribbon.svelte';
  import Settings from './components/Settings.svelte';
  import TabStrip from './components/TabStrip.svelte';
  import Toasts from './components/Toasts.svelte';
  import UpdateOverlay from './components/UpdateOverlay.svelte';
  import Viewer from './components/Viewer.svelte';
  import BaseView from './components/BaseView.svelte';
  import BoardView from './components/BoardView.svelte';
  import CanvasView from './components/CanvasView.svelte';
  import StartPage from './components/StartPage.svelte';
  import Welcome from './components/Welcome.svelte';
  import { t } from './i18n/index.svelte';
  import { handleKey } from './state/commands';
  import { applyTheme, cfg, loadConfig, saveConfigNow } from './state/config.svelte';
  import { docs } from './state/docs.svelte';
  import { forgetFileUrls } from './state/env';
  import { emitFilesChanged } from './state/queries';
  import * as ops from './state/ops';
  import { ui } from './state/ui.svelte';
  import { checkNow, upd } from './state/update.svelte';
  import { vault } from './state/vault.svelte';
  import { LEFT_MAX, LEFT_MIN, RIGHT_MAX, RIGHT_MIN, ws } from './state/workspace.svelte';
  import { runDevArgs } from './dev/args';

  let booted = $state(false);

  // ───────────── hotkeys ─────────────
  function onKeydown(e: KeyboardEvent) {
    if (ui.recording || e.isComposing) return;
    // While a dialog is open only the dialog's own keys work.
    if (ui.modal || ui.settingsOpen) return;
    const el = e.target as HTMLElement | null;
    const inText = !!el?.closest?.('input, textarea, select') && !el.closest('.cm-editor');
    // Plain keys belong to the board and the canvas (F2 renames a card there); combinations still reach the app.
    if (el?.closest?.('.board, .canvas-body') && !e.ctrlKey && !e.metaKey && !e.altKey) return;
    if (handleKey(e, inText)) {
      e.preventDefault();
      e.stopPropagation();
    }
  }

  // ───────────── events from the vault ─────────────
  let changed = new Set<string>();
  let changeTimer: ReturnType<typeof setTimeout> | null = null;
  let metaTimer: ReturnType<typeof setTimeout> | null = null;

  async function flushChanges() {
    const paths = [...changed];
    changed = new Set();
    changeTimer = null;
    forgetFileUrls(paths);
    const before = new Set(vault.files);
    await vault.refresh();
    const structural = vault.files.length !== before.size || vault.files.some((f) => !before.has(f));
    emitFilesChanged({ paths, structural });
    const open = docs.paths().filter((p) => paths.some((c) => c === p || p.startsWith(c + '/')));
    const gone = await docs.external(open);
    // A file deleted outside the app closes its tab (unless it has unsaved edits, then a banner offers to save again).
    for (const p of gone) {
      const tab = ws.tabs.find(p);
      if (tab && !vault.files.includes(p)) {
        ws.tabs.close(tab.id, true);
        docs.forget([p]);
      }
    }
    if (metaTimer) clearTimeout(metaTimer);
    metaTimer = setTimeout(() => void vault.refreshMeta(), 400);
  }

  function onChanged(paths: string[]) {
    for (const p of paths) changed.add(p);
    if (!changeTimer) changeTimer = setTimeout(() => void flushChanges(), 120);
  }

  // ───────────── panel resizing ─────────────
  function drag(e: PointerEvent, side: 'left' | 'right') {
    const handle = e.currentTarget as HTMLElement;
    handle.setPointerCapture(e.pointerId);
    const startX = e.clientX;
    const start = side === 'left' ? ws.leftWidth : ws.rightWidth;
    const move = (ev: PointerEvent) => {
      const dx = ev.clientX - startX;
      if (side === 'left') ws.setLeftWidth(start + dx);
      else ws.setRightWidth(start - dx);
    };
    const up = () => {
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('pointerup', up);
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', up);
  }

  function nudge(e: KeyboardEvent, side: 'left' | 'right') {
    const d = e.key === 'ArrowLeft' ? -16 : e.key === 'ArrowRight' ? 16 : 0;
    if (!d) return;
    e.preventDefault();
    if (side === 'left') ws.setLeftWidth(ws.leftWidth + d);
    else ws.setRightWidth(ws.rightWidth - d);
  }

  // The layout and the open tabs are saved whenever they change.
  $effect(() => {
    JSON.stringify(ws.snapshot());
    ws.saveSoon();
  });

  $effect(() => {
    document.documentElement.lang = cfg.language ?? 'en';
    applyTheme();
  });

  $effect(() => {
    const name = vault.info?.name;
    void getCurrentWindow().setTitle(name ? `${name} — Notora` : 'Notora').catch(() => undefined);
  });

  onMount(() => {
    const unlisten: (() => void)[] = [];
    void (async () => {
      const marks: Record<string, number> = { scriptStart: Math.round(performance.now()) };
      const init = await api.init();
      marks.initState = Math.round(performance.now());
      upd.version = init.version;
      loadConfig(init.config, init.markerLanguage);
      applyTheme();
      unlisten.push(await onVaultChanged(onChanged));
      unlisten.push(
        await onIndexReady((s) => {
          vault.stats = s;
          void vault.refreshMeta();
        }),
      );
      const win = getCurrentWindow();
      unlisten.push(
        await win.onCloseRequested(async (e) => {
          e.preventDefault();
          // Save first, but never let a failing or slow save keep the window open.
          const flush = Promise.all([docs.saveAll(), ws.saveNow(), saveConfigNow()]).catch(() => undefined);
          await Promise.race([flush, new Promise((r) => setTimeout(r, 3000))]);
          try {
            await win.destroy();
          } catch {
            await api.exit();
          }
        }),
      );
      marks.listeners = Math.round(performance.now());
      const handled = await runDevArgs(init.args);
      marks.vaultOpen = Math.round(performance.now());
      if (!handled && cfg.startup === 'last' && cfg.lastVault) await ops.openVault(cfg.lastVault);
      booted = true;
      // Show the window once the first screen has been drawn, then report how long the start took.
      requestAnimationFrame(() =>
        requestAnimationFrame(async () => {
          await api.showWindow();
          if (init.args.includes('--report-startup')) {
            const again = await api.init();
            marks.firstPaint = Math.round(performance.now());
            await api.writeReport('startup.json', JSON.stringify({ startupMs: again.startupMs, notes: vault.stats?.notes ?? 0, marksMs: marks }));
          }
        }),
      );
      if (cfg.checkUpdates) setTimeout(() => void checkNow(true), 4000);
      if (init.autoUpdate) setTimeout(() => void checkNow(true), 500);
    })();
    const blur = () => void docs.saveAll();
    window.addEventListener('blur', blur);
    return () => {
      unlisten.forEach((f) => f());
      window.removeEventListener('blur', blur);
    };
  });

  const tab = $derived(ws.tabs.active);
</script>

<svelte:window onkeydowncapture={onKeydown} oncontextmenu={(e) => e.preventDefault()} />

<div class="app" class:booted>
  <Ribbon />
  {#if !vault.info}
    {#if booted}<Welcome />{/if}
  {:else}
    {#if ws.leftOpen}
      <div class="left-wrap" style:width="{ws.leftWidth}px"><LeftPanel /></div>
      <div class="resizer" role="separator" aria-orientation="vertical" aria-label={t('panel.resize')} aria-valuemin={LEFT_MIN} aria-valuemax={LEFT_MAX} aria-valuenow={ws.leftWidth} tabindex="0" onpointerdown={(e) => drag(e, 'left')} onkeydown={(e) => nudge(e, 'left')}></div>
    {/if}
    <main class="main">
      <TabStrip />
      <div class="main-body">
        {#if tab}
          {#key tab.id + '|' + tab.path + '|' + (tab.text ? 'text' : '')}
            {#if tab.kind === 'note' || tab.kind === 'code' || (tab.kind === 'base' && tab.text)}
              <EditorPane {tab} />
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
            <h2>{vault.info.name}</h2>
            <div class="empty-actions">
              <button class="btn" onclick={() => void ops.newNote()}>{t('empty.newNote')}</button>
              <button class="btn" onclick={() => void ops.openDaily()}>{t('empty.today')}</button>
              <button class="btn" onclick={() => ops.openSearch()}>{t('empty.search')}</button>
            </div>
            <p class="muted-text">{t('empty.hint')}</p>
          </div>
        {/if}
      </div>
    </main>
    {#if ws.rightOpen}
      <div class="resizer" role="separator" aria-orientation="vertical" aria-label={t('panel.resize')} aria-valuemin={RIGHT_MIN} aria-valuemax={RIGHT_MAX} aria-valuenow={ws.rightWidth} tabindex="0" onpointerdown={(e) => drag(e, 'right')} onkeydown={(e) => nudge(e, 'right')}></div>
      <div class="right-wrap" style:width="{ws.rightWidth}px"><RightPanel /></div>
    {/if}
  {/if}
</div>

<ContextMenu />
<Modals />
{#if ui.settingsOpen}<Settings />{/if}
<HoverPreview />
<UpdateOverlay />
<Toasts />
