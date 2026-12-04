<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { emit, listen } from '@tauri-apps/api/event';
  import { onMount } from 'svelte';
  import { api, onIndexReady, onVaultChanged } from './api';
  import ContextMenu from './components/ContextMenu.svelte';
  import HoverPreview from './components/HoverPreview.svelte';
  import LeftPanel from './components/LeftPanel.svelte';
  import Modals from './components/Modals.svelte';
  import RightPanel from './components/RightPanel.svelte';
  import Ribbon from './components/Ribbon.svelte';
  import Settings from './components/Settings.svelte';
  import PaneTree from './components/PaneTree.svelte';
  import PdfDialog from './components/PdfDialog.svelte';
  import Toasts from './components/Toasts.svelte';
  import UpdateOverlay from './components/UpdateOverlay.svelte';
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
  import { initSync } from './state/sync.svelte';
  import { vault } from './state/vault.svelte';
  import { LEFT_MAX, LEFT_MIN, RIGHT_MAX, RIGHT_MIN, ws } from './state/workspace.svelte';
  import { runDevArgs } from './dev/args';

  let booted = $state(false);
  // A second window is opened by the app with `?window=2` (and `&open=<file>`); it joins the vault that is already open.
  const query = new URLSearchParams(location.search);
  const secondary = query.get('window') === '2';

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
      if (ws.hasPath(p) && !vault.files.includes(p)) {
        for (const l of ws.leaves()) {
          const tab = l.tabs.find(p);
          if (tab) l.tabs.close(tab.id, true);
        }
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

  /** Self-test only (`&probe=1`): tells the first window what this one has of a file, so the test can see an edit arrive. */
  function startProbe(path: string | null) {
    let last = '';
    void emit('notora-probe', { ready: true, files: vault.files.length });
    setInterval(() => {
      const d = path ? docs.get(path) : null;
      if (d && d.text !== last) {
        last = d.text;
        void emit('notora-probe', { path, text: d.text.slice(0, 4000) });
      }
    }, 250);
  }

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
          if (secondary) {
            try {
              await win.destroy();
            } catch {
              /* the window goes away with the app */
            }
            return;
          }
          // The main window closes every window: the others save their open files first.
          try {
            const others = (await api.windowCount()) - 1;
            if (others > 0) {
              let acks = 0;
              const un = await listen('notora-flushed', () => acks++);
              await emit('notora-flush');
              for (let i = 0; i < 40 && acks < others; i++) await new Promise((r) => setTimeout(r, 100));
              un();
            }
          } catch {
            /* closing anyway */
          }
          await api.exit();
        }),
      );
      // Another window asks this one to save what it has open (the main window is closing).
      unlisten.push(
        await listen('notora-flush', async () => {
          await Promise.race([Promise.all([docs.saveAll(), ws.saveNow()]).catch(() => undefined), new Promise((r) => setTimeout(r, 2000))]);
          await emit('notora-flushed');
        }),
      );
      marks.listeners = Math.round(performance.now());
      if (secondary) {
        ws.stateFile = 'workspace-window.json';
        ws.compact = true;
        await ops.attachVault(query.get('open'));
        if (query.get('probe')) {
          startProbe(query.get('open'));
          // Self-test only: the first window asks this one to close.
          unlisten.push(await listen('notora-probe-close', () => void win.destroy()));
        }
        booted = true;
        return;
      }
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
      void initSync();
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
      <PaneTree node={ws.root} />
    </main>
    {#if ws.rightOpen}
      <div class="resizer" role="separator" aria-orientation="vertical" aria-label={t('panel.resize')} aria-valuemin={RIGHT_MIN} aria-valuemax={RIGHT_MAX} aria-valuenow={ws.rightWidth} tabindex="0" onpointerdown={(e) => drag(e, 'right')} onkeydown={(e) => nudge(e, 'right')}></div>
      <div class="right-wrap" style:width="{ws.rightWidth}px"><RightPanel /></div>
    {/if}
  {/if}
</div>

<ContextMenu />
{#if ui.settingsOpen}<Settings />{/if}
<!-- After Settings: dialogs opened from Settings (a picker, a confirmation) must stack on top of it. -->
<Modals />
<PdfDialog />
<HoverPreview />
<UpdateOverlay />
<Toasts />
