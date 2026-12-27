<script lang="ts">
  import StatusTone from './StatusTone.svelte';
  import { onDestroy, tick, untrack } from 'svelte';
  import { siteCapability } from './capabilities.svelte.ts';
  import { invoke } from './desktop';
  import type { ConnectionPreference, Mode, Site } from './contracts';
  import { candidateIndex, completionTarget, insertCompletion, CompletionController, type CompletionState, type CompletionTarget } from './completion';
  import { text } from './text';
  import Icon from './Icon.svelte';
  import { tagKind, tagKindLabel } from './tag-style';
  import { guardFormComposition } from './form-composition';
  let { value = $bindable(''), site, mode, connection, disabled, onsearch, ontypes = () => {} }: {
    value: string; site: Site; mode: Mode; connection: ConnectionPreference; disabled: boolean; onsearch: (event: SubmitEvent) => void; ontypes?: (types: Record<string, string>) => void;
  } = $props();
  let input: HTMLInputElement;
  let popup = $state<HTMLDivElement>();
  let focused = $state(false), caret = $state(0), active = $state(-1);
  let composing = $state(false);
  let target = $state<CompletionTarget | null>(null);
  let completion = $state<CompletionState>({ items: [], busy: false, failed: false });
  const popupOpen = $derived(completion.busy || completion.failed || !!completion.connection);
  const controller = new CompletionController(
    (query) => invoke('suggest_tags', { query }),
    (generation) => invoke('cancel_tag_suggestions', { generation }),
    (next) => { completion = next; active = -1; if (next.items.length) ontypes(Object.fromEntries(next.items.map(item => [item.name, tagKind(item.tagType)]))); },
  );
  $effect(() => {
    const next = focused && !disabled && !composing && siteCapability(site).tags ? completionTarget(value, caret, siteCapability(site).query.maxTags) : null;
    target = next;
    controller.update(next ? { site, mode, connection, prefix: next.prefix } : null);
  });
  $effect(() => { if (disabled) { composing = false; focused = false; } });
  $effect(() => {
    const element = popup;
    if (!element) return;
    const measure = () => {
      if (element !== popup || !element.isConnected) return;
      // 候选框必须留在窗口内，短窗口／缩放时按实际剩余高度滚动。
      const bounds = input.form!.getBoundingClientRect();
      const left = Math.max(8, Math.min(bounds.left, window.innerWidth - element.offsetWidth - 8));
      element.style.left = `${left - bounds.left}px`;
      element.style.maxHeight = `${Math.max(0, Math.min(420, window.innerHeight - bounds.bottom - 16))}px`;
      revealCandidate(active, completion.items[active]?.name);
    };
    const observer = new ResizeObserver(measure);
    observer.observe(input);
    const header = input.closest('.header-tools');
    if (header) observer.observe(header);
    window.addEventListener('resize', measure);
    untrack(measure);
    return () => { observer.disconnect(); window.removeEventListener('resize', measure); };
  });
  onDestroy(() => controller.dispose());
  function position() { caret = input.selectionStart ?? value.length; }
  function keyup(event: KeyboardEvent) {
    if (!composing && !event.isComposing && event.keyCode !== 229 && ['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) {
      focused = document.activeElement === input;
    }
    position();
  }
  export function focusInput(select = false) {
    if (!input || disabled) return;
    composing = false; input.focus();
    if (select && value.length > 0) input.select();
    position(); focused = false; controller.clear();
  }
  function clearInput() {
    if (disabled) return;
    composing = false; value = ''; active = -1; controller.clear();
    input?.focus(); focused = true; caret = 0;
  }
  async function choose(index: number) {
    if (composing || !target || !completion.items[index]) return;
    try {
      const result = insertCompletion(value, target, completion.items[index].name, siteCapability(site).query.maxTags);
      value = result.value; focused = false; controller.clear();
      await tick(); input.focus(); input.setSelectionRange(result.caret, result.caret);
      // 选择只修改草稿；再次输入或移动光标才重新打开候选。
      focused = false;
    } catch { controller.clear(); }
  }
  async function moveCandidate(key: 'ArrowDown' | 'ArrowUp') {
    active = candidateIndex(active, key, completion.items.length);
    const index = active, name = completion.items[index]?.name;
    await tick();
    revealCandidate(index, name);
  }
  function revealCandidate(index: number, name: string | undefined) {
    if (!focused || disabled || composing || document.activeElement !== input
      || active !== index || completion.items[index]?.name !== name || !popup?.isConnected) return;
    const option = popup.querySelector<HTMLElement>(`#tag-option-${index}`);
    if (!option) return;
    const bounds = popup.getBoundingClientRect(), row = option.getBoundingClientRect();
    // 只滚动候选框，不让浏览器连带滚动主页面或移动输入焦点。
    const top = bounds.top + popup.clientTop, bottom = top + popup.clientHeight;
    if (row.top < top) popup.scrollTop += row.top - top;
    else if (row.bottom > bottom) popup.scrollTop += row.bottom - bottom;
  }
  function keydown(event: KeyboardEvent) {
    if (composing || event.isComposing || event.keyCode === 229) return;
    if (event.key === 'Escape' && popupOpen) { event.preventDefault(); event.stopPropagation(); focused = false; controller.clear(); }
    else if (completion.items.length && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
      event.preventDefault(); void moveCandidate(event.key);
    } else if (event.key === 'Enter' && active >= 0) { event.preventDefault(); void choose(active); }
  }
</script>

<div class="tag-search">
  <form use:guardFormComposition class="search-placeholder" onsubmit={(event) => { event.preventDefault(); focused = false; controller.clear(); onsearch(event); }}>
    <input bind:this={input} data-setting="search" name="tags" autocomplete="off" spellcheck="false" aria-label={text.search} aria-keyshortcuts="/ Control+k" title={value || text.searchPlaceholderHint} bind:value placeholder={text.searchPlaceholder} maxlength="1024" {disabled}
      role="combobox" aria-autocomplete="list" aria-expanded={popupOpen} aria-controls={popupOpen ? 'tag-options' : undefined} aria-activedescendant={active >= 0 ? `tag-option-${active}` : undefined}
      onfocus={() => { focused = true; position(); }} onblur={() => { composing = false; focused = false; controller.clear(); }}
      oncompositionstart={() => { composing = true; controller.clear(); }}
      oncompositionend={() => { composing = false; position(); focused = document.activeElement === input; }}
      oninput={() => { focused = true; position(); }} onclick={() => { focused = true; position(); }} onkeyup={keyup} onkeydown={keydown} />
    {#if value.length > 0 && !disabled}
      <button type="button" class="search-clear" data-action="clear-search-input" aria-label={text.clearSearchInput} title={text.clearSearchInput} onclick={clearInput}><Icon name="close" size={14} /></button>
    {/if}
    <button type="submit" aria-label={text.search} {disabled}><Icon name="search" /></button>
  </form>
  {#if popupOpen}
    <div bind:this={popup} class="tag-popup" data-tag-completion data-tag-connection={completion.connection ?? undefined}>
      {#if completion.busy}<p role="status">{text.tagCompleting}</p>{/if}
      {#if completion.failed}<p role="status"><StatusTone kind="warning" label={completion.errorMessage ? `${completion.errorMessage} · ${text.tagCompletionFailed}` : text.tagCompletionFailed} /></p>{/if}
      {#if completion.connection && !completion.items.length}<p role="status">{text.tagCompletionEmpty}</p>{/if}
      <div id="tag-options" role="listbox" aria-label={text.tagCandidates} aria-busy={completion.busy} title={mode === 'offline' ? text.tagOfflineHint : text.tagCompletionHint}>
        {#each completion.items as item, index (item.name)}
          {@const kind = tagKind(item.tagType)}
          <button type="button" class="tag-colored" data-tag-type={kind} id={`tag-option-${index}`} role="option" aria-selected={active === index} tabindex="-1" data-tag-candidate={item.name}
            onpointerdown={(event) => event.preventDefault()} onclick={() => choose(index)}>
            <span class="option-name">{item.name}</span><small>{tagKindLabel(kind)} · {item.postCount === null ? text.tagCountUnknown : item.postCount.toLocaleString()}</small>
          </button>
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .tag-search { position: relative; min-width: 180px; flex: 1 1 240px; max-width: 480px; }
  .tag-popup { position: absolute; z-index: 20; top: calc(100% + 8px); left: 0; width: min(420px, calc(100vw - 16px)); max-height: 420px; overflow-y: auto; overscroll-behavior: contain; padding: 10px; background: var(--glass-surface); backdrop-filter: var(--glass-filter); border: 1px solid var(--glass-edge); border-radius: var(--radius-lg); box-shadow: var(--panel-shadow); }
  .tag-popup p { margin: 8px 12px; font-size: 12px; color: var(--muted); }
  [role="listbox"] { display: grid; gap: 7px; }
  [role="option"] {
    display: grid; grid-template-columns: 6px minmax(0, 1fr) auto; gap: 9px; align-items: center;
    width: 100%; min-height: 36px; padding: 7px 10px; border: 1px solid var(--rim-light); border-radius: var(--radius);
    background: var(--surface); color: var(--ink); text-align: start;
  }
  [role="option"]::before { content: ""; width: 6px; height: 6px; border-radius: 50%; background: var(--tile-color, var(--muted)); transition: transform var(--motion-fast) var(--ease-out); }
  [role="option"]:hover::before, [role="option"][aria-selected="true"]::before { transform: scale(1.25); }
  [role="option"]:hover { background: var(--hover); }
  [role="option"]:is(:active, [aria-selected="true"]) { background: var(--selected); border-color: var(--accent); --control-shadow: var(--inset); }
  .option-name { overflow-wrap: anywhere; font-size: 13px; }
  small { color: var(--muted); font-variant-numeric: tabular-nums; white-space: nowrap; }
  @media (forced-colors: active) { [role="option"][aria-selected="true"] { outline: 2px solid Highlight; outline-offset: -2px; } }
  @media (max-width: 700px) { .tag-search { flex: 1 1 180px; min-width: 0; max-width: none; } }
</style>
