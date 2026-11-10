<script lang="ts">
  import StatusTone from './StatusTone.svelte';
  import { onDestroy, tick, untrack } from 'svelte';
  import { siteCapability } from './capabilities.svelte.ts';
  import { invoke } from './desktop';
  import type { ConnectionPreference, Mode, Site } from './contracts';
  import { candidateIndex, completionTarget, insertCompletion, CompletionController, type CompletionState, type CompletionTarget } from './completion';
  import { text } from './text';
  import Icon from './Icon.svelte';
  import { tagKind } from './tag-style';
  let { value = $bindable(''), site, mode, connection, disabled, onsearch, ontypes = () => {} }: {
    value: string; site: Site; mode: Mode; connection: ConnectionPreference; disabled: boolean; onsearch: (event: SubmitEvent) => void; ontypes?: (types: Record<string, string>) => void;
  } = $props();
  let input: HTMLInputElement;
  let popup = $state<HTMLDivElement>();
  let focused = $state(false), caret = $state(0), active = $state(-1);
  let composing = $state(false);
  let target = $state<CompletionTarget | null>(null);
  let completion = $state<CompletionState>({ items: [], busy: false, failed: false });
  const controller = new CompletionController(
    (query) => invoke('suggest_tags', { query }),
    (generation) => invoke('cancel_tag_suggestions', { generation }),
    (next) => { completion = next; active = -1; if (next.items.length) ontypes(Object.fromEntries(next.items.map(item => [item.name, tagKind(item.tagType)]))); },
  );
  $effect(() => {
    const next = focused && !disabled && !composing && siteCapability(site).tags ? completionTarget(value, caret) : null;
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
      const bounds = element.getBoundingClientRect();
      element.style.maxHeight = `${Math.max(0, Math.min(420, window.innerHeight - bounds.top - 8))}px`;
      element.style.maxWidth = `${Math.max(0, window.innerWidth - bounds.left - 8)}px`;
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
  export function focusInput() {
    if (!input || disabled) return;
    composing = false; input.focus(); position(); focused = false; controller.clear();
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
    if (composing || event.isComposing) return;
    // 部分WebKit先结束组合再派发确认键；229仍归IME，不能选择候选或提交搜索。
    if (event.keyCode === 229) { if (event.key === 'Enter') event.preventDefault(); return; }
    if (event.key === 'Escape') { event.preventDefault(); focused = false; controller.clear(); }
    else if (completion.items.length && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
      event.preventDefault(); void moveCandidate(event.key);
    } else if (event.key === 'Enter' && active >= 0) { event.preventDefault(); void choose(active); }
  }
  function typeLabel(kind: number | null) {
    return kind === 0 ? text.tagGeneral : kind === 1 ? text.tagArtist : kind === 3 ? text.tagCopyright : kind === 4 ? text.tagCharacter : text.tagTypeUnknown;
  }
</script>

<div class="tag-search">
  <form class="search-placeholder" onsubmit={(event) => { event.preventDefault(); if (composing) return; focused = false; controller.clear(); onsearch(event); }}>
    <input bind:this={input} data-setting="search" aria-label={text.search} title={value || text.searchPlaceholder} bind:value placeholder={text.searchPlaceholder} maxlength="1024" {disabled}
      role="combobox" aria-autocomplete="list" aria-expanded={completion.items.length > 0} aria-controls="tag-options" aria-activedescendant={active >= 0 ? `tag-option-${active}` : undefined}
      onfocus={() => { focused = true; position(); }} onblur={() => { composing = false; focused = false; controller.clear(); }}
      oncompositionstart={() => { composing = true; controller.clear(); }}
      oncompositionend={() => { composing = false; position(); focused = document.activeElement === input; }}
      oninput={() => { focused = true; position(); }} onclick={() => { focused = true; position(); }} onkeyup={keyup} onkeydown={keydown} />
    <button type="submit" aria-label={text.search} {disabled}><Icon name="search" /></button>
  </form>
  {#if completion.items.length || completion.busy || completion.failed || completion.connection}
    <div bind:this={popup} class="tag-popup" data-tag-completion data-tag-connection={completion.connection ?? undefined}>
      {#if completion.busy}<p role="status"><StatusTone label={text.tagCompleting} /></p>{/if}
      {#if completion.failed}<p role="status"><StatusTone kind="warning" label={completion.errorMessage ? `${completion.errorMessage} · ${text.tagCompletionFailed}` : text.tagCompletionFailed} /></p>{/if}
      <div id="tag-options" role="listbox" aria-label={text.tagCandidates} title={mode === 'offline' ? text.tagOfflineHint : text.tagCompletionHint}>
        {#each completion.items as item, index (item.name)}
          <button type="button" class="tag-colored" data-tag-type={tagKind(item.tagType)} id={`tag-option-${index}`} role="option" aria-selected={active === index} tabindex="-1" data-tag-candidate={item.name}
            onpointerdown={(event) => event.preventDefault()} onclick={() => choose(index)}>
            <span>{item.name}</span><small>{typeLabel(item.tagType)} · {item.postCount === null ? text.tagCountUnknown : item.postCount.toLocaleString()}</small>
          </button>
        {/each}
      </div>
    </div>
  {/if}
</div>

<style>
  .tag-search { position: relative; min-width: 180px; flex: 1 1 240px; max-width: 480px; }
  .tag-popup { position: absolute; z-index: 20; top: calc(100% + 8px); left: 0; width: min(400px, 85vw); max-height: 420px; overflow-y: auto; padding: 6px; background: var(--glass-surface); backdrop-filter: var(--glass-filter); border: 1px solid var(--glass-edge); border-radius: var(--radius-lg); box-shadow: var(--panel-shadow); }
  .tag-popup p { margin: 8px 12px; font-size: 12px; color: var(--muted); }
  [role="option"] { width: 100%; display: flex; flex-direction: column; align-items: flex-start; gap: 2px; padding: 9px 12px; border: 0; border-radius: var(--radius); text-align: left; overflow-wrap: anywhere; background: var(--surface); margin-block: 6px; box-shadow: var(--raised); }
  [role="option"].tag-colored { border-left: 3px solid var(--tile-color); color: var(--ink); }
  [role="option"][aria-selected="true"], [role="option"]:hover { background: var(--selected); box-shadow: var(--inset); }
  small { color: var(--muted); }
  @media (max-width: 700px) { .tag-search { flex: 1 1 180px; min-width: 0; max-width: none; } }
</style>
