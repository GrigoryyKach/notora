<script lang="ts">
  import { ui } from '../state/ui.svelte';
  import Icon from './Icon.svelte';

  let el: HTMLDivElement | undefined = $state();
  let left = $state(0);
  let top = $state(0);
  let focus = $state(-1);

  const menu = $derived(ui.menu);

  // Place the menu next to the pointer, kept inside the window.
  $effect(() => {
    if (!menu || !el) return;
    const r = el.getBoundingClientRect();
    const x = menu.alignRight ? menu.x - r.width : menu.x;
    left = Math.max(4, Math.min(x, window.innerWidth - r.width - 4));
    top = Math.max(4, Math.min(menu.y, window.innerHeight - r.height - 4));
    focus = -1;
  });

  $effect(() => {
    if (!menu) return;
    const down = (e: PointerEvent) => {
      if (el && !el.contains(e.target as Node)) ui.closeMenu();
    };
    const key = (e: KeyboardEvent) => {
      if (!menu) return;
      const items = menu.items.map((it, i) => ({ it, i })).filter(({ it }) => !it.separator && !it.disabled);
      if (e.key === 'Escape') {
        ui.closeMenu();
        e.preventDefault();
        e.stopPropagation();
      } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault();
        e.stopPropagation();
        const pos = items.findIndex(({ i }) => i === focus);
        const next = items[(pos + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length];
        if (next) focus = next.i;
      } else if (e.key === 'Enter' && focus >= 0) {
        e.preventDefault();
        e.stopPropagation();
        run(focus);
      }
    };
    const blur = () => ui.closeMenu();
    window.addEventListener('pointerdown', down, true);
    window.addEventListener('keydown', key, true);
    window.addEventListener('blur', blur);
    window.addEventListener('resize', blur);
    return () => {
      window.removeEventListener('pointerdown', down, true);
      window.removeEventListener('keydown', key, true);
      window.removeEventListener('blur', blur);
      window.removeEventListener('resize', blur);
    };
  });

  function run(i: number) {
    const it = menu?.items[i];
    if (!it || it.disabled || it.separator) return;
    ui.closeMenu();
    it.onclick?.();
  }
</script>

{#if menu}
  <!-- svelte-ignore a11y_interactive_supports_focus -->
  <div class="menu" role="menu" bind:this={el} style:left="{left}px" style:top="{top}px" oncontextmenu={(e) => e.preventDefault()}>
    {#each menu.items as it, i (i)}
      {#if it.separator}
        <div class="menu-sep" role="separator"></div>
      {:else}
        <button
          class="menu-item"
          class:danger={it.danger}
          class:focus={focus === i}
          role="menuitem"
          disabled={it.disabled}
          onclick={() => run(i)}
          onpointerenter={() => (focus = i)}
        >
          <span class="menu-icon">{#if it.checked}<Icon name="check" size={14} />{:else if it.icon}<Icon name={it.icon} size={14} />{/if}</span>
          <span class="menu-label">{it.label}</span>
          {#if it.hint}<span class="menu-hint">{it.hint}</span>{/if}
        </button>
      {/if}
    {/each}
  </div>
{/if}
