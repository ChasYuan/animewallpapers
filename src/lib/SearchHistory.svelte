<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import type { HistoryPage, SearchHistory, SearchSpec } from './contracts';
  import { text } from './text';
  import { formatTagSearch } from './search';
  import { orderLabel } from './query-order';
  import { scoreRangeLabel } from './score-range';
  import { dimensionsLabel } from './dimensions';
  import { aspectRangeLabel } from './aspect-range';
  import { discoveryLabel } from './discovery';
  let { onclose, onapply }: { onclose: () => void; onapply: (spec: SearchSpec) => void } = $props();
  let dialog: HTMLDialogElement;
  let items = $state<SearchHistory[]>([]);
  let cursors = $state<(number | null)[]>([null]);
  let nextBefore = $state<number | null>(null);
  let busy = $state(false);
  let ready = $state(false);
  let confirming = $state(false);
  let error = $state('');
  let revision = 0;
  function message(cause: unknown) { return typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.historyFailed; }
  async function load(reset = false) {
    if (reset) cursors = [null];
    const current = ++revision;
    busy = true; ready = false; confirming = false; error = ''; items = []; nextBefore = null;
    try {
      const result = await invoke<HistoryPage>('get_search_history', { query: { before: cursors.at(-1), limit: 20 } });
      if (current === revision) { items = result.items; nextBefore = result.nextBefore; ready = true; }
    } catch (cause) { if (current === revision) error = message(cause); }
    finally { if (current === revision) busy = false; }
  }
  async function clear() {
    if (busy || !confirming) return;
    const current = revision;
    busy = true; error = '';
    try {
      await invoke('clear_search_history');
      if (current === revision) await load(true);
    } catch (cause) { if (current === revision) error = message(cause); }
    finally { if (current === revision) busy = false; }
  }
  onMount(() => { dialog.showModal(); void load(); });
  onDestroy(() => { ++revision; });
</script>

<dialog bind:this={dialog} class="favorites-panel" aria-labelledby="history-title" onclose={onclose}>
  <div class="panel-heading"><h2 id="history-title">{text.searchHistory}</h2><button class="circle-button" data-action="close-history" aria-label={text.close} onclick={() => dialog.close()}>×</button></div>
  <p class="notice">{text.historyHint}</p>
  <button data-action="refresh-history" disabled={busy} onclick={() => load(true)}>{text.refresh}</button>
  <button data-action="review-clear-history" disabled={busy || !ready || items.length === 0} onclick={() => { confirming = true; }}>{text.clearHistory}</button>
  {#if confirming}<section class="favorite-batch-review">
    <p>{text.clearHistoryHint}</p>
    <button data-action="confirm-clear-history" disabled={busy} onclick={clear}>{text.clearHistory}</button>
    <button data-action="cancel-clear-history" disabled={busy} onclick={() => { confirming = false; }}>{text.cancel}</button>
  </section>{/if}
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if busy}<p role="status">{text.loading}</p>{:else if ready && items.length === 0}<p>{text.noHistory}</p>{/if}
  <ol class="favorites-list" aria-busy={busy}>
    {#each items as item (item.id)}<li data-history-id={item.id}>
      <span>{item.spec.site === 'yandere' ? 'yande.re' : 'Konachan'} · {formatTagSearch({ tags: item.spec.tags ?? [], excludedTags: item.spec.excludedTags ?? [] }) || discoveryLabel(item.spec)} · {text[item.spec.rating]} · {item.spec.limit} · {item.spec.discovery?.kind === 'recent' || item.spec.discovery?.kind === 'calendar' ? text.scoreDescending : orderLabel(item.spec)}{item.spec.aggregateScore ? ` · ${scoreRangeLabel(item.spec.aggregateScore)}` : ''}{dimensionsLabel(item.spec) ? ` · ${dimensionsLabel(item.spec)}` : ''}{item.spec.aspectRatio ? ` · ${aspectRangeLabel(item.spec.aspectRatio)}` : ''}</span>
      <button data-action="apply-history" disabled={busy} onclick={() => onapply(item.spec)}>{text.applySearch}</button>
    </li>{/each}
  </ol>
  <nav aria-label={text.searchHistory}>
    <button data-action="previous-history" disabled={busy || cursors.length === 1} onclick={() => { cursors = cursors.slice(0, -1); void load(); }}>{text.previous}</button>
    <span>{cursors.length}</span>
    <button data-action="next-history" disabled={busy || nextBefore === null || cursors.length >= 5} onclick={() => { if (nextBefore !== null) { cursors = [...cursors, nextBefore]; void load(); } }}>{text.next}</button>
  </nav>
</dialog>
