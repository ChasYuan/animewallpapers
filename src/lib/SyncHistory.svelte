<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import type { Site, SyncHistoryPage, SyncOperation, SyncInspection } from './contracts';
  import { SyncHistoryRequests, canInspectSync, syncHistoryError, syncStateLabel, syncInspectionLabel } from './sync-history';
  import { nextIdentityCheck, identityError } from './account-check';
  import { text } from './text';
  let { site, sessionGeneration, onclose, onactivity, onrefresh }: { site: Site; sessionGeneration: number; onclose: () => void; onactivity: (active: boolean) => void; onrefresh: () => void } = $props();
  const requests = new SyncHistoryRequests();
  let items = $state<SyncOperation[]>([]), cursors = $state<(number | null)[]>([null]);
  let nextAfter = $state<number | null>(null), reviewId = $state<number | null>(null);
  let confirmedOnly = $state(false), busy = $state(false), armed = $state(false);
  let error = $state(''), message = $state('');
  let pendingGeneration = $state(0), disposed = false;
  async function load(reset = false) {
    if (reset) cursors = [null];
    const request = requests.begin(), session = sessionGeneration, confirmed = confirmedOnly;
    busy = true; armed = false; reviewId = null; nextAfter = null; items = []; error = ''; message = '';
    try {
      const result = await invoke<SyncHistoryPage>('get_account_sync_history', { query: { site, sessionGeneration: session, after: cursors.at(-1), confirmedOnly: confirmed } });
      if (requests.accept(request, session, confirmed, result)) { items = result.page.items; nextAfter = result.page.nextAfter; reviewId = result.reviewId; }
    } catch (cause) { if (requests.current(request)) error = syncHistoryError(cause); }
    finally { if (requests.current(request)) busy = false; }
    return request;
  }
  async function clear() {
    if (busy || !armed || reviewId === null || !confirmedOnly) return;
    const request = requests.begin(), reviewed = reviewId;
    busy = true; armed = false; reviewId = null; error = ''; message = '';
    try {
      const count = await invoke<number>('clear_account_sync_history', { query: { site, sessionGeneration, reviewId: reviewed } });
      if (requests.current(request)) {
        // 清理当前页后，从首批重新读取，避免删除后旧游标造成遗漏。
        const refreshed = await load(true);
        if (requests.current(refreshed)) message = `${text.syncHistoryCleared}：${count}`;
      }
    } catch (cause) { if (requests.current(request)) { error = syncHistoryError(cause); busy = false; } }
  }
  async function inspect(item: SyncOperation) {
    if (busy || !canInspectSync(item.state)) return;
    const request = requests.begin(), generation = nextIdentityCheck();
    busy = true; armed = false; reviewId = null; error = ''; message = ''; pendingGeneration = generation; onactivity(true);
    try {
      const result = await invoke<SyncInspection>('inspect_account_sync', { query: { site, sessionGeneration, operationId: item.operationId }, generation });
      if (requests.current(request) && result.sessionGeneration === sessionGeneration && result.operationId === item.operationId) {
        const refreshed = await load();
        if (requests.current(refreshed)) message = `#${item.postId} · ${syncInspectionLabel(result.outcome)}`;
      }
    } catch (cause) { if (requests.current(request)) error = identityError(cause); }
    finally { if (!disposed && pendingGeneration === generation) { pendingGeneration = 0; busy = false; onactivity(false); onrefresh(); } }
  }
  async function cancelInspection() {
    const generation = pendingGeneration;
    if (!generation) return;
    const request = requests.begin(); pendingGeneration = 0; onactivity(false);
    try { await invoke('cancel_account_read', { site, generation }); if (requests.current(request)) await load(); }
    catch (cause) { if (requests.current(request)) error = identityError(cause); }
    finally { if (!disposed) { busy = false; onrefresh(); } }
  }
  onMount(() => { void load(); });
  onDestroy(() => { disposed = true; requests.dispose(); onactivity(false); if (pendingGeneration) void invoke('cancel_account_read', { site, generation: pendingGeneration }).catch(() => {}); });
</script>

<section class="sync-history" aria-labelledby="sync-history-title">
  <div class="panel-heading"><h3 id="sync-history-title">{text.syncHistoryTitle}</h3><button data-action="close-sync-history" onclick={onclose}>{text.close}</button></div>
  <p class="notice">{text.syncHistoryHint}</p>
  <p class="notice">{text.syncInspectHint}</p>
  <div class="actions">
    <button data-action="sync-all-records" aria-pressed={!confirmedOnly} disabled={busy} onclick={() => { confirmedOnly = false; void load(true); }}>{text.syncAllRecords}</button>
    <button data-action="sync-confirmed-records" aria-pressed={confirmedOnly} disabled={busy} onclick={() => { confirmedOnly = true; void load(true); }}>{text.syncConfirmedRecords}</button>
    <button data-action="refresh-sync-history" disabled={busy} onclick={() => { void load(); }}>{text.syncHistoryRefresh}</button>
  </div>
  {#if busy}<p role="status">{text.loading}</p>{/if}
  {#if pendingGeneration}<button data-action="cancel-sync-inspection" onclick={() => { void cancelInspection(); }}>{text.cancel}</button>{/if}
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if message}<p role="status" data-status="sync-history-cleared">{message}</p>{/if}
  {#if !busy && !error && items.length === 0}<p data-status="sync-history-empty">{text.syncHistoryEmpty}</p>{/if}
  <ol>
    {#each items as item (item.operationId)}
      <li data-sync-operation-id={item.operationId}><strong>#{item.postId}</strong> · {text.syncBaseVote} {item.baseVote ?? '—'} → {text.syncTargetVote} {item.targetVote} · <span>{syncStateLabel(item.state)}</span>
        {#if canInspectSync(item.state)}<button data-action="inspect-sync-operation" disabled={busy} onclick={() => { void inspect(item); }}>{text.syncInspect}</button>{/if}
      </li>
    {/each}
  </ol>
  <div class="actions">
    <button data-action="sync-history-previous" disabled={busy || cursors.length < 2} onclick={() => { cursors = cursors.slice(0, -1); void load(); }}>{text.previous}</button><span>{cursors.length}</span>
    <button data-action="sync-history-next" disabled={busy || nextAfter === null || cursors.length >= 1000} onclick={() => { if (nextAfter !== null) { cursors = [...cursors, nextAfter]; void load(); } }}>{text.next}</button>
  </div>
  {#if confirmedOnly && reviewId !== null && !busy}
    <p class="notice">{text.syncClearHint}</p>
    {#if armed}
      <p data-status="sync-review-count">{text.syncReviewCount}：{items.length}</p>
      <div class="actions"><button data-action="confirm-clear-sync-history" onclick={() => { void clear(); }}>{text.syncClearConfirm}</button><button data-action="cancel-clear-sync-history" onclick={() => { armed = false; }}>{text.syncClearCancel}</button></div>
    {:else}<button data-action="review-clear-sync-history" onclick={() => { armed = true; }}>{text.syncReviewClear}</button>{/if}
  {/if}
</section>

<style>
  .sync-history { border-top: 1px solid var(--border); margin-top: 16px; padding-top: 8px; }
  .actions { display: flex; gap: 8px; flex-wrap: wrap; align-items: center; }
  li { padding: 6px 0; }
</style>
