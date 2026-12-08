<script lang="ts">
  import Icon from './Icon.svelte';
  import StatusTone from './StatusTone.svelte';
  import { onMount, onDestroy, untrack, tick } from 'svelte';
  import { invoke } from './desktop';
  import type { ViewEntry, ViewPage, Rating, Site, LocalInteger } from './contracts';
  import { validateViewPage } from './history-page';
  import { siteCapability } from './capabilities.svelte';
  import { text } from './text';
  import SavedPostViewer from './SavedPostViewer.svelte';
  import { revealPanelPage } from './panel-page';
  import type { ConnectionPreference, Mode } from './contracts';
  let { initialSite, rating, mode, connection, onclose, onsearch, onuploader, ondownloadqueued }: { initialSite: Site; rating: Rating; mode: Mode; connection: ConnectionPreference; onclose: () => void; onuploader?: (site: Site, name: string) => void; onsearch: (site: Site, tag: string) => void; ondownloadqueued?: () => void } = $props();
  let opened = $state<{site: Site; postId: LocalInteger} | null>(null);
  let site = $state<Site>(untrack(() => initialSite));
  let dialog: HTMLDialogElement;
  let items = $state<ViewEntry[]>([]);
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
  function message(cause: unknown) { return typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.viewHistoryFailed; }
  async function load(reset = false, clearNotice = true, revealFirst = false) {
    const origin = document.activeElement;
    if (reset) cursors = [null];
    if (clearNotice) { notice = ''; clearError = ''; }
    const current = ++revision;
    opened = null;
    const key = JSON.stringify([site, rating, cursors.at(-1)]);
    if (key !== pageKey) { items = []; ready = false; pageKey = key; }
    busy = true; confirming = false; error = ''; nextBefore = null;
    try {
      const query = { site, rating, before: cursors.at(-1) ?? null, limit: 20 };
      const result = validateViewPage(await invoke<ViewPage>('get_view_history', { query }), query.site, query.rating, query.before);
      if (current === revision) { items = result.items; nextBefore = result.nextBefore; ready = true; clearUnknown = false; }
    } catch (cause) { if (current === revision) error = message(cause); }
    finally {
      if (current === revision) {
        busy = false;
        if (revealFirst) await revealPanelPage(dialog, '[data-status="view-history-error"], [data-status="view-history-empty"], .favorites-list > li', '[data-action="reopen-history-post"]', origin, () => current === revision);
      }
    }
  }
  async function finishViewer(viewed: boolean, lastKey?: { site: Site; postId: LocalInteger }) {
    const key = lastKey ?? opened;
    const origin = document.activeElement;
    opened = null;
    if (!key) return;
    const current = revision + (viewed ? 1 : 0);
    if (viewed) await load(true);
    await tick();
    if (current !== revision || !dialog.open || (document.activeElement !== origin && document.activeElement !== document.body)) return;
    const button = dialog.querySelector<HTMLButtonElement>(`[data-view-post-id="${key.postId}"] [data-action="reopen-history-post"]`)
      ?? dialog.querySelector<HTMLButtonElement>('[data-action="refresh-view-history"]');
    button?.focus();
  }
  async function clear() {
    if (busy || !confirming || clearUnknown) return;
    const current = revision;
    const origin = document.activeElement;
    busy = true; confirming = false; error = ''; notice = ''; clearError = '';
    try {
      await invoke('clear_view_history');
      if (current === revision) notice = text.viewHistoryCleared;
    } catch (cause) {
      if (current === revision) { clearError = message(cause); clearUnknown = true; notice = text.historyClearUnconfirmed; }
    } finally {
      // 清空两站记录的回执未知时，先读回当前范围，不能沿旧行再次清空。
      if (current === revision) {
        items = []; ready = false; pageKey = ''; await load(true, false);
        const target = clearError ? '[data-status="view-history-clear-error"]' : error ? '[data-status="view-history-error"]' : '[data-status="view-history-cleared"]';
        await revealPanelPage(dialog, target, 'button', origin, () => current + 1 === revision);
      }
    }
  }
  async function cancelClear() {
    const current = revision, origin = document.activeElement;
    confirming = false;
    await revealPanelPage(dialog, '[data-action="review-clear-view-history"]', 'button', origin, () => current === revision && !confirming);
  }
  onMount(() => { dialog.showModal(); void load(); });
  onDestroy(() => { ++revision; });
</script>

<dialog bind:this={dialog} class="favorites-panel" aria-labelledby="view-history-title" onclose={onclose}>
  <div class="panel-heading"><h2 id="view-history-title" title={text.viewHistoryHint}>{text.viewHistory}</h2><button class="circle-button" data-action="close-view-history" aria-label={text.close} title={text.close} onclick={() => dialog.close()}><Icon name="close" size={18} /></button></div>
  <div class="favorite-filters">
    <label>{text.site}<select data-setting="view-history-site" bind:value={site} disabled={busy} onchange={() => load(true)}><option value="yandere">Yande.re</option><option value="konachan" disabled={!siteCapability('konachan').browsing}>{siteCapability('konachan').browsing ? 'Konachan' : 'Konachan · 暂不可用'}</option></select></label>
    <span>{text.contentRating}：{text[rating]}</span>
    <button data-action="refresh-view-history" disabled={busy} onclick={() => load()}><Icon name="refresh" size={16} />{text.refresh}</button>
    <button data-action="review-clear-view-history" disabled={busy || clearUnknown || !ready || !!error || items.length === 0} onclick={() => { confirming = true; }}>{text.clearViewHistory}</button>
  </div>
  {#if confirming}<section class="favorite-batch-review">
    <p>{text.clearViewHistoryHint}</p>
    <button class="danger-button" data-action="confirm-clear-view-history" disabled={busy} onclick={clear}>{text.clearViewHistory}</button>
    <button data-action="cancel-clear-view-history" disabled={busy} onclick={cancelClear}>{text.cancel}</button>
  </section>{/if}
  {#if error}<p role="alert" tabindex="-1" class="error" data-status="view-history-error">{error}</p>{/if}
  {#if clearError}<p role="alert" tabindex="-1" class="error" data-status="view-history-clear-error">{clearError}</p>{/if}
  {#if clearUnknown}<p class="notice" data-status="view-history-clear-unknown">{text.historyClearReadRequired}</p>{/if}
  {#if notice}<p role="status" tabindex="-1" data-status={clearError ? 'view-history-clear-unconfirmed' : 'view-history-cleared'}><StatusTone kind={clearError ? 'warning' : 'success'} label={notice} showLabel /></p>{/if}
  {#if error && ready}<p class="notice" data-status="view-history-stale">{text.historyListStale}</p>{/if}
  {#if opened}{#key `${opened.site}-${opened.postId}`}<SavedPostViewer onuploader={onuploader ? (targetSite, name) => { opened = null; onuploader(targetSite, name); } : undefined} {ondownloadqueued} selected={opened} items={items.map(item => ({ site: item.post.site, postId: item.post.postId }))} {mode} {connection} onsearch={(targetSite, tag) => { opened = null; onsearch(targetSite, tag); }} onclose={finishViewer} />{/key}{/if}
  {#if busy}<p role="status" data-status="view-history-loading"><StatusTone label={text.loading} /></p>{:else if ready && !error && items.length === 0}<p class="panel-empty" tabindex="-1" data-status="view-history-empty">{text.noViewHistory}</p>{/if}
  <ol class="favorites-list" aria-busy={busy}>
    {#each items as item (item.id)}<li data-view-history-id={item.id} data-view-post-id={item.post.postId}>
      <div><strong>{item.post.site === 'yandere' ? 'Yande.re' : 'Konachan'} · #{item.post.postId}</strong><p>{item.post.width} × {item.post.height} · {text[item.post.contentRating]} · {text.score} {item.post.aggregateScore}</p><p>{text.uploader}：{item.post.uploader || text.unknown}</p><p class="favorite-tags">{text.tags}：{item.post.tags.join(' · ') || text.noTags}</p></div>
      <button data-action="reopen-history-post" disabled={busy || !!error || (opened !== null && opened.postId !== item.post.postId)} onclick={() => { if (!busy && !error && !opened) opened = {site: item.post.site, postId: item.post.postId}; }}>{text.reopenPost}</button>
    </li>{/each}
  </ol>
  <nav class="page-navigation" aria-label={text.viewHistory}>
    <button data-action="previous-view-history" disabled={busy || cursors.length === 1} onclick={() => { cursors = cursors.slice(0, -1); void load(false, true, true); }}>{text.previous}</button>
    <span>{cursors.length}</span>
    <button data-action="next-view-history" disabled={busy || nextBefore === null || cursors.length >= 10} onclick={() => { if (nextBefore !== null) { cursors = [...cursors, nextBefore]; void load(false, true, true); } }}>{text.next}</button>
  </nav>
</dialog>
