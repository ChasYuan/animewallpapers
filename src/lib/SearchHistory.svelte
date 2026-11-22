<script lang="ts">
  import Icon from './Icon.svelte';
  import StatusTone from './StatusTone.svelte';
  import { siteCapability } from './capabilities.svelte.ts';
  import { onMount, onDestroy } from 'svelte';
  import { invoke } from './desktop';
  import type { HistoryPage, SearchHistory, SearchSpec, LocalInteger } from './contracts';
  import { validateHistoryPage } from './history-page';
  import { text } from './text';
  import { formatTagSearch } from './search';
  import { orderLabel } from './query-order';
  import { scoreRangeLabel } from './score-range';
  import { dimensionsLabel } from './dimensions';
  import { aspectRangeLabel } from './aspect-range';
  import { discoveryLabel } from './discovery';
  import { revealPanelPage } from './panel-page';
  let { onclose, onapply }: { onclose: () => void; onapply: (spec: SearchSpec) => void } = $props();
  let dialog: HTMLDialogElement;
  let items = $state<SearchHistory[]>([]);
  let cursors = $state<(LocalInteger | null)[]>([null]);
  let nextBefore = $state<LocalInteger | null>(null);
  let busy = $state(false);
  let ready = $state(false);
  let confirming = $state(false);
  let error = $state('');
  let notice = $state('');
  let clearError = $state('');
  let clearUnknown = $state(false);
  let revision = 0;
  let pageKey = '';
  function message(cause: unknown) { return typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.historyFailed; }
  async function load(reset = false, clearNotice = true, revealFirst = false) {
    const origin = document.activeElement;
    if (reset) cursors = [null];
    if (clearNotice) { notice = ''; clearError = ''; }
    const current = ++revision;
    const key = JSON.stringify(cursors.at(-1));
    if (key !== pageKey) { items = []; ready = false; pageKey = key; }
    busy = true; confirming = false; error = ''; nextBefore = null;
    try {
      const before = cursors.at(-1) ?? null;
      const result = validateHistoryPage(await invoke<HistoryPage>('get_search_history', { query: { before, limit: 20 } }), before);
      if (current === revision) { items = result.items; nextBefore = result.nextBefore; ready = true; clearUnknown = false; }
    } catch (cause) { if (current === revision) error = message(cause); }
    finally {
      if (current === revision) {
        busy = false;
        if (revealFirst) await revealPanelPage(dialog, '[data-status="search-history-error"], [data-status="search-history-empty"], .favorites-list > li', '[data-action="apply-history"]', origin, () => current === revision);
      }
    }
  }
  async function clear() {
    if (busy || !confirming || clearUnknown) return;
    const current = revision;
    const origin = document.activeElement;
    busy = true; confirming = false; error = ''; notice = ''; clearError = '';
    try {
      await invoke('clear_search_history');
      if (current === revision) notice = text.historyCleared;
    } catch (cause) {
      if (current === revision) { clearError = message(cause); clearUnknown = true; notice = text.historyClearUnconfirmed; }
    } finally {
      // 提交失败也可能已写入，撤销旧页并只读核对；不自动重复清空。
      if (current === revision) {
        items = []; ready = false; pageKey = ''; await load(true, false);
        const target = clearError ? '[data-status="search-history-clear-error"]' : error ? '[data-status="search-history-error"]' : '[data-status="search-history-cleared"]';
        await revealPanelPage(dialog, target, 'button', origin, () => current + 1 === revision);
      }
    }
  }
  async function cancelClear() {
    const current = revision, origin = document.activeElement;
    confirming = false;
    await revealPanelPage(dialog, '[data-action="review-clear-history"]', 'button', origin, () => current === revision && !confirming);
  }
  onMount(() => { dialog.showModal(); void load(); });
  onDestroy(() => { ++revision; });
</script>

<dialog bind:this={dialog} class="favorites-panel" aria-labelledby="history-title" onclose={onclose}>
  <div class="panel-heading"><h2 id="history-title" title={text.historyHint}>{text.searchHistory}</h2><button class="circle-button" data-action="close-history" aria-label={text.close} title={text.close} onclick={() => dialog.close()}><Icon name="close" size={18} /></button></div>
  <div class="favorite-batch-actions">
    <button data-action="refresh-history" disabled={busy} onclick={() => load()}><Icon name="refresh" size={16} />{text.refresh}</button>
    <button data-action="review-clear-history" disabled={busy || clearUnknown || !ready || !!error || items.length === 0} onclick={() => { confirming = true; }}>{text.clearHistory}</button>
  </div>
  {#if confirming}<section class="favorite-batch-review">
    <p>{text.clearHistoryHint}</p>
    <button class="danger-button" data-action="confirm-clear-history" disabled={busy} onclick={clear}>{text.clearHistory}</button>
    <button data-action="cancel-clear-history" disabled={busy} onclick={cancelClear}>{text.cancel}</button>
  </section>{/if}
  {#if error}<p role="alert" tabindex="-1" class="error" data-status="search-history-error">{error}</p>{/if}
  {#if clearError}<p role="alert" tabindex="-1" class="error" data-status="search-history-clear-error">{clearError}</p>{/if}
  {#if clearUnknown}<p class="notice" data-status="search-history-clear-unknown">{text.historyClearReadRequired}</p>{/if}
  {#if notice}<p role="status" tabindex="-1" data-status={clearError ? 'search-history-clear-unconfirmed' : 'search-history-cleared'}><StatusTone kind={clearError ? 'warning' : 'success'} label={notice} showLabel /></p>{/if}
  {#if error && ready}<p class="notice" data-status="search-history-stale">{text.historyListStale}</p>{/if}
  {#if busy}<p role="status" data-status="search-history-loading"><StatusTone label={text.loading} /></p>{:else if ready && !error && items.length === 0}<p class="panel-empty" tabindex="-1" data-status="search-history-empty">{text.noHistory}</p>{/if}
  <ol class="favorites-list" aria-busy={busy}>
    {#each items as item (item.id)}<li data-history-id={item.id}>
      <div><strong>{formatTagSearch({ tags: item.spec.tags ?? [], excludedTags: item.spec.excludedTags ?? [] }) || discoveryLabel(item.spec)}</strong>
        <p class="notice">{item.spec.site === 'yandere' ? 'Yande.re' : 'Konachan'} · {text[item.spec.rating]} · {item.spec.limit} · {item.spec.discovery?.kind === 'recent' || item.spec.discovery?.kind === 'calendar' ? text.scoreDescending : orderLabel(item.spec)}{item.spec.aggregateScore ? ` · ${scoreRangeLabel(item.spec.aggregateScore)}` : ''}{dimensionsLabel(item.spec) ? ` · ${dimensionsLabel(item.spec)}` : ''}{item.spec.aspectRatio ? ` · ${aspectRangeLabel(item.spec.aspectRatio)}` : ''}</p></div>
      <button data-action="apply-history" disabled={!siteCapability(item.spec.site).browsing || busy || !!error} onclick={() => onapply(item.spec)}>{text.applySearch}</button>
    </li>{/each}
  </ol>
  <nav class="page-navigation" aria-label={text.searchHistory}>
    <button data-action="previous-history" disabled={busy || cursors.length === 1} onclick={() => { cursors = cursors.slice(0, -1); void load(false, true, true); }}>{text.previous}</button>
    <span>{cursors.length}</span>
    <button data-action="next-history" disabled={busy || nextBefore === null || cursors.length >= 5} onclick={() => { if (nextBefore !== null) { cursors = [...cursors, nextBefore]; void load(false, true, true); } }}>{text.next}</button>
  </nav>
</dialog>
