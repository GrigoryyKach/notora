<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api } from '../api';
  import { t } from '../i18n/index.svelte';
  import { editCell, parseTyped, type CellEdit } from '../lib/baseEdit';
  import { windowRange } from '../lib/virtual';
  import { docs } from '../state/docs.svelte';
  import * as ops from '../state/ops';
  import { onFilesChanged } from '../state/queries';
  import { ui } from '../state/ui.svelte';
  import type { BaseOut, BaseRow, QVal, TabState } from '../types';
  import Icon from './Icon.svelte';
  import { linkEl, valueNode, type RenderEnv } from '../editor/queryRender';

  let { tab }: { tab: TabState } = $props();
  // svelte-ignore state_referenced_locally
  const path = tab.path;

  let out = $state.raw<BaseOut | null>(null);
  let view = $state(0);
  let loading = $state(true);
  let filter = $state('');
  let sort = $state<{ col: number; desc: boolean } | null>(null);
  let scrollTop = $state(0);
  let height = $state(600);
  let width = $state(900);
  let editing = $state<{ row: number; col: number; value: string } | null>(null);
  let editEl: HTMLInputElement | undefined = $state();
  const undo: CellEdit[] = [];
  let firstPaint = 0;

  const ROW = 34;
  const CARD_H = 150;

  async function load() {
    const t0 = performance.now();
    try {
      out = await api.baseRun(path, view);
      view = out.view;
    } catch (e) {
      out = { views: [], view: 0, columns: [], rows: [], total: 0, ms: 0, error: ops.errorText(e) };
    } finally {
      loading = false;
      if (!firstPaint) firstPaint = performance.now() - t0;
    }
  }

  onMount(() => {
    void load();
    let timer: ReturnType<typeof setTimeout> | null = null;
    const stop = onFilesChanged(() => {
      if (timer) clearTimeout(timer);
      timer = setTimeout(() => void load(), 400);
    });
    return () => {
      stop();
      if (timer) clearTimeout(timer);
    };
  });

  const text = (v: QVal): string => {
    if (v === null || v === undefined) return '';
    if (Array.isArray(v)) return v.map(text).join(', ');
    if (typeof v === 'object') return v.t === 'link' ? v.name : v.t === 'task' ? v.text : v.t === 'obj' ? '' : v.v;
    return String(v);
  };

  const rows = $derived.by(() => {
    if (!out) return [] as BaseRow[];
    let r = out.rows;
    const q = filter.trim().toLowerCase();
    if (q) r = r.filter((row) => row.cells.some((c) => text(c).toLowerCase().includes(q)));
    if (sort) {
      const { col, desc } = sort;
      const key = (row: BaseRow) => row.cells[col];
      r = [...r].sort((a, b) => {
        const x = key(a);
        const y = key(b);
        const nx = typeof x === 'number';
        const ny = typeof y === 'number';
        const o = nx && ny ? (x as number) - (y as number) : text(x).localeCompare(text(y), undefined, { numeric: true, sensitivity: 'base' });
        return desc ? -o : o;
      });
    }
    return r;
  });

  const cards = $derived(out?.views[view]?.type === 'cards');
  const perRow = $derived(Math.max(1, Math.floor((width - 24) / 236)));
  const cardRows = $derived(Math.ceil(rows.length / perRow));
  const win = $derived(cards ? windowRange(scrollTop, height, CARD_H + 12, cardRows, 2) : windowRange(scrollTop, height - ROW, ROW, rows.length, 8));
  const visible = $derived(rows.slice(cards ? win.start * perRow : win.start, cards ? win.end * perRow : win.end));

  const env: RenderEnv = {
    openLink: (p, nt) => ops.openFile(p, { newTab: nt }),
    toggleTask: () => undefined,
    text: { empty: '', results: () => '', error: '', where: () => '', task: '' },
  };

  function cellNode(node: HTMLElement, v: QVal) {
    const render = (val: QVal) => node.replaceChildren(valueNode(val, env));
    render(v);
    return { update: render };
  }

  function linkNode(node: HTMLElement, v: QVal) {
    const render = (val: QVal) => {
      if (val && typeof val === 'object' && !Array.isArray(val) && val.t === 'link') node.replaceChildren(linkEl(val, env));
      else node.replaceChildren(valueNode(val, env));
    };
    render(v);
    return { update: render };
  }

  function setSort(col: number) {
    sort = sort?.col === col ? (sort.desc ? null : { col, desc: true }) : { col, desc: false };
  }

  async function startEdit(rowIdx: number, col: number) {
    const row = rows[rowIdx];
    if (!out || !row || !out.columns[col].editable) return;
    const cur = row.raw[col];
    if (typeof cur === 'boolean') {
      await commit(row, col, !cur);
      return;
    }
    const shown = Array.isArray(cur) ? cur.join(', ') : cur === null || cur === undefined ? text(row.cells[col]) : String(cur);
    editing = { row: rowIdx, col, value: shown };
    await tick();
    editEl?.focus();
    editEl?.select();
  }

  async function finishEdit(save: boolean) {
    const e = editing;
    editing = null;
    if (!e || !save) return;
    const row = rows[e.row];
    if (row) await commit(row, e.col, parseTyped(e.value, row.raw[e.col]));
  }

  async function commit(row: BaseRow, col: number, value: unknown) {
    if (!out) return;
    const key = out.columns[col].id.replace(/^note\./, '');
    try {
      const d = docs.get(row.path);
      const before = d ? d.text : (await api.read(row.path)).text;
      const after = editCell(before, key, value, row.raw[col]);
      if (after === null) {
        ui.toast(t('props.invalid'), 'error');
        return;
      }
      if (after === before) return;
      if (d) {
        docs.setText(row.path, after);
        await docs.save(row.path);
      } else await api.write(row.path, after);
      undo.push({ path: row.path, key, before, after });
      // The cell shows the new value at once; the base reloads when the file watcher reports the change.
      const shown: QVal = Array.isArray(value) ? (value as QVal[]) : (value as QVal);
      row.raw[col] = value;
      row.cells[col] = shown;
      out = { ...out };
    } catch (e) {
      ops.fail(e);
    }
  }

  async function undoEdit() {
    const last = undo.pop();
    if (!last) return;
    try {
      const d = docs.get(last.path);
      const now = d ? d.text : (await api.read(last.path)).text;
      if (now !== last.after) {
        ui.toast(t('base.undoChanged'), 'error');
        return;
      }
      if (d) {
        docs.setText(last.path, last.before);
        await docs.save(last.path);
      } else await api.write(last.path, last.before);
      ui.toast(t('base.undone'));
      void load();
    } catch (e) {
      ops.fail(e);
    }
  }

  function onKey(e: KeyboardEvent) {
    if ((e.ctrlKey || e.metaKey) && !e.shiftKey && e.key.toLowerCase() === 'z' && !editing) {
      e.preventDefault();
      e.stopPropagation();
      void undoEdit();
    }
  }

  function measure(node: HTMLElement) {
    const ro = new ResizeObserver(() => {
      height = node.clientHeight;
      width = node.clientWidth;
    });
    ro.observe(node);
    return { destroy: () => ro.disconnect() };
  }

  const colTemplate = $derived(`repeat(${out?.columns.length ?? 1}, minmax(150px, 1fr))`);
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="base" onkeydown={onKey} data-base-ready={out && !loading ? 'true' : 'false'}>
  <div class="base-bar">
    <div class="mode-seg" role="tablist" aria-label={t('base.views')}>
      {#each out?.views ?? [] as v, i (i)}
        <button class="seg-btn wide" class:on={view === i} role="tab" aria-selected={view === i} onclick={() => ((view = i), (loading = true), void load())}>{v.name}</button>
      {/each}
    </div>
    <div class="base-search">
      <Icon name="search" size={13} />
      <input bind:value={filter} placeholder={t('base.filter')} spellcheck="false" aria-label={t('base.filter')} />
    </div>
    <span class="base-count">{out && !out.error ? t('base.count', { n: rows.length, total: out.total }) : ''}</span>
    <span class="grow"></span>
    <button class="btn small" onclick={() => (tab.text = true)}><Icon name="code" size={13} />{t('base.openText')}</button>
  </div>

  {#if loading && !out}
    <div class="muted-text pad">{t('base.loading')}</div>
  {:else if out?.error}
    <div class="base-error" role="alert">
      <Icon name="alert" size={20} />
      <div>
        <div class="dv-error-title">{t('base.invalid')}</div>
        <div class="dv-error-msg">{out.error}</div>
        <button class="btn small" onclick={() => (tab.text = true)}>{t('base.fixText')}</button>
      </div>
    </div>
  {:else if out}
    <div class="base-scroll" use:measure onscroll={(e) => (scrollTop = e.currentTarget.scrollTop)}>
      {#if cards}
        <div style:height="{win.padTop}px"></div>
        <div class="cards-grid" style:grid-template-columns="repeat({perRow}, 1fr)">
          {#each visible as row (row.path)}
            <div class="card" style:height="{CARD_H}px">
              <div class="card-title" use:linkNode={row.cells[0]}></div>
              {#each out.columns.slice(1, 6) as c, ci (c.id)}
                <div class="card-line"><span class="card-key">{c.name}</span><span class="card-val" use:cellNode={row.cells[ci + 1]}></span></div>
              {/each}
            </div>
          {/each}
        </div>
        <div style:height="{win.padBottom}px"></div>
      {:else}
        <div class="btable" role="table">
          <div class="bhead" role="row" style:grid-template-columns={colTemplate}>
            {#each out.columns as c, ci (c.id)}
              <button class="bth" role="columnheader" onclick={() => setSort(ci)} title={c.id}>
                {c.name}{#if sort?.col === ci}<span class="sort-mark">{sort.desc ? '▾' : '▴'}</span>{/if}
              </button>
            {/each}
          </div>
          <div style:height="{win.padTop}px"></div>
          {#each visible as row, i (row.path)}
            {@const ri = win.start + i}
            <div class="brow" role="row" style:grid-template-columns={colTemplate} style:height="{ROW}px">
              {#each out.columns as c, ci (c.id)}
                <!-- svelte-ignore a11y_click_events_have_key_events -->
                <div class="bcell" class:editable={c.editable} role="cell" tabindex="-1" ondblclick={() => void startEdit(ri, ci)} onclick={(e) => c.editable && typeof row.raw[ci] === 'boolean' && (e.stopPropagation(), void startEdit(ri, ci))}>
                  {#if editing && editing.row === ri && editing.col === ci}
                    <input
                      class="cell-input"
                      bind:this={editEl}
                      bind:value={editing.value}
                      onkeydown={(e) => {
                        e.stopPropagation();
                        if (e.key === 'Enter') void finishEdit(true);
                        else if (e.key === 'Escape') void finishEdit(false);
                      }}
                      onblur={() => void finishEdit(true)}
                    />
                  {:else if typeof row.raw[ci] === 'boolean'}
                    <input type="checkbox" class="cm-task-box" checked={row.raw[ci] === true} aria-label={c.name} />
                  {:else if ci === 0}
                    <span use:linkNode={row.cells[ci]}></span>
                  {:else}
                    <span class="cell-text" use:cellNode={row.cells[ci]}></span>
                  {/if}
                </div>
              {/each}
            </div>
          {/each}
          <div style:height="{win.padBottom}px"></div>
        </div>
      {/if}
      {#if rows.length === 0}<div class="muted-text pad">{t('base.empty')}</div>{/if}
    </div>
  {/if}
</div>
