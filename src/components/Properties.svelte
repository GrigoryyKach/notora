<script lang="ts">
  import { tick } from 'svelte';
  import { t, tr } from '../i18n/index.svelte';
  import { PROP_TYPES, coerce, readProps, removeProp, renameProp, setProp, type Prop, type PropType, type TextChange } from '../lib/properties';
  import { ui } from '../state/ui.svelte';
  import { vault } from '../state/vault.svelte';
  import Icon from './Icon.svelte';

  let {
    block,
    addTick = 0,
    onchange,
    onraw,
  }: {
    /** The frontmatter block of the note (with its `---` lines), or an empty string. */
    block: string;
    /** Bumped to start "add property". */
    addTick?: number;
    onchange: (c: TextChange) => void;
    /** Switches the note to source mode (for a header that is not valid YAML). */
    onraw: () => void;
  } = $props();

  const list = $derived(readProps(block, vault.propTypes));
  let open = $state(true);
  let adding = $state(false);
  let newName = $state('');
  let nameEl: HTMLInputElement | undefined = $state();
  let focusKey = $state<string | null>(null);

  const ICONS: Record<PropType, string> = { text: 'outline', list: 'list', number: 'hash', checkbox: 'check', date: 'today', datetime: 'today', tags: 'tag', aliases: 'link' };

  // svelte-ignore state_referenced_locally
  let lastTick = addTick;
  $effect(() => {
    if (addTick !== lastTick) {
      lastTick = addTick;
      startAdd();
    }
  });

  function startAdd() {
    open = true;
    adding = true;
    newName = '';
    void tick().then(() => nameEl?.focus());
  }

  function apply(c: TextChange | null) {
    if (c) onchange(c);
    else ui.toast(t('props.invalid'), 'error');
  }

  function setValue(p: Prop, value: unknown) {
    apply(setProp(block, p.key, coerce(value, p.type)));
  }

  function changeType(p: Prop, type: PropType) {
    vault.rememberType(p.key, type);
    apply(setProp(block, p.key, coerce(p.value, type)));
  }

  function typeMenu(e: MouseEvent, p: Prop) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    ui.menu = {
      x: r.left,
      y: r.bottom + 2,
      items: [
        ...PROP_TYPES.map((ty) => ({ label: tr('prop.type.' + ty), icon: ICONS[ty], checked: p.type === ty, onclick: () => changeType(p, ty) })),
        { separator: true },
        { label: t('props.remove'), icon: 'trash', danger: true, onclick: () => apply(removeProp(block, p.key)) },
      ],
    };
  }

  function rename(p: Prop, to: string) {
    const name = to.trim();
    if (!name || name === p.key) return;
    const c = renameProp(block, p.key, name);
    if (!c) ui.toast(t('props.nameTaken', { name }), 'error');
    else {
      const ty = vault.propTypes[p.key];
      if (ty) vault.rememberType(name, ty);
      onchange(c);
    }
  }

  async function commitAdd() {
    const name = newName.trim();
    adding = false;
    if (!name) return;
    if (list?.some((p) => p.key === name)) {
      ui.toast(t('props.nameTaken', { name }), 'error');
      return;
    }
    const known = vault.propTypes[name] ?? (vault.propNames.find((p) => p.name === name)?.kind as PropType | undefined) ?? (name.toLowerCase() === 'tags' ? 'tags' : name.toLowerCase() === 'aliases' ? 'aliases' : 'text');
    vault.rememberType(name, known);
    const initial = known === 'checkbox' ? false : known === 'list' || known === 'tags' || known === 'aliases' ? [] : '';
    apply(setProp(block, name, initial));
    focusKey = name;
    await tick();
    setTimeout(() => (focusKey = null), 300);
  }

  function chipAdd(p: Prop, input: HTMLInputElement) {
    const v = input.value.trim().replace(p.type === 'tags' ? /^#/ : /^$/, '');
    input.value = '';
    if (!v) return;
    const cur = Array.isArray(p.value) ? (p.value as unknown[]).map(String) : [];
    if (cur.includes(v)) return;
    setValue(p, [...cur, v]);
  }

  function chipKey(e: KeyboardEvent, p: Prop) {
    const input = e.currentTarget as HTMLInputElement;
    if (e.key === 'Enter' || e.key === ',') {
      e.preventDefault();
      chipAdd(p, input);
    } else if (e.key === 'Backspace' && !input.value && Array.isArray(p.value) && p.value.length) {
      setValue(p, (p.value as unknown[]).slice(0, -1));
    }
  }

  const asList = (v: unknown): string[] => (Array.isArray(v) ? v.map(String) : v === null || v === undefined || v === '' ? [] : [String(v)]);
  const asText = (v: unknown) => (v === null || v === undefined ? '' : Array.isArray(v) ? v.join(', ') : String(v));
  const dtValue = (v: unknown) => asText(v).slice(0, 16);

  function autofocus(node: HTMLElement, key: string) {
    if (focusKey === key) node.focus();
  }
</script>

{#if list === null}
  <div class="props props-bad">
    <Icon name="alert" size={14} /> <span>{t('props.broken')}</span>
    <button class="btn small" onclick={onraw}>{t('props.openSource')}</button>
  </div>
{:else if list.length > 0 || adding}
  <section class="props" aria-label={t('props.title')}>
    <button class="props-head" aria-expanded={open} onclick={() => (open = !open)}>
      <Icon name={open ? 'chevronDown' : 'chevronRight'} size={12} />{t('props.title')}
    </button>
    {#if open}
      <div class="props-body">
        {#each list as p (p.key)}
          <div class="prop">
            <button class="prop-type" title={tr('prop.type.' + p.type)} aria-label={tr('prop.type.' + p.type)} onclick={(e) => typeMenu(e, p)}><Icon name={ICONS[p.type]} size={14} /></button>
            <input class="prop-key" value={p.key} spellcheck="false" aria-label={t('props.name')} onchange={(e) => rename(p, e.currentTarget.value)} onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()} />
            <div class="prop-val">
              {#if p.type === 'checkbox'}
                <input type="checkbox" checked={p.value === true} aria-label={p.key} onchange={(e) => setValue(p, e.currentTarget.checked)} use:autofocus={p.key} />
              {:else if p.type === 'number'}
                <input class="prop-input" type="number" value={asText(p.value)} aria-label={p.key} onchange={(e) => setValue(p, e.currentTarget.value)} use:autofocus={p.key} />
              {:else if p.type === 'date'}
                <input class="prop-input" type="date" value={asText(p.value).slice(0, 10)} aria-label={p.key} onchange={(e) => setValue(p, e.currentTarget.value)} use:autofocus={p.key} />
              {:else if p.type === 'datetime'}
                <input class="prop-input" type="datetime-local" value={dtValue(p.value)} aria-label={p.key} onchange={(e) => setValue(p, e.currentTarget.value)} use:autofocus={p.key} />
              {:else if p.type === 'list' || p.type === 'tags' || p.type === 'aliases'}
                <div class="chips-edit">
                  {#each asList(p.value) as item, i (i + item)}
                    <span class="pill" class:tag={p.type === 'tags'}>{p.type === 'tags' ? '#' : ''}{item}<button class="pill-x" aria-label={t('props.removeItem')} onclick={() => setValue(p, asList(p.value).filter((_, j) => j !== i))}><Icon name="x" size={10} /></button></span>
                  {/each}
                  <input
                    class="chip-input"
                    list={p.type === 'tags' ? 'dl-tags' : undefined}
                    placeholder={asList(p.value).length ? '' : t('props.addItem')}
                    aria-label={p.key}
                    spellcheck="false"
                    onkeydown={(e) => chipKey(e, p)}
                    onblur={(e) => chipAdd(p, e.currentTarget)}
                    use:autofocus={p.key}
                  />
                </div>
              {:else}
                <input class="prop-input" value={asText(p.value)} aria-label={p.key} spellcheck="false" onchange={(e) => setValue(p, e.currentTarget.value)} onkeydown={(e) => e.key === 'Enter' && e.currentTarget.blur()} use:autofocus={p.key} />
              {/if}
            </div>
            <button class="icon-btn prop-del" aria-label={t('props.remove')} title={t('props.remove')} onclick={() => apply(removeProp(block, p.key))}><Icon name="x" size={12} /></button>
          </div>
        {/each}
        {#if adding}
          <div class="prop adding">
            <span class="prop-type static"><Icon name="plus" size={14} /></span>
            <input
              class="prop-key wide"
              bind:this={nameEl}
              bind:value={newName}
              list="dl-props"
              placeholder={t('props.namePlaceholder')}
              spellcheck="false"
              onkeydown={(e) => {
                if (e.key === 'Enter') void commitAdd();
                else if (e.key === 'Escape') adding = false;
              }}
              onblur={() => void commitAdd()}
            />
          </div>
        {:else}
          <button class="prop-add" onclick={startAdd}><Icon name="plus" size={13} />{t('props.add')}</button>
        {/if}
      </div>
    {/if}
    <datalist id="dl-props">{#each vault.propNames as n (n.name)}<option value={n.name}></option>{/each}</datalist>
    <datalist id="dl-tags">{#each vault.tags as tg (tg.tag)}<option value={tg.tag}></option>{/each}</datalist>
  </section>
{/if}
