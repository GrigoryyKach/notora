<script lang="ts" module>
// Drawing work is spread over frames: about 5 ms of it per frame.
const queue: (() => void)[] = [];
let pumping = false;
function pump() {
  const t0 = performance.now();
  while (queue.length && performance.now() - t0 < 5) queue.shift()!();
  if (queue.length) requestAnimationFrame(pump);
  else pumping = false;
}
/** The drawn markup of cards by (note, text): a card that has been drawn once is shown from here, without an editor. */
const snapshots = new Map<string, string>();
function remember(key: string, html: string) {
  snapshots.delete(key);
  snapshots.set(key, html);
  if (snapshots.size > 400) snapshots.delete(snapshots.keys().next().value as string);
}
function later(fn: () => void) {
  queue.push(fn);
  if (!pumping) {
    pumping = true;
    requestAnimationFrame(pump);
  }
}
</script>

<script lang="ts">
  import { EditorView, keymap } from '@codemirror/view';
  import { Prec, StateEffect } from '@codemirror/state';
  import { onDestroy, onMount } from 'svelte';
  import { api } from '../api';
  import { mountReader } from '../editor/reader';
  import { noteState } from '../editor/setup';
  import { t } from '../i18n/index.svelte';
  import { cssColor, type CanvasNode } from '../lib/jsoncanvas';
  import { sliceForAnchor } from '../lib/anchor';
  import { basename, extOf, isImage, isMd, labelOf } from '../lib/paths';
  import { fileUrl, makeEnv } from '../state/env';
  import { vault } from '../state/vault.svelte';
  import Icon from './Icon.svelte';

  interface Props {
    node: CanvasNode;
    path: string;
    selected: boolean;
    editing: boolean;
    /** Zoomed far out: a plain box with a title instead of rendered content. */
    lite: boolean;
    onEnd: (then: 'none' | 'sibling' | 'child') => void;
  }
  let { node, path, selected, editing, lite, onEnd }: Props = $props();

  const env = () => makeEnv(path, 1);
  const color = $derived(cssColor(node.color));

  /**
   * Renders Markdown into the element and keeps it in step with the text. A card first shows its plain text and is drawn
   * properly a moment later, a few at a time, so zooming in on a crowded board never stalls a frame.
   */
  function md(el: HTMLElement, text: string) {
    let cleanup: (() => void) | null = null;
    let dead = false;
    let ticket = 0;
    let timer: ReturnType<typeof setTimeout> | null = null;
    const draw = (t: string) => {
      const mine = ++ticket;
      if (timer) clearTimeout(timer);
      cleanup?.();
      cleanup = null;
      const key = path + '|' + t;
      const have = snapshots.get(key);
      if (have !== undefined) {
        el.classList.remove('plain');
        el.innerHTML = have;
        return;
      }
      el.textContent = t.slice(0, 600);
      el.classList.add('plain');
      later(() => {
        if (dead || mine !== ticket) return;
        el.replaceChildren();
        el.classList.remove('plain');
        cleanup = mountReader(el, t, env());
        // Once everything in it has settled the editor is thrown away and the card keeps the drawn markup: a crowded board
        // then holds plain DOM, not hundreds of editors.
        timer = setTimeout(() => {
          if (dead || mine !== ticket || !cleanup) return;
          const html = el.innerHTML;
          cleanup();
          cleanup = null;
          el.innerHTML = html;
          remember(key, html);
        }, /!\[\[|```|\$\$/.test(t) ? 1500 : 350);
      });
    };
    draw(text);
    return {
      update: (next: string) => draw(next),
      destroy() {
        dead = true;
        if (timer) clearTimeout(timer);
        cleanup?.();
      },
    };
  }

  /** A click on a link in a card that is drawn as plain markup. */
  function openFromCard(e: MouseEvent) {
    const a = (e.target as HTMLElement).closest<HTMLElement>('[data-link]');
    if (!a) return;
    e.preventDefault();
    e.stopPropagation();
    env().openLink(a.dataset.link ?? '', a.dataset.anchor ?? null, e.ctrlKey || e.metaKey);
  }

  // ───────────── file nodes ─────────────
  let fileText = $state<string | null>(null);
  let fileImg = $state<string | null>(null);
  let missing = $state(false);
  const file = $derived(node.type === 'file' ? String(node.file ?? '') : '');

  $effect(() => {
    const f = file;
    if (!f || lite) return;
    let live = true;
    fileText = null;
    fileImg = null;
    missing = !vault.files.includes(f);
    if (missing) return;
    if (isImage(f)) void fileUrl(f).then((u) => live && (fileImg = u));
    else if (isMd(f)) {
      void api
        .read(f)
        .then((r) => live && (fileText = sliceForAnchor(r.text, String(node.subpath ?? '').replace(/^#/, '') || null).slice(0, 12000)))
        .catch(() => live && (missing = true));
    }
    return () => {
      live = false;
    };
  });

  // ───────────── inline editing (the live-preview editor) ─────────────
  let host: HTMLDivElement | undefined = $state();
  let view: EditorView | null = null;

  const completion = {
    files: () => vault.files,
    aliases: () => vault.aliases,
    tags: () => vault.tags.map((x) => x.tag),
    resolve: (target: string) => vault.links.resolve(target, path).path,
    noteInfo: (p: string) => api.noteInfo(p),
  };

  function startEdit() {
    if (!host || view) return;
    const finish = (then: 'none' | 'sibling' | 'child') => () => {
      onEnd(then);
      return true;
    };
    view = new EditorView({
      parent: host,
      state: noteState({
        doc: String(node.text ?? ''),
        mode: 'live',
        env: makeEnv(path),
        completion,
        spellcheck: false,
        pairs: { brackets: vault.settings.autoPairBrackets, markdown: vault.settings.autoPairMarkdown },
        onChange: (text) => {
          node.text = text;
        },
      }),
    });
    // Mind-map keys: Enter adds a sibling, Tab a child, Shift+Enter a new line, Escape ends the edit.
    view.dispatch({
      effects: StateEffect.appendConfig.of(
        Prec.highest(
          keymap.of([
            { key: 'Enter', run: (v) => (completionOpen(v) ? false : finish('sibling')()) },
            { key: 'Tab', run: (v) => (completionOpen(v) ? false : finish('child')()) },
            { key: 'Escape', run: finish('none') },
            { key: 'Mod-Enter', run: finish('none') },
          ]),
        ),
      ),
    });
    view.focus();
    view.dispatch({ selection: { anchor: view.state.doc.length } });
  }

  const completionOpen = (v: EditorView) => !!v.dom.ownerDocument.querySelector('.cm-tooltip-autocomplete');

  $effect(() => {
    if (editing && node.type === 'text') queueMicrotask(startEdit);
    else if (view) {
      view.destroy();
      view = null;
    }
  });

  let groupInput: HTMLInputElement | undefined = $state();
  $effect(() => {
    if (editing && node.type === 'group') queueMicrotask(() => groupInput?.focus());
  });

  onMount(() => undefined);
  onDestroy(() => {
    view?.destroy();
    view = null;
  });

  const host_ = (u: string) => {
    try {
      return new URL(u).host || u;
    } catch {
      return u;
    }
  };
  const title = $derived(node.type === 'text' ? String(node.text ?? '').split('\n')[0].replace(/^#+\s*/, '').slice(0, 80) : node.type === 'file' ? labelOf(basename(file)) : node.type === 'link' ? host_(String(node.url ?? '')) : String(node.label ?? ''));
</script>

<div class="bnode-inner" class:lite style:--ncolor={color}>
  {#if node.type === 'group'}
    {#if editing}
      <input
        class="bgroup-input"
        bind:this={groupInput}
        value={String(node.label ?? '')}
        placeholder={t('board.groupLabel')}
        onpointerdown={(e) => e.stopPropagation()}
        oninput={(e) => (node.label = e.currentTarget.value)}
        onblur={() => onEnd('none')}
        onkeydown={(e) => (e.key === 'Enter' || e.key === 'Escape') && (e.preventDefault(), onEnd('none'))}
      />
    {:else}
      <span class="bgroup-label">{node.label ?? ''}</span>
    {/if}
  {:else if lite}
    <div class="blite">{#if node.type === 'file'}<Icon name={isImage(file) ? 'image' : 'fileText'} size={14} />{/if}{title}</div>
  {:else if node.type === 'text'}
    {#if editing}
      <div class="bnode-edit" bind:this={host} onpointerdown={(e) => e.stopPropagation()}></div>
    {:else}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="bnode-body bnode-md" use:md={String(node.text ?? '')} onclick={openFromCard}></div>
    {/if}
  {:else if node.type === 'file'}
    <div class="bnode-head"><Icon name={isImage(file) ? 'image' : isMd(file) ? 'fileText' : 'file'} size={13} /><span>{labelOf(basename(file))}{node.subpath ? ` ${node.subpath}` : ''}</span></div>
    <div class="bnode-body bnode-scroll" class:selected>
      {#if missing}
        <div class="muted-text">{t('board.missing', { file })}</div>
      {:else if isImage(file)}
        {#if fileImg}<img class="bnode-img" src={fileImg} alt={basename(file)} draggable="false" />{/if}
      {:else if isMd(file)}
        {#if fileText !== null}<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
        <div class="bnode-md" use:md={fileText} onclick={openFromCard}></div>{/if}
      {:else}
        <div class="bnode-placeholder"><Icon name="file" size={28} /><div>{extOf(file) === 'pdf' ? t('board.pdf') : basename(file)}</div></div>
      {/if}
    </div>
  {:else if node.type === 'link'}
    <div class="bnode-link">
      <Icon name="link" size={16} />
      <div class="bnode-link-text">
        <div class="bnode-link-host">{host_(String(node.url ?? ''))}</div>
        <div class="bnode-link-url">{node.url}</div>
      </div>
    </div>
  {:else}
    <div class="blite">{String(node.type)}</div>
  {/if}
</div>
