<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import * as ops from '../state/ops';
  import { ui } from '../state/ui.svelte';
  import { vault } from '../state/vault.svelte';
  import { ws } from '../state/workspace.svelte';
  import Bookmarks from './Bookmarks.svelte';
  import FileTree from './FileTree.svelte';
  import Icon from './Icon.svelte';
  import SearchPanel from './SearchPanel.svelte';
  import VaultSwitcher from './VaultSwitcher.svelte';

  function newFileMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const soon = t('soon');
    const folder = ui.selection.paths.size === 1 ? [...ui.selection.paths][0] : '';
    const dir = vault.isFolder(folder) ? folder : folder.includes('/') ? folder.slice(0, folder.lastIndexOf('/')) : '';
    ui.menu = {
      x: r.left,
      y: r.bottom + 2,
      items: [
        { label: t('menu.newNote'), icon: 'filePlus', onclick: () => void ops.newNote(dir || undefined) },
        { label: t('menu.newCode'), icon: 'fileCode', onclick: () => void ops.newCodeFile(dir || undefined) },
        { label: t('menu.newBoard'), icon: 'link', disabled: true, hint: soon },
        { label: t('menu.newCanvas'), icon: 'edit', disabled: true, hint: soon },
        { label: t('menu.newBase'), icon: 'list', onclick: () => void ops.newBase(dir || undefined) },
      ],
    };
  }

  let allOpen = $derived(ws.expanded.size > 0);
  function toggleAll() {
    if (allOpen) ws.collapseAll();
    else ws.expandAll(vault.folders);
  }

  function showFiles() {
    ui.searchOpen = false;
    ws.leftTab = 'files';
    ws.saveSoon();
  }
  function showBookmarks() {
    ui.searchOpen = false;
    ws.leftTab = 'bookmarks';
    ws.saveSoon();
  }
</script>

<aside class="left-panel">
  <div class="panel-tabs" role="tablist">
    <button class="ptab" role="tab" aria-selected={!ui.searchOpen && ws.leftTab === 'files'} class:on={!ui.searchOpen && ws.leftTab === 'files'} onclick={showFiles}><Icon name="files" size={14} />{t('panel.files')}</button>
    <button class="ptab" role="tab" aria-selected={!ui.searchOpen && ws.leftTab === 'bookmarks'} class:on={!ui.searchOpen && ws.leftTab === 'bookmarks'} onclick={showBookmarks}><Icon name="bookmark" size={14} />{t('panel.bookmarks')}</button>
    <button class="ptab narrow" class:on={ui.searchOpen} aria-pressed={ui.searchOpen} title={t('ribbon.search')} aria-label={t('ribbon.search')} onclick={() => (ui.searchOpen ? (ui.searchOpen = false) : ops.openSearch())}><Icon name="search" size={14} /></button>
    <button class="icon-btn collapse-btn" title={t('panel.collapse')} aria-label={t('panel.collapse')} onclick={() => (ws.leftOpen = false)}><Icon name="panelLeft" size={15} /></button>
  </div>

  {#if ui.searchOpen}
    <SearchPanel />
  {:else if ws.leftTab === 'files'}
    <div class="panel-tools">
      <button class="icon-btn" title={t('tools.newFile')} aria-label={t('tools.newFile')} aria-haspopup="menu" onclick={newFileMenu}><Icon name="filePlus" size={15} /></button>
      <button class="icon-btn" title={t('tools.newFolder')} aria-label={t('tools.newFolder')} onclick={() => void ops.newFolder(ui.selection.paths.size === 1 && vault.isFolder([...ui.selection.paths][0]) ? [...ui.selection.paths][0] : '')}><Icon name="folderPlus" size={15} /></button>
      <button class="icon-btn" title={allOpen ? t('tools.collapseAll') : t('tools.expandAll')} aria-label={allOpen ? t('tools.collapseAll') : t('tools.expandAll')} onclick={toggleAll}><Icon name={allOpen ? 'collapse' : 'expand'} size={15} /></button>
    </div>
    <FileTree />
  {:else}
    <Bookmarks />
  {/if}

  <VaultSwitcher />
</aside>
