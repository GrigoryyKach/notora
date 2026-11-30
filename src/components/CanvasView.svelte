<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { api } from '../api';
  import { mountReader } from '../editor/reader';
  import { i18n, t } from '../i18n/index.svelte';
  import { readDrawing, isExcalidrawMd, serializeDrawing } from '../lib/excalidrawFile';
  import { basename, dirname, isImage, isMd, join, labelOf } from '../lib/paths';
  import { cfg, isDark } from '../state/config.svelte';
  import { docs } from '../state/docs.svelte';
  import { makeEnv } from '../state/env';
  import * as ops from '../state/ops';
  import { pickDialog, ui } from '../state/ui.svelte';
  import { vault } from '../state/vault.svelte';
  import type { TabState } from '../types';
  import type { CanvasController } from '../canvas/host';
  import { canvasRegistry } from '../canvas/registry';
  import Icon from './Icon.svelte';

  let { tab }: { tab: TabState } = $props();
  // svelte-ignore state_referenced_locally
  const path = tab.path;
  const readOnly = isExcalidrawMd(path);

  let el: HTMLDivElement | undefined = $state();
  let ctl: CanvasController | null = null;
  let error = $state<string | null>(null);
  let loading = $state(true);
  let destroyed = false;
  /** The text this view last wrote into the document, to tell its own saves from changes on disk. */
  let written = '';
  let dark = $state(isDark());

  const flag = $derived(docs.flag(path));

  function sysTheme() {
    dark = isDark();
  }

  const MIME: Record<string, string> = { png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', svg: 'image/svg+xml', bmp: 'image/bmp', avif: 'image/avif' };

  function mountNote(host: HTMLElement, notePath: string): (() => void) | void {
    const r = vault.links.resolve(notePath, path).path ?? (vault.files.includes(notePath) ? notePath : null);
    if (!r) {
      host.textContent = notePath;
      host.classList.add('nt-canvas-missing');
      return;
    }
    let cleanup: (() => void) | null = null;
    let dead = false;
    void api
      .read(r)
      .then(({ text }) => {
        if (!dead) cleanup = mountReader(host, text.slice(0, 20000), makeEnv(r, 1));
      })
      .catch(() => (host.textContent = r));
    return () => {
      dead = true;
      cleanup?.();
    };
  }

  async function mount() {
    try {
      const doc = await docs.ensure(path);
      if (destroyed || !el) return;
      const data = readDrawing(path, doc.text);
      written = doc.text;
      // The canvas, React and Excalidraw are one chunk that is only fetched here.
      const host = await import('../canvas/host');
      if (destroyed || !el) return;
      ctl = host.mountCanvas(el, {
        data,
        dark,
        lang: i18n.lang,
        readOnly,
        grid: vault.settings.canvasGrid,
        onText: (text) => {
          if (readOnly) return;
          written = text;
          docs.edit(path, text);
        },
        openNote: (target, newTab) => void ops.openLink(target, null, newTab, path),
        mountNote,
      });
      canvasRegistry.current = ctl;
      loading = false;
    } catch (e) {
      error = String(e instanceof Error ? e.message : e);
      loading = false;
    }
  }

  onMount(() => {
    void mount();
    const mq = matchMedia('(prefers-color-scheme: dark)');
    mq.addEventListener('change', sysTheme);
    return () => mq.removeEventListener('change', sysTheme);
  });

  onDestroy(() => {
    destroyed = true;
    if (canvasRegistry.current === ctl) canvasRegistry.current = null;
    ctl?.destroy();
    ctl = null;
  });

  $effect(() => {
    cfg.theme;
    dark = isDark();
  });
  $effect(() => {
    const d = dark;
    const l = i18n.lang;
    ctl?.update({ dark: d, lang: l });
  });

  // A change from outside (another program, a sync) replaces the drawing.
  $effect(() => {
    flag.rev;
    const d = docs.get(path);
    if (!ctl || !d || d.text === written) return;
    try {
      ctl.load(readDrawing(path, d.text));
      written = d.text;
    } catch {
      /* keep what is on screen */
    }
  });

  // Ctrl+click on an element that links to a note opens the note.
  function onPointerUp(e: PointerEvent) {
    if (!e.ctrlKey && !e.metaKey) return;
    const s = ctl?.selectedLink();
    if (!s?.link) return;
    const target = s.link.startsWith('[[') ? s.link.slice(2, -2).split('|')[0] : s.link.startsWith('notora-note:') ? s.link.slice('notora-note:'.length) : null;
    if (target) {
      e.preventDefault();
      void ops.openLink(target, null, true, path);
    }
  }

  // ───────────── actions ─────────────

  const noteItems = () => vault.notes.filter((p) => !/\.excalidraw\.md$/i.test(p)).map((p) => ({ id: p, label: labelOf(basename(p)), detail: dirname(p) }));

  async function linkNote() {
    if (!ctl?.selectedLink()) {
      ui.toast(t('canvas.selectFirst'), 'error');
      return;
    }
    const r = await pickDialog({ placeholder: t('canvas.pickNote'), empty: t('picker.empty'), items: noteItems });
    if (!r) return;
    ctl.setSelectedLink(`[[${labelOf(basename(r.id))}]]`);
  }

  function unlink() {
    if (!ctl?.setSelectedLink('')) ui.toast(t('canvas.selectFirst'), 'error');
  }

  async function embedNote() {
    const r = await pickDialog({ placeholder: t('canvas.pickNote'), empty: t('picker.empty'), items: noteItems });
    if (r && ctl) ctl.insertNote(r.id);
  }

  async function embedImage() {
    const imgs = vault.files.filter(isImage);
    const r = await pickDialog({ placeholder: t('canvas.pickImage'), empty: t('canvas.noImages'), items: () => imgs.map((p) => ({ id: p, label: basename(p), detail: dirname(p) })) });
    if (!r || !ctl) return;
    try {
      const bytes = await api.readBytes(r.id);
      const ext = r.id.slice(r.id.lastIndexOf('.') + 1).toLowerCase();
      const mime = MIME[ext] ?? 'image/png';
      const url = await new Promise<string>((res, rej) => {
        const fr = new FileReader();
        fr.onload = () => res(String(fr.result));
        fr.onerror = () => rej(fr.error);
        fr.readAsDataURL(new Blob([bytes as BlobPart], { type: mime }));
      });
      await ctl.insertImage(url, mime);
    } catch (e) {
      ui.toast(ops.errorText(e), 'error');
    }
  }

  async function freeName(stem: string, ext: string): Promise<string> {
    const dir = dirname(path);
    for (let n = 0; n < 500; n++) {
      const p = join(dir, n === 0 ? `${stem}${ext}` : `${stem} ${n}${ext}`);
      if (!(await api.exists(p))) return p;
    }
    return join(dir, `${stem} ${Date.now()}${ext}`);
  }

  const stem = () => labelOf(basename(path));

  async function exportAs(kind: 'png' | 'svg') {
    if (!ctl) return;
    try {
      const o = { background: vault.settings.canvasExportBackground, scale: vault.settings.canvasExportScale === '1' ? 1 : 2, dark };
      const out = await freeName(stem(), '.' + kind);
      if (kind === 'png') await api.writeBytes(out, Array.from(await ctl.exportPng(o)));
      else await api.createFile(out, await ctl.exportSvg(o));
      await vault.refresh();
      ui.toast(t('canvas.exported', { path: out }));
    } catch (e) {
      ui.toast(ops.errorText(e), 'error');
    }
  }

  async function saveAsExcalidraw() {
    if (!ctl) return;
    try {
      const s = ctl.scene();
      const out = await freeName(stem(), '.excalidraw');
      await api.createFile(out, serializeDrawing(s.elements, s.appState, s.files));
      await vault.refresh();
      ops.openFile(out, { newTab: true });
      ui.toast(t('canvas.saved', { path: out }));
    } catch (e) {
      ui.toast(ops.errorText(e), 'error');
    }
  }

  // Dropping a note or an image from the file tree onto the canvas.
  function onDrop(e: DragEvent) {
    const paths = (e.dataTransfer?.getData('text/plain') ?? '').split('\n').filter((p) => vault.files.includes(p));
    if (!paths.length || !ctl) return;
    e.preventDefault();
    e.stopPropagation();
    for (const p of paths) {
      if (isMd(p)) ctl.insertNote(p);
    }
  }
  function onDragOver(e: DragEvent) {
    if (e.dataTransfer?.types.includes('text/plain')) e.preventDefault();
  }
</script>

<div class="viewer canvas-view">
  <div class="viewer-bar canvas-bar">
    {#if readOnly}
      <span class="canvas-ro">{t('canvas.readonly')}</span>
      <button class="btn small" onclick={() => void saveAsExcalidraw()}>{t('canvas.saveAs')}</button>
    {:else}
      <div class="canvas-tools">
        <button class="btn small" title={t('canvas.linkNote.d')} onclick={() => void linkNote()}><Icon name="link" size={13} />{t('canvas.linkNote')}</button>
        <button class="btn small" onclick={unlink}>{t('canvas.unlink')}</button>
        <button class="btn small" onclick={() => void embedNote()}><Icon name="fileText" size={13} />{t('canvas.embedNote')}</button>
        <button class="btn small" onclick={() => void embedImage()}><Icon name="image" size={13} />{t('canvas.embedImage')}</button>
      </div>
    {/if}
    <div class="canvas-tools right">
      <button class="icon-btn" title={t('canvas.fit')} aria-label={t('canvas.fit')} onclick={() => ctl?.fit()}><Icon name="fit" size={15} /></button>
      <button class="btn small" onclick={() => void exportAs('png')}><Icon name="download" size={13} />PNG</button>
      <button class="btn small" onclick={() => void exportAs('svg')}><Icon name="download" size={13} />SVG</button>
    </div>
  </div>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="canvas-body" onpointerupcapture={onPointerUp} ondrop={onDrop} ondragover={onDragOver}>
    <div class="canvas-host" bind:this={el}></div>
    {#if loading}<div class="canvas-msg muted-text">{t('canvas.loading')}</div>{/if}
    {#if error}<div class="canvas-msg bad">{t('canvas.failed', { error })}</div>{/if}
  </div>
</div>
