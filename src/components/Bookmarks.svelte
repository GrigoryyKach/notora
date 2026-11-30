<script lang="ts">
  import { t } from '../i18n/index.svelte';
  import { basename } from '../lib/paths';
  import * as ops from '../state/ops';
  import { promptDialog, ui, type MenuItem } from '../state/ui.svelte';
  import { vault } from '../state/vault.svelte';
  import type { Bookmark } from '../types';
  import Icon from './Icon.svelte';

  let dragId: string | null = null;
  let overId = $state<string | null>(null);
  let collapsed = $state(new Set<string>());

  const clone = () => structuredClone($state.snapshot(vault.bookmarks)) as Bookmark[];

  function find(list: Bookmark[], id: string): { arr: Bookmark[]; i: number } | null {
    for (let i = 0; i < list.length; i++) {
      if (list[i].id === id) return { arr: list, i };
      const sub = list[i].children ? find(list[i].children!, id) : null;
      if (sub) return sub;
    }
    return null;
  }

  function open(b: Bookmark, newTab = false) {
    if (b.type === 'file' && b.path) ops.openFile(b.path, { newTab });
    else if (b.type === 'folder' && b.path) ops.revealInTree(b.path);
    else if (b.type === 'heading' && b.path) ops.openFile(b.path, { newTab, anchor: b.heading ?? null });
    else if (b.type === 'search') ops.openSearch(b.query ?? '');
    else if (b.type === 'group') toggleGroup(b.id);
  }

  function toggleGroup(id: string) {
    const next = new Set(collapsed);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    collapsed = next;
  }

  async function newGroup() {
    const name = await promptDialog({ title: t('bookmarks.newGroup'), label: t('bookmarks.groupName'), ok: t('common.create') });
    if (!name?.trim()) return;
    ops.addBookmark({ type: 'group', title: name.trim(), children: [] });
  }

  async function rename(b: Bookmark) {
    const name = await promptDialog({ title: t('bookmarks.rename'), value: b.title, ok: t('common.save') });
    if (!name?.trim()) return;
    const list = clone();
    const hit = find(list, b.id);
    if (hit) hit.arr[hit.i].title = name.trim();
    vault.setBookmarks(list);
  }

  function remove(b: Bookmark) {
    const list = clone();
    const hit = find(list, b.id);
    if (hit) hit.arr.splice(hit.i, 1);
    vault.setBookmarks(list);
  }

  function menu(e: MouseEvent, b: Bookmark) {
    e.preventDefault();
    const items: MenuItem[] = [];
    if (b.type !== 'group') items.push({ label: t('menu.openNewTab'), icon: 'plus', disabled: b.type === 'search' || b.type === 'folder', onclick: () => open(b, true) });
    items.push({ label: t('bookmarks.rename'), icon: 'rename', onclick: () => void rename(b) });
    items.push({ label: t('bookmarks.remove'), icon: 'trash', danger: true, onclick: () => remove(b) });
    ui.menu = { x: e.clientX, y: e.clientY, items };
  }

  function dragStart(e: DragEvent, b: Bookmark) {
    dragId = b.id;
    e.dataTransfer?.setData('text/plain', b.id);
    if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move';
  }

  /** Drops the dragged bookmark before `target`, or into it when it is a group and the drop is in its middle. */
  function drop(e: DragEvent, target: Bookmark | null, into: boolean) {
    e.preventDefault();
    e.stopPropagation();
    const id = dragId;
    dragId = null;
    overId = null;
    if (!id || id === target?.id) return;
    const list = clone();
    const from = find(list, id);
    if (!from) return;
    const [item] = from.arr.splice(from.i, 1);
    if (target && find([item], target.id)) return; // not into itself
    if (!target) list.push(item);
    else if (into && target.type === 'group') {
      const g = find(list, target.id)!;
      (g.arr[g.i].children ??= []).push(item);
    } else {
      const to = find(list, target.id);
      if (!to) return;
      to.arr.splice(to.i, 0, item);
    }
    vault.setBookmarks(list);
  }

  const iconOf = (b: Bookmark) => ({ file: 'fileText', folder: 'folder', heading: 'hash', search: 'search', group: collapsed.has(b.id) ? 'chevronRight' : 'chevronDown' })[b.type];

  const display = (b: Bookmark) => (b.type === 'heading' ? `${basename(b.path ?? '')} > ${b.heading ?? ''}`.replace(/\.md /, ' ') : b.title);
</script>

{#snippet item(b: Bookmark, depth: number)}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div
    class="bm-row"
    class:over={overId === b.id}
    style:padding-left="{8 + depth * 14}px"
    draggable="true"
    role="button"
    tabindex="0"
    onclick={() => open(b)}
    onkeydown={(e) => e.key === 'Enter' && open(b)}
    onauxclick={(e) => e.button === 1 && open(b, true)}
    oncontextmenu={(e) => menu(e, b)}
    ondragstart={(e) => dragStart(e, b)}
    ondragover={(e) => {
      e.preventDefault();
      overId = b.id;
    }}
    ondragleave={() => (overId = null)}
    ondrop={(e) => drop(e, b, b.type === 'group' && (e.offsetY > 6 && e.offsetY < (e.currentTarget as HTMLElement).clientHeight - 6))}
  >
    <span class="tree-icon"><Icon name={iconOf(b)} size={14} /></span>
    <span class="tree-name">{display(b)}</span>
    {#if b.type === 'file' && b.path && !vault.files.includes(b.path)}<span class="tree-ext" title={t('bookmarks.missing')}>!</span>{/if}
  </div>
  {#if b.type === 'group' && !collapsed.has(b.id)}
    {#each b.children ?? [] as c (c.id)}
      {@render item(c, depth + 1)}
    {/each}
  {/if}
{/snippet}

<div class="bm-panel" role="list" ondragover={(e) => e.preventDefault()} ondrop={(e) => drop(e, null, false)}>
  <div class="panel-tools">
    <button class="icon-btn" title={t('bookmarks.newGroup')} aria-label={t('bookmarks.newGroup')} onclick={newGroup}><Icon name="folderPlus" size={15} /></button>
  </div>
  {#each vault.bookmarks as b (b.id)}
    {@render item(b, 0)}
  {:else}
    <div class="muted-text pad">{t('bookmarks.empty')}</div>
  {/each}
</div>
