<script lang="ts">
  import type { Extension } from '@codemirror/state';
  import { EditorView } from '@codemirror/view';
  import { onDestroy, onMount, tick } from 'svelte';
  import { api } from '../api';
  import { goToLine } from '../editor/actions';
  import { pairExtensions } from '../editor/pairs';
  import { attrExtension, attrSlot, codeState, languageSlot, modeExtension, modeSlot, noteState, pairSlot } from '../editor/setup';
  import { i18n, t, tr } from '../i18n/index.svelte';
  import { findAnchorLine } from '../lib/anchor';
  import { basename, isMd, stemOf, validateName } from '../lib/paths';
  import { findFrontmatter, type TextChange } from '../lib/properties';
  import { bridge, jumpState, takeJump } from '../state/bridge.svelte';
  import { docs } from '../state/docs.svelte';
  import { makeEnv } from '../state/env';
  import * as ops from '../state/ops';
  import { commandById } from '../state/commands';
  import { ui, type MenuItem } from '../state/ui.svelte';
  import { vault } from '../state/vault.svelte';
  import { ws } from '../state/workspace.svelte';
  import type { TabState } from '../types';
  import Icon from './Icon.svelte';
  import Properties from './Properties.svelte';

  let { tab, paneId = '' }: { tab: TabState; paneId?: string } = $props();

  // One pane per tab and file (the parent keys it on both), so these are fixed for the life of the pane.
  // svelte-ignore state_referenced_locally
  const path = tab.path;
  // svelte-ignore state_referenced_locally
  const kind = tab.kind === 'code' || tab.kind === 'base' ? 'code' : 'note';

  let host: HTMLDivElement | undefined = $state();
  let scroller: HTMLDivElement | undefined = $state();
  let titleEl: HTMLInputElement | undefined = $state();
  let view: EditorView | null = null;
  let loadError = $state<string | null>(null);
  let ready = $state(false);
  let destroyed = false;
  let fmBlock = $state('');
  let addTick = $state(0);
  let title = $state('');
  let titleError = $state<string | null>(null);
  let saveScroll: ReturnType<typeof setTimeout> | null = null;

  const flag = $derived(docs.flag(path));
  const nameOf = (p: string) => (kind === 'note' && isMd(p) ? stemOf(basename(p)) : basename(p));
  $effect(() => {
    // The name follows renames from elsewhere (tree, menu).
    title = nameOf(tab.path);
  });

  const completion = {
    files: () => vault.files,
    aliases: () => vault.aliases,
    tags: () => vault.tags.map((x) => x.tag),
    resolve: (target: string) => vault.links.resolve(target, path).path,
    noteInfo: (p: string) => api.noteInfo(p),
  };

  function trackFrontmatter(text: string) {
    const fm = findFrontmatter(text);
    const block = fm ? text.slice(0, fm.to) : '';
    if (block !== fmBlock) fmBlock = block;
  }

  async function mount() {
    try {
      const doc = await docs.ensure(path);
      if (destroyed || !host) return;
      let state = doc.state;
      // A state kept by another pane may be older than the text: edits made there since are not in it.
      if (state && state.doc.length === doc.text.length ? state.doc.toString() !== doc.text : !!state) state = null;
      if (!state) {
        if (kind === 'note') {
          state = noteState({ doc: doc.text, mode: tab.mode, env: makeEnv(path), completion, spellcheck: vault.settings.spellcheck, pairs: { brackets: vault.settings.autoPairBrackets, markdown: vault.settings.autoPairMarkdown }, onChange: (text) => docs.edit(path, text), hint: t('editor.empty') });
        } else {
          const c = codeState({ doc: doc.text, name: basename(path), spellcheck: false, onChange: (text) => docs.edit(path, text) });
          state = c.state;
          void c.load.then((ext: Extension | null) => {
            if (ext && view && !destroyed) view.dispatch({ effects: languageSlot.reconfigure(ext) });
          });
        }
      }
      view = new EditorView({ state, parent: host });
      if (kind === 'note') {
        trackFrontmatter(view.state.doc.toString());
        view.dispatch({ effects: modeSlot.reconfigure(modeExtension(tab.mode, makeEnv(path))) });
      } else if (!doc.state) {
        // The language of a fresh code state is loaded above; a kept state already has it.
      }
      ready = true;
      bridge.set({
        paneId,
        view,
        path,
        kind,
        focusTitle: () => void tick().then(() => (titleEl?.focus(), titleEl?.select())),
        addProperty: () => {
          if (kind !== 'note') return;
          if (tab.mode === 'source') addPropertyInSource();
          else addTick++;
        },
      });
      // Restore the cursor and scroll of the tab.
      const head = Math.min(tab.cursor, view.state.doc.length);
      view.dispatch({ selection: { anchor: head } });
      await tick();
      if (scroller) scroller.scrollTop = tab.scroll;
      applyJump();
      if (!ui.modal && !document.activeElement?.closest('input, textarea, .tree')) view.focus();
    } catch (e) {
      loadError = String(e);
      if (!destroyed) {
        ui.toast(ops.errorText(e), 'error');
        const id = tab.id;
        setTimeout(() => ws.tabs.close(id, true), 0);
      }
    }
  }

  function applyJump() {
    if (!view || !docs.get(path)) return;
    const j = takeJump(path);
    if (!j) return;
    let line = j.line;
    if (line === undefined && j.anchor) {
      const found = findAnchorLine(view.state.doc.toString(), j.anchor);
      if (found === null) ui.toast(t('link.anchorMissing', { anchor: j.anchor }), 'error');
      else line = found;
    }
    if (line !== undefined) {
      goToLine(view, line);
      view.focus();
    }
  }

  // A link to another part of the note already on screen.
  $effect(() => {
    jumpState.n;
    if (ready) applyJump();
  });

  // Mode, link resolution and spellcheck are applied to the live editor.
  $effect(() => {
    const mode = tab.mode;
    vault.links;
    const spell = vault.settings.spellcheck;
    if (!ready || !view || kind !== 'note') return;
    view.dispatch({
      effects: [
        modeSlot.reconfigure(modeExtension(mode, makeEnv(path))),
        attrSlot.reconfigure(attrExtension(spell)),
        pairSlot.reconfigure(pairExtensions({ brackets: vault.settings.autoPairBrackets, markdown: vault.settings.autoPairMarkdown })),
      ],
    });
  });

  // The file was replaced from disk (changed outside, or "take theirs"): rebuild the editor from the new text.
  let lastRev = docs.flag(path).rev;
  $effect(() => {
    const rev = flag.rev;
    if (rev === lastRev || !view || !host) return;
    lastRev = rev;
    const doc = docs.get(path);
    if (!doc) return;
    const head = Math.min(view.state.selection.main.head, doc.text.length);
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: doc.text }, selection: { anchor: head }, userEvent: 'external' });
    doc.state = null;
    if (kind === 'note') trackFrontmatter(doc.text);
  });

  // The same file in another pane: its edits come in here (the text of the document is the one truth).
  $effect(() => {
    docs.textTick;
    const d = docs.get(path);
    if (!view || !d || destroyed) return;
    if (view.state.doc.length === d.text.length && view.state.doc.toString() === d.text) return;
    const head = Math.min(view.state.selection.main.head, d.text.length);
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: d.text }, selection: { anchor: head }, userEvent: 'external' });
  });

  // Keep the properties block in step with edits (cheap: a regex anchored at the start of the document).
  $effect(() => {
    docs.textTick;
    if (view && kind === 'note') trackFrontmatter(view.state.doc.toString());
  });

  function applyChange(c: TextChange) {
    if (!view) return;
    view.dispatch({ changes: { from: c.from, to: c.to, insert: c.insert }, userEvent: 'input.properties' });
  }

  function addPropertyInSource() {
    if (!view) return;
    const doc = view.state.doc.toString();
    const fm = findFrontmatter(doc);
    if (fm) {
      // A new line just before the closing `---` of the header.
      const at = doc.slice(0, fm.to).replace(/(---|\.\.\.)[ \t]*(\r?\n)?$/, '').length;
      view.dispatch({ changes: { from: at, insert: 'property: \n' }, selection: { anchor: at + 10 } });
    } else {
      view.dispatch({ changes: { from: 0, insert: '---\nproperty: \n---\n' }, selection: { anchor: 14 } });
    }
    view.focus();
  }

  // ───────────── title ─────────────
  function onTitleInput() {
    const p = validateName(title);
    titleError = p === 'chars' ? t('name.chars') : p === 'ending' ? t('name.ending') : p === 'reserved' ? t('name.reserved') : p === 'long' ? t('name.long') : null;
  }

  async function commitTitle() {
    const v = title.trim();
    titleError = null;
    if (!v || v === nameOf(tab.path)) {
      title = nameOf(tab.path);
      return;
    }
    const p = validateName(v);
    if (p) {
      ui.toast(tr('name.' + p), 'error');
      title = nameOf(tab.path);
      return;
    }
    // Pending edits go to disk first; the file is then renamed and the pane is rebuilt for the new path.
    await docs.save(path);
    const to = await ops.renamePath(tab.path, v);
    if (!to) title = nameOf(tab.path);
  }

  function onTitleKey(e: KeyboardEvent) {
    e.stopPropagation();
    if (e.key === 'Enter') {
      e.preventDefault();
      titleEl?.blur();
      view?.focus();
    } else if (e.key === 'Escape') {
      title = nameOf(tab.path);
      titleError = null;
      titleEl?.blur();
      view?.focus();
    }
  }

  // ───────────── scroll, paste ─────────────
  function onScroll() {
    if (saveScroll) clearTimeout(saveScroll);
    saveScroll = setTimeout(() => {
      if (scroller) tab.scroll = scroller.scrollTop;
      if (view) tab.cursor = view.state.selection.main.head;
      ws.saveSoon();
    }, 250);
  }

  async function onPaste(e: ClipboardEvent) {
    if (kind !== 'note' || !view || tab.mode === 'reading') return;
    const item = [...(e.clipboardData?.items ?? [])].find((i) => i.kind === 'file' && i.type.startsWith('image/'));
    const file = item?.getAsFile();
    if (!file) return;
    e.preventDefault();
    const ext = file.type.split('/')[1]?.replace('jpeg', 'jpg').replace(/[^a-z0-9]/gi, '') || 'png';
    const d = new Date();
    const pad = (n: number) => String(n).padStart(2, '0');
    const stamp = `${d.getFullYear()}${pad(d.getMonth() + 1)}${pad(d.getDate())}${pad(d.getHours())}${pad(d.getMinutes())}${pad(d.getSeconds())}`;
    const folder = vault.settings.attachmentsFolder.trim().replace(/^\/+|\/+$/g, '');
    const name = `${t('editor.pastedImage')} ${stamp}.${ext}`;
    try {
      const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
      await api.writeBytes(folder ? `${folder}/${name}` : name, bytes);
      await vault.refresh();
      view.dispatch(view.state.replaceSelection(`![[${name}]]`));
    } catch (err) {
      ops.fail(err);
    }
  }

  function run(id: string) {
    void commandById(id)?.run();
  }

  async function paste() {
    if (!view || view.state.readOnly) return;
    try {
      const text = await navigator.clipboard.readText();
      view.dispatch(view.state.replaceSelection(text), { userEvent: 'input.paste' });
      view.focus();
    } catch {
      ui.toast(t('editor.pasteHint'), 'error');
    }
  }

  function editorMenu(e: MouseEvent) {
    if (!view) return;
    e.preventDefault();
    const editable = !view.state.readOnly;
    const hasSel = !view.state.selection.main.empty;
    const isNote = kind === 'note';
    const items: MenuItem[] = [
      { label: t('ctx.cut'), hint: 'Ctrl+X', disabled: !editable || !hasSel, onclick: () => (view?.focus(), document.execCommand('cut')) },
      { label: t('ctx.copy'), hint: 'Ctrl+C', disabled: !hasSel, onclick: () => (view?.focus(), document.execCommand('copy')) },
      { label: t('ctx.paste'), hint: 'Ctrl+V', disabled: !editable, onclick: () => void paste() },
      { label: t('ctx.selectAll'), hint: 'Ctrl+A', onclick: () => view && (view.dispatch({ selection: { anchor: 0, head: view.state.doc.length } }), view.focus()) },
    ];
    if (isNote && editable) {
      items.push(
        { separator: true },
        { label: t('cmd.bold'), hint: 'Ctrl+B', onclick: () => run('editor.bold') },
        { label: t('cmd.italic'), hint: 'Ctrl+I', onclick: () => run('editor.italic') },
        { label: t('cmd.highlight'), onclick: () => run('editor.highlight') },
        { label: t('cmd.insertLink'), hint: 'Ctrl+K', onclick: () => run('editor.link') },
        { label: t('cmd.toggleTask'), hint: 'Ctrl+L', onclick: () => run('editor.task') },
        { separator: true },
        { label: t('cmd.insertTemplate'), icon: 'fileText', hint: 'Ctrl+Alt+T', onclick: () => run('editor.insertTemplate') },
        { label: t('cmd.addProperty'), icon: 'list', onclick: () => run('editor.addProperty') },
      );
    }
    ui.menu = { x: e.clientX, y: e.clientY, items };
  }

  onMount(() => {
    void mount();
    host?.addEventListener('paste', onPaste as unknown as EventListener, true);
  });

  onDestroy(() => {
    destroyed = true;
    if (saveScroll) clearTimeout(saveScroll);
    if (view) {
      tab.cursor = view.state.selection.main.head;
      if (scroller) tab.scroll = scroller.scrollTop;
      const doc = docs.get(path);
      if (doc) doc.state = view.state;
      bridge.clear(view);
      view.destroy();
      view = null;
    }
    host?.removeEventListener('paste', onPaste as unknown as EventListener, true);
    ws.saveSoon();
  });

  const lang = $derived(i18n.lang);
  const style = $derived(
    `--editor-size:${vault.settings.fontSize}px;--editor-width:${vault.settings.lineWidth}px;` +
      (vault.settings.fontFamily ? `--editor-font:${vault.settings.fontFamily};` : '') +
      (vault.settings.monoSource && tab.mode === 'source' ? '--editor-font:var(--mono);' : ''),
  );
  const showProps = $derived(kind === 'note' && tab.mode !== 'source');
</script>

{#if loadError}
  <div class="pane-error">{ops.errorText(loadError)}</div>
{:else}
  <div class="editor-pane" data-mode={tab.mode} data-lang={lang} {style}>
    {#if flag.conflict !== null}
      <div class="banner warn" role="alert">
        <Icon name="alert" size={15} />
        <span class="grow">{t('conflict.text')}</span>
        <button class="btn small" onclick={() => void docs.keepMine(path)}>{t('conflict.keepMine')}</button>
        <button class="btn small" onclick={() => docs.takeTheirs(path)}>{t('conflict.takeTheirs')}</button>
        <button class="btn small" onclick={() => void ops.keepBoth(path)}>{t('conflict.keepBoth')}</button>
      </div>
    {/if}
    {#if flag.missing}
      <div class="banner warn" role="alert">
        <Icon name="alert" size={15} />
        <span class="grow">{t('missing.text')}</span>
        <button class="btn small" onclick={() => void docs.save(path)}>{t('missing.saveAgain')}</button>
      </div>
    {/if}
    {#if flag.error}
      <div class="banner error" role="alert"><Icon name="alert" size={15} /><span class="grow">{t('save.failed', { error: flag.error })}</span></div>
    {/if}
    <div class="note-scroll" bind:this={scroller} onscroll={onScroll}>
      <div class="note-col">
        <div class="title-wrap">
          <input
            class="note-title"
            bind:this={titleEl}
            bind:value={title}
            spellcheck="false"
            aria-label={t('editor.title')}
            oninput={onTitleInput}
            onblur={() => void commitTitle()}
            onkeydown={onTitleKey}
          />
          {#if titleError}<div class="title-hint" role="alert">{titleError}</div>{/if}
        </div>
        {#if showProps && ready}
          <Properties block={fmBlock} {addTick} onchange={applyChange} onraw={() => (tab.mode = 'source')} />
        {/if}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="cm-host" bind:this={host} oncontextmenu={editorMenu}></div>
      </div>
    </div>
  </div>
{/if}
