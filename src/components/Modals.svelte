<script lang="ts">
  import { open as openDialog } from '@tauri-apps/plugin-dialog';
  import { documentDir } from '@tauri-apps/api/path';
  import { t } from '../i18n/index.svelte';
  import { rank } from '../lib/fuzzy';
  import { stemOf, validateName } from '../lib/paths';
  import { ui, type PickerItem } from '../state/ui.svelte';
  import { tr } from '../i18n/index.svelte';

  const modal = $derived(ui.modal);

  // ───────────── prompt ─────────────
  let promptValue = $state('');
  let promptError = $state<string | null>(null);
  let promptEl: HTMLInputElement | undefined = $state();

  // ───────────── picker ─────────────
  let query = $state('');
  let sel = $state(0);
  let listEl: HTMLDivElement | undefined = $state();
  let allItems = $state.raw<PickerItem[]>([]);

  // ───────────── new vault ─────────────
  let vName = $state('');
  let vParent = $state('');
  let vError = $state<string | null>(null);

  let lastKind: string | null = null;
  $effect(() => {
    const m = modal;
    const kind = m ? m.kind : null;
    if (kind === lastKind && kind !== 'prompt') return;
    lastKind = kind;
    if (!m) return;
    if (m.kind === 'prompt') {
      promptValue = m.value;
      promptError = null;
      queueMicrotask(() => {
        promptEl?.focus();
        if (m.selectStem) promptEl?.setSelectionRange(0, stemOf(promptValue).length);
        else promptEl?.select();
      });
    } else if (m.kind === 'picker') {
      query = m.initial ?? '';
      sel = 0;
      allItems = m.items();
    } else if (m.kind === 'newvault') {
      vName = '';
      vError = null;
      void documentDir()
        .then((d) => (vParent = vParent || d.replace(/[\\/]+$/, '')))
        .catch(() => undefined);
    }
  });

  const shown = $derived.by(() => {
    if (modal?.kind !== 'picker') return [] as { item: PickerItem; positions: number[] }[];
    const ranked = rank(query, allItems, (i) => i.label + (i.detail ? ' ' + i.detail : ''), 80).map((r) => ({ item: r.item, positions: r.hit.positions.filter((p) => p < r.item.label.length) }));
    const create = modal.allowCreate?.(query);
    const exact = ranked.some((r) => r.item.label.toLowerCase() === query.trim().toLowerCase());
    if (create && !exact) ranked.push({ item: create, positions: [] });
    return ranked;
  });

  $effect(() => {
    shown;
    sel = 0;
  });

  $effect(() => {
    sel;
    listEl?.querySelector('.pick-row.sel')?.scrollIntoView({ block: 'nearest' });
  });

  function keyPicker(e: KeyboardEvent) {
    if (modal?.kind !== 'picker') return;
    if (e.key === 'ArrowDown') {
      sel = Math.min(shown.length - 1, sel + 1);
      e.preventDefault();
    } else if (e.key === 'ArrowUp') {
      sel = Math.max(0, sel - 1);
      e.preventDefault();
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const it = shown[sel]?.item;
      if (it && !it.disabled) modal.resolve(it);
    } else if (e.key === 'Escape') {
      modal.resolve(null);
    }
  }

  function submitPrompt() {
    if (modal?.kind !== 'prompt') return;
    const err = modal.validate?.(promptValue) ?? null;
    if (err) {
      promptError = err;
      return;
    }
    modal.resolve(promptValue);
  }

  async function browse() {
    try {
      const dir = await openDialog({ directory: true, multiple: false, defaultPath: vParent || undefined, title: t('vault.chooseLocation') });
      if (typeof dir === 'string') vParent = dir;
    } catch {
      // The dialog was closed.
    }
  }

  function submitVault() {
    if (modal?.kind !== 'newvault') return;
    const problem = validateName(vName);
    if (problem) {
      vError = tr('name.' + problem);
      return;
    }
    if (!vParent) {
      vError = t('vault.noLocation');
      return;
    }
    modal.resolve({ parent: vParent, name: vName.trim() });
  }

  function onKey(e: KeyboardEvent) {
    if (!modal) return;
    if (e.key === 'Escape') {
      e.stopPropagation();
      if (modal.kind === 'confirm') modal.resolve(false);
      else if (modal.kind === 'prompt') modal.resolve(null);
      else if (modal.kind === 'picker') modal.resolve(null);
      else if (modal.kind === 'newvault') modal.resolve(null);
      else modal.resolve();
    }
  }

  function back(e: MouseEvent) {
    if (e.target !== e.currentTarget || !modal) return;
    if (modal.kind === 'confirm') modal.resolve(false);
    else if (modal.kind === 'prompt') modal.resolve(null);
    else if (modal.kind === 'picker') modal.resolve(null);
    else if (modal.kind === 'newvault') modal.resolve(null);
    else modal.resolve();
  }

  function focusOnMount(node: HTMLElement) {
    node.focus();
  }

  function highlight(label: string, positions: number[]): { text: string; hit: boolean }[] {
    if (positions.length === 0) return [{ text: label, hit: false }];
    const set = new Set(positions);
    const out: { text: string; hit: boolean }[] = [];
    for (let i = 0; i < label.length; i++) {
      const hit = set.has(i);
      const last = out[out.length - 1];
      if (last && last.hit === hit) last.text += label[i];
      else out.push({ text: label[i], hit });
    }
    return out;
  }
</script>

<svelte:window onkeydown={onKey} />

{#if modal}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="modal-backdrop" class:top={modal.kind === 'picker'} onmousedown={back}>
    {#if modal.kind === 'confirm'}
      <div class="modal small" role="dialog" aria-modal="true" aria-label={modal.title}>
        <div class="modal-title">{modal.title}</div>
        <p class="modal-text">{modal.text}</p>
        {#if modal.checkbox}
          <label class="check-row"><input type="checkbox" bind:checked={modal.checked} /> {modal.checkbox}</label>
        {/if}
        <div class="modal-actions">
          <button class="btn" onclick={() => modal.resolve(false)}>{t('common.cancel')}</button>
          <button class="btn {modal.danger ? 'danger' : 'primary'}" use:focusOnMount onclick={() => modal.resolve(true)}>{modal.ok}</button>
        </div>
      </div>
    {:else if modal.kind === 'prompt'}
      <form class="modal small" role="dialog" aria-modal="true" aria-label={modal.title} onsubmit={(e) => (e.preventDefault(), submitPrompt())}>
        <div class="modal-title">{modal.title}</div>
        {#if modal.label}<label class="field-label" for="prompt-input">{modal.label}</label>{/if}
        <input id="prompt-input" class="input" bind:this={promptEl} bind:value={promptValue} oninput={() => (promptError = null)} spellcheck="false" />
        {#if promptError}<div class="field-error">{promptError}</div>{/if}
        <div class="modal-actions">
          <button type="button" class="btn" onclick={() => modal.resolve(null)}>{t('common.cancel')}</button>
          <button type="submit" class="btn primary">{modal.ok}</button>
        </div>
      </form>
    {:else if modal.kind === 'picker'}
      <div class="modal picker" role="dialog" aria-modal="true" aria-label={modal.placeholder}>
        <!-- svelte-ignore a11y_autofocus -->
        <input class="pick-input" placeholder={modal.placeholder} bind:value={query} onkeydown={keyPicker} autofocus spellcheck="false" />
        <div class="pick-list" bind:this={listEl} role="listbox">
          {#each shown as r, i (r.item.id)}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <div class="pick-row" class:sel={i === sel} class:disabled={r.item.disabled} role="option" aria-selected={i === sel} tabindex="-1" onmousemove={() => (sel = i)} onclick={() => !r.item.disabled && modal.resolve(r.item)}>
              <span class="pick-label">{#each highlight(r.item.label, r.positions) as part}{#if part.hit}<mark>{part.text}</mark>{:else}{part.text}{/if}{/each}</span>
              {#if r.item.detail}<span class="pick-detail">{r.item.detail}</span>{/if}
              {#if r.item.right}<span class="pick-right">{r.item.right}</span>{/if}
            </div>
          {:else}
            <div class="pick-empty">{modal.empty}</div>
          {/each}
        </div>
      </div>
    {:else if modal.kind === 'newvault'}
      <form class="modal" role="dialog" aria-modal="true" aria-label={t('vault.createTitle')} onsubmit={(e) => (e.preventDefault(), submitVault())}>
        <div class="modal-title">{t('vault.createTitle')}</div>
        <p class="modal-text">{t('vault.createText')}</p>
        <label class="field-label" for="vault-name">{t('vault.name')}</label>
        <!-- svelte-ignore a11y_autofocus -->
        <input id="vault-name" class="input" bind:value={vName} oninput={() => (vError = null)} autofocus spellcheck="false" />
        <label class="field-label" for="vault-parent">{t('vault.location')}</label>
        <div class="row">
          <input id="vault-parent" class="input grow" bind:value={vParent} spellcheck="false" />
          <button type="button" class="btn" onclick={browse}>{t('vault.browse')}</button>
        </div>
        {#if vError}<div class="field-error">{vError}</div>{/if}
        <div class="modal-actions">
          <button type="button" class="btn" onclick={() => modal.resolve(null)}>{t('common.cancel')}</button>
          <button type="submit" class="btn primary">{t('vault.create')}</button>
        </div>
      </form>
    {:else if modal.kind === 'info'}
      <div class="modal small" role="dialog" aria-modal="true" aria-label={modal.title}>
        <div class="modal-title">{modal.title}</div>
        <p class="modal-text">{modal.text}</p>
        <div class="modal-actions"><button class="btn primary" use:focusOnMount onclick={() => modal.resolve()}>{t('common.ok')}</button></div>
      </div>
    {/if}
  </div>
{/if}
