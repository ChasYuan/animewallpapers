<script lang="ts">
  import { onDestroy, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import type { ConnectionPreference, Mode, Site } from './contracts';
  import { candidateIndex, completionTarget, insertCompletion, CompletionController, type CompletionState, type CompletionTarget } from './completion';
  import { text } from './text';
  let { value = $bindable(''), site, mode, connection, disabled, onsearch }: {
    value: string; site: Site; mode: Mode; connection: ConnectionPreference; disabled: boolean; onsearch: (event: SubmitEvent) => void;
  } = $props();
  let input: HTMLInputElement;
  let focused = $state(false), caret = $state(0), active = $state(-1);
  let target = $state<CompletionTarget | null>(null);
  let completion = $state<CompletionState>({ items: [], busy: false, failed: false });
  const controller = new CompletionController(
    (query) => invoke('suggest_tags', { query }),
    (generation) => invoke('cancel_tag_suggestions', { generation }),
    (next) => { completion = next; active = -1; },
  );
  $effect(() => {
    const next = focused && !disabled ? completionTarget(value, caret) : null;
    target = next;
    controller.update(next ? { site, mode, connection, prefix: next.prefix } : null);
  });
  onDestroy(() => controller.dispose());
  function position() { caret = input.selectionStart ?? value.length; }
  async function choose(index: number) {
    if (!target || !completion.items[index]) return;
    try {
      const result = insertCompletion(value, target, completion.items[index].name);
      value = result.value; focused = false; controller.clear();
      await tick(); input.focus(); input.setSelectionRange(result.caret, result.caret);
      // 选择只修改草稿；再次输入或移动光标才重新打开候选。
      focused = false;
    } catch { controller.clear(); }
  }
  function keydown(event: KeyboardEvent) {
    if (event.isComposing) return;
    if (event.key === 'Escape') { event.preventDefault(); focused = false; controller.clear(); }
    else if (completion.items.length && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
      event.preventDefault(); active = candidateIndex(active, event.key, completion.items.length);
    } else if (event.key === 'Enter' && active >= 0) { event.preventDefault(); void choose(active); }
  }
  function typeLabel(kind: number | null) {
    return kind === 0 ? text.tagGeneral : kind === 1 ? text.tagArtist : kind === 3 ? text.tagCopyright : kind === 4 ? text.tagCharacter : text.tagTypeUnknown;
  }
</script>

<div class="tag-search">
  <form class="search-placeholder" onsubmit={(event) => { focused = false; controller.clear(); onsearch(event); }}>
    <input bind:this={input} data-setting="search" aria-label={text.search} bind:value placeholder={text.searchPlaceholder} maxlength="520" {disabled}
      role="combobox" aria-autocomplete="list" aria-expanded={completion.items.length > 0} aria-controls="tag-options" aria-activedescendant={active >= 0 ? `tag-option-${active}` : undefined}
      onfocus={() => { focused = true; position(); }} onblur={() => { focused = false; controller.clear(); }}
      oninput={() => { focused = true; position(); }} onclick={() => { focused = true; position(); }} onkeyup={position} onkeydown={keydown} />
    <button type="submit" aria-label={text.search} {disabled}>⌕</button>
  </form>
  {#if completion.items.length || completion.busy || completion.failed || completion.connection}
    <div class="tag-popup" data-tag-completion>
      {#if completion.connection}<p data-tag-connection={completion.connection}>{text.activeConnection}：{completion.connection === 'offline' ? text.offline : text[completion.connection]}{completion.fallbackReason ? ` · ${text.fallback}` : ''}</p>{/if}
      {#if completion.busy}<p role="status">{text.tagCompleting}</p>{/if}
      {#if completion.failed}<p role="status">{completion.errorMessage ? `${completion.errorMessage} · ` : ''}{text.tagCompletionFailed}</p>{/if}
      <div id="tag-options" role="listbox" aria-label={text.tagCandidates}>
        {#each completion.items as item, index (item.name)}
          <button type="button" id={`tag-option-${index}`} role="option" aria-selected={active === index} tabindex="-1" data-tag-candidate={item.name}
            onpointerdown={(event) => event.preventDefault()} onclick={() => choose(index)}>
            <span>{item.name}</span><small>{typeLabel(item.tagType)} · {item.postCount === null ? text.tagCountUnknown : item.postCount.toLocaleString()}</small>
          </button>
        {/each}
      </div>
      {#if completion.items.length}<p>{mode === 'offline' ? text.tagOfflineHint : text.tagCompletionHint}</p>{/if}
    </div>
  {/if}
</div>

<style>
  .tag-search { position: relative; min-width: 0; }
  .tag-popup { position: absolute; z-index: 20; top: 100%; left: 0; width: min(360px, 85vw); max-height: 420px; overflow-y: auto; background: var(--surface); border: 1px solid var(--border); box-shadow: 0 4px 12px #0002; }
  .tag-popup p { margin: 8px 12px; font-size: 12px; color: var(--muted); }
  [role="option"] { width: 100%; display: flex; flex-direction: column; align-items: flex-start; padding: 8px 12px; border: 0; border-radius: 0; text-align: left; overflow-wrap: anywhere; }
  [role="option"][aria-selected="true"], [role="option"]:hover { background: var(--border); }
  small { color: var(--muted); }
  @media (max-width: 700px) { .tag-search { flex: 1; } }
</style>
