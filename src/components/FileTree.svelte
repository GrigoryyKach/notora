<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { t } from '../i18n/index.svelte';
  import { basename, dirname, isMd, kindOf, labelOf as labelName, stemOf } from '../lib/paths';
  import { canDrop, clickSelect, topLevel, visibleRows, type Row } from '../lib/tree';
  import * as ops from '../state/ops';
  import { ui, type MenuItem } from '../state/ui.svelte';
  import { vault } from '../state/vault.svelte';
  import { ws } from '../state/workspace.svelte';
  import Icon from './Icon.svelte';

  const rows = $derived(visibleRows(vault.tree, ws.expanded));
  $effect(() => {
    ui.rows = rows;
  });

  let listEl: HTMLDivElement | undefined = $state();
  let dragPaths: string[] = [];
  let hoverTimer: ReturnType<typeof setTimeout> | null = null;
  let flash = $state<string | null>(null);
  let renameValue = $state('');
  let renameEl: HTMLInputElement | undefined = $state();

  // Reveal in tree: scroll to the row and highlight it for a moment.
  $effect(() => {
    ui.revealTick;
    const target = ui.revealPath;
    if (!target) return;
    void tick().then(() => {
      listEl?.querySelector<HTMLElement>(`[data-path="${CSS.escape(target)}"]`)?.scrollIntoView({ block: 'center' });
      flash = target;
      setTimeout(() => (flash = null), 1600);
    });
  });

  // Inline rename: fill the field when it opens.
  $effect(() => {
    const p = ui.renaming;
    if (!p) return;
    renameValue = vault.isFolder(p) || !isMd(p) ? basename(p) : stemOf(basename(p));
    void tick().then(() => {
      renameEl?.focus();
      const end = vault.isFolder(p) || isMd(p) ? renameValue.length : stemOf(renameValue).length;
      renameEl?.setSelectionRange(0, end);
    });
  });

  async function commitRename() {
    const p = ui.renaming;
    if (!p) return;
    ui.renaming = null;
    const v = renameValue.trim();
    const current = vault.isFolder(p) || !isMd(p) ? basename(p) : stemOf(basename(p));
    if (v && v !== current) await ops.renamePath(p, v, { silent: false });
  }

  function cancelRename() {
    ui.renaming = null;
  }

  /** Only files are ever selected; a folder just opens or closes. */
  const filesOnly = (paths: Iterable<string>) => new Set([...paths].filter((p) => !vault.isFolder(p)));

  function onRowClick(e: MouseEvent, row: Row) {
    const p = row.node.path;
    ui.treeCursor = p;
    if (row.node.dir) {
      ws.toggleFolder(p);
      return;
    }
    // Alt+click opens the file in a new pane to the right, Alt+Shift+click below.
    if (e.altKey) {
      ops.openFile(p, { split: e.shiftKey ? 'below' : 'right' });
      return;
    }
    const next = clickSelect(ui.selection, rows, p, { ctrl: e.ctrlKey || e.metaKey, shift: e.shiftKey });
    ui.selection = { paths: filesOnly(next.paths), anchor: next.anchor };
    if (e.ctrlKey || e.metaKey || e.shiftKey) return;
    ops.openFile(p);
  }

  function onRowAux(e: MouseEvent, row: Row) {
    if (e.button === 1 && !row.node.dir) {
      e.preventDefault();
      ops.openFile(row.node.path, { newTab: true });
    }
  }

  function selectedFor(row: Row): string[] {
    return !row.node.dir && ui.selection.paths.has(row.node.path) ? [...ui.selection.paths] : [row.node.path];
  }

  function rowMenu(e: MouseEvent, row: Row) {
    e.preventDefault();
    const p = row.node.path;
    ui.treeCursor = p;
    // A folder's menu is about that folder only; it never becomes the selection.
    if (!row.node.dir && !ui.selection.paths.has(p)) ui.selection = { paths: new Set([p]), anchor: p };
    const sel = row.node.dir ? [p] : topLevel(ui.selection.paths);
    let items: MenuItem[];
    if (sel.length > 1) {
      items = [
        { label: t('menu.moveItems', { n: sel.length }), icon: 'move', onclick: () => void ops.movePicker(sel) },
        { separator: true },
        { label: t('menu.deleteItems', { n: sel.length }), icon: 'trash', danger: true, onclick: () => void ops.deletePaths(sel) },
      ];
    } else if (row.node.dir) {
      items = [
        { label: t('menu.newNote'), icon: 'filePlus', onclick: () => void ops.newNote(p) },
        { label: t('menu.newFolder'), icon: 'folderPlus', onclick: () => void ops.newFolder(p) },
        { label: t('menu.newCanvas'), icon: 'canvas', onclick: () => void ops.newCanvas(p) },
        { label: t('menu.newCode'), icon: 'fileCode', onclick: () => void ops.newCodeFile(p) },
        { label: t('menu.newBoard'), icon: 'board', onclick: () => void ops.newBoard(p) },
        { label: t('menu.newBase'), icon: 'list', onclick: () => void ops.newBase(p) },
        { separator: true },
        { label: t('menu.copy'), icon: 'copy', onclick: () => void ops.copyPath(p) },
        { label: t('menu.moveFolder'), icon: 'move', onclick: () => void ops.movePicker([p]) },
        { label: t('menu.searchInFolder'), icon: 'search', onclick: () => ops.searchInFolder(p) },
        { label: vault.isBookmarked(p) ? t('menu.unbookmark') : t('menu.bookmark'), icon: 'bookmark', onclick: () => ops.toggleBookmark(p) },
        { label: t('menu.explorer'), icon: 'external', onclick: () => void ops.showInExplorer(p) },
        { separator: true },
        { label: t('menu.rename'), icon: 'rename', hint: 'F2', onclick: () => (ui.renaming = p) },
        { label: t('menu.delete'), icon: 'trash', danger: true, onclick: () => void ops.deletePaths([p]) },
      ];
    } else {
      items = [
        { label: t('menu.openNewTab'), icon: 'plus', onclick: () => ops.openFile(p, { newTab: true }) },
        { label: t('menu.openRight'), icon: 'panelRight', onclick: () => ops.openFile(p, { split: 'right' }) },
        { label: t('menu.openBelow'), icon: 'panelRight', onclick: () => ops.openFile(p, { split: 'below' }) },
        { label: t('menu.openWindow'), icon: 'external', onclick: () => void ops.openWindow(p) },
        ...(kindOf(p) === 'note' ? [{ label: t('menu.pdf'), icon: 'file', onclick: () => void ops.exportPdf(p) }] : []),
        { separator: true },
        { label: t('menu.copy'), icon: 'copy', onclick: () => void ops.copyPath(p) },
        { label: t('menu.moveFile'), icon: 'move', onclick: () => void ops.movePicker([p]) },
        { label: vault.isBookmarked(p) ? t('menu.unbookmark') : t('menu.bookmark'), icon: 'bookmark', onclick: () => ops.toggleBookmark(p) },
        { label: t('menu.explorer'), icon: 'external', onclick: () => void ops.showInExplorer(p) },
        { separator: true },
        { label: t('menu.rename'), icon: 'rename', hint: 'F2', onclick: () => (ui.renaming = p) },
        { label: t('menu.delete'), icon: 'trash', danger: true, onclick: () => void ops.deletePaths([p]) },
      ];
    }
    ui.menu = { x: e.clientX, y: e.clientY, items };
  }

  function emptyMenu(e: MouseEvent) {
    if ((e.target as HTMLElement).closest('.tree-row')) return;
    e.preventDefault();
    ui.menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: t('menu.newNote'), icon: 'filePlus', onclick: () => void ops.newNote('') },
        { label: t('menu.newFolder'), icon: 'folderPlus', onclick: () => void ops.newFolder('') },
        { label: t('menu.newCode'), icon: 'fileCode', onclick: () => void ops.newCodeFile('') },
      ],
    };
  }

  // ───────────── drag and drop ─────────────

  function dragStart(e: DragEvent, row: Row) {
    dragPaths = topLevel(selectedFor(row));
    e.dataTransfer?.setData('text/plain', dragPaths.join('\n'));
    if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
  }

  function dragOverRow(e: DragEvent, row: Row) {
    const folder = row.node.dir ? row.node.path : dirname(row.node.path);
    if (!canDrop(dragPaths, folder)) {
      ui.dropTarget = null;
      return;
    }
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    if (ui.dropTarget !== folder) {
      ui.dropTarget = folder;
      if (hoverTimer) clearTimeout(hoverTimer);
      // Hovering a closed folder opens it so the drop can go deeper.
      if (row.node.dir && !ws.expanded.has(row.node.path)) hoverTimer = setTimeout(() => ws.toggleFolder(row.node.path, true), 700);
    }
  }

  function dragOverRoot(e: DragEvent) {
    if ((e.target as HTMLElement).closest('.tree-row')) return;
    if (!canDrop(dragPaths, '')) return;
    e.preventDefault();
    ui.dropTarget = '';
  }

  async function drop(e: DragEvent, folder: string) {
    e.preventDefault();
    e.stopPropagation();
    const paths = dragPaths;
    dragEnd();
    if (canDrop(paths, folder)) await ops.moveInto(paths, folder);
  }

  function dragEnd() {
    dragPaths = [];
    ui.dropTarget = null;
    if (hoverTimer) clearTimeout(hoverTimer);
  }

  // ───────────── keyboard ─────────────

  function onKey(e: KeyboardEvent) {
    if (ui.renaming) return;
    const at = ui.treeCursor ?? ui.selection.anchor;
    const cur = rows.findIndex((r) => r.node.path === at);
    const move = (i: number) => {
      const r = rows[Math.max(0, Math.min(rows.length - 1, i))];
      if (!r) return;
      ui.treeCursor = r.node.path;
      // The keyboard cursor can rest on a folder, but only files are selected.
      if (!r.node.dir) {
        const next = e.shiftKey ? clickSelect(ui.selection, rows, r.node.path, { ctrl: false, shift: true }) : { paths: new Set([r.node.path]), anchor: r.node.path };
        ui.selection = { paths: filesOnly(next.paths), anchor: next.anchor };
      }
      listEl?.querySelector<HTMLElement>(`[data-path="${CSS.escape(r.node.path)}"]`)?.scrollIntoView({ block: 'nearest' });
    };
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      move(cur + 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      move(cur - 1);
    } else if (e.key === 'ArrowRight' && cur >= 0 && rows[cur].node.dir) {
      e.preventDefault();
      if (!ws.expanded.has(rows[cur].node.path)) ws.toggleFolder(rows[cur].node.path, true);
      else move(cur + 1);
    } else if (e.key === 'ArrowLeft' && cur >= 0) {
      e.preventDefault();
      const r = rows[cur];
      if (r.node.dir && ws.expanded.has(r.node.path)) ws.toggleFolder(r.node.path, false);
      else {
        const parent = rows.findIndex((x) => x.node.path === dirname(r.node.path));
        if (parent >= 0) move(parent);
      }
    } else if (e.key === 'Enter' && cur >= 0) {
      e.preventDefault();
      const r = rows[cur];
      if (r.node.dir) ws.toggleFolder(r.node.path);
      else ops.openFile(r.node.path);
    } else if (e.key === 'Delete' && cur >= 0) {
      e.preventDefault();
      const r = rows[cur];
      void ops.deletePaths(r.node.dir || ui.selection.paths.size === 0 ? [r.node.path] : [...ui.selection.paths]);
    }
  }

  // The highlighted file follows the file of the active tab.
  $effect(() => {
    const p = ws.tabs.active?.path;
    if (!p) return;
    untrack(() => {
      if (vault.entries.some((e) => e.path === p && !e.dir)) ui.selection = { paths: new Set([p]), anchor: p };
    });
  });

  const iconOf = (r: Row) => (r.node.dir ? (ws.expanded.has(r.node.path) ? 'folderOpen' : 'folder') : { note: 'fileText', code: 'fileCode', image: 'image', pdf: 'file', other: 'file', base: 'list', start: 'star', canvas: 'canvas', board: 'board' }[kindOf(r.node.path)]);
  const labelOf = (r: Row) => (r.node.dir ? r.node.name : labelName(r.node.name));
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="tree"
  class:drop-root={ui.dropTarget === ''}
  role="tree"
  tabindex="0"
  bind:this={listEl}
  onkeydown={onKey}
  onfocus={() => (ui.treeFocused = true)}
  onblur={() => (ui.treeFocused = false)}
  oncontextmenu={emptyMenu}
  ondragover={dragOverRoot}
  ondrop={(e) => drop(e, '')}
  ondragleave={(e) => {
    if (e.target === listEl) ui.dropTarget = null;
  }}
>
  {#each rows as row (row.node.path)}
    {@const p = row.node.path}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div
      class="tree-row"
      class:selected={!row.node.dir && ui.selection.paths.has(p)}
      class:cursor={ui.treeFocused && ui.treeCursor === p}
      class:muted={!row.node.dir && !['note', 'code', 'base', 'canvas', 'board'].includes(kindOf(p))}
      class:drop={row.node.dir && ui.dropTarget === p}
      class:flash={flash === p}
      class:active={ws.tabs.active?.path === p}
      role="treeitem"
      aria-selected={!row.node.dir && ui.selection.paths.has(p)}
      aria-expanded={row.node.dir ? ws.expanded.has(p) : undefined}
      tabindex="-1"
      data-path={p}
      style:padding-left="{8 + row.depth * 16}px"
      draggable={ui.renaming !== p}
      onclick={(e) => onRowClick(e, row)}
      onauxclick={(e) => onRowAux(e, row)}
      ondblclick={() => !row.node.dir && (ui.renaming = p)}
      oncontextmenu={(e) => rowMenu(e, row)}
      ondragstart={(e) => dragStart(e, row)}
      ondragover={(e) => dragOverRow(e, row)}
      ondrop={(e) => drop(e, row.node.dir ? p : dirname(p))}
      ondragend={dragEnd}
    >
      <span class="tree-chevron">{#if row.node.dir}<Icon name={ws.expanded.has(p) ? 'chevronDown' : 'chevronRight'} size={12} />{/if}</span>
      <span class="tree-icon"><Icon name={iconOf(row)} size={14} /></span>
      {#if ui.renaming === p}
        <input
          class="tree-rename"
          bind:this={renameEl}
          bind:value={renameValue}
          spellcheck="false"
          onclick={(e) => e.stopPropagation()}
          ondblclick={(e) => e.stopPropagation()}
          onkeydown={(e) => {
            e.stopPropagation();
            if (e.key === 'Enter') void commitRename();
            else if (e.key === 'Escape') cancelRename();
          }}
          onblur={() => void commitRename()}
        />
      {:else}
        <span class="tree-name">{labelOf(row)}</span>
        {#if !row.node.dir && !isMd(p) && !['code', 'base', 'canvas', 'board'].includes(kindOf(p))}<span class="tree-ext">{p.split('.').pop()}</span>{/if}
      {/if}
    </div>
  {:else}
    <div class="tree-empty">{t('tree.empty')}</div>
  {/each}
</div>
