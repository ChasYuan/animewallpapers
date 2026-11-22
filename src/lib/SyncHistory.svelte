<script lang="ts">
  import Icon from './Icon.svelte';
  import StatusTone from './StatusTone.svelte';
  import { onMount, onDestroy, untrack } from 'svelte';
  import { accountSession } from './account-api';
  import { invoke } from './desktop';
  import type { LocalInteger, Site, SyncHistoryPage, SyncOperation, SyncInspection } from './contracts';
  import { SyncHistoryRequests, syncHistoryAnchor, sameSyncOperationId, canInspectSync, syncHistoryError, syncStateLabel, syncInspectionLabel, syncInspectionOutcome } from './sync-history';
  import { sourcePostId } from './local-integer';
  import { mutationCount } from './mutation-receipt';
  import { nextIdentityCheck, identityError } from './account-check';
  import { text } from './text';
  import { revealPanelPage } from './panel-page';
  let { site, sessionGeneration, accountPending, initialOperationId = null, initialPostId = null, initialUnresolvedOnly = false, filterPostId = null, onclose, onactivity, onrefresh }: { site: Site; sessionGeneration: number; accountPending: boolean; initialOperationId?: LocalInteger | null; initialPostId?: number | null; initialUnresolvedOnly?: boolean; filterPostId?: number | null; onclose: () => void; onactivity: (active: boolean) => void; onrefresh: () => Promise<void> } = $props();
  const scopedPost = untrack(() => filterPostId);
  const anchor = untrack(() => syncHistoryAnchor(initialOperationId));
  const jumpPostId = untrack(() => initialPostId === null ? null : sourcePostId(initialPostId));
  let jumpOperation = $state<LocalInteger | null>(anchor?.operationId ?? null);
  const requests = new SyncHistoryRequests();
  let section: HTMLElement;
  let items = $state<SyncOperation[]>([]), cursors = $state<(LocalInteger | null)[]>([anchor?.after ?? null]);
  let nextAfter = $state<LocalInteger | null>(null), reviewId = $state<number | null>(null);
  let confirmedOnly = $state(false), busy = $state(false), armed = $state(false);
  let unresolvedOnly = $state(untrack(() => initialUnresolvedOnly));
  let error = $state(''), message = $state('');
  let inspectionError = $state('');
  let cancelUnconfirmed = $state(false), pendingReadback = $state(false);
  let previousPending = false;
  let clearError = $state(''), clearUnconfirmed = $state(false);
  let pendingGeneration = $state(0), disposed = false;
  async function revealFeedback(origin: Element | null, request: number) {
    const dialog = section.closest<HTMLDialogElement>('dialog');
    if (!dialog) return;
    const selector = clearError ? '[data-status="sync-history-clear-error"]'
      : inspectionError ? '[data-status="sync-inspection-error"]'
      : error ? '[data-status="sync-history-error"]'
      : message ? '[data-status="sync-history-cleared"]' : null;
    if (selector) await revealPanelPage(dialog, `.sync-history ${selector}`, 'button:not(:disabled)', origin,
      () => requests.current(request) && !disposed);
  }
  async function load(reset = false, preserveCancel = false, revealFirst = false) {
    const origin = document.activeElement;
    const retainedCancel = preserveCancel && cancelUnconfirmed;
    const retainedError = retainedCancel ? inspectionError : '';
    const retainedCancelMessage = preserveCancel && message === text.syncInspectionCancelled ? message : '';
    pendingReadback = false;
    if (reset) { cursors = [null]; jumpOperation = null; }
    const request = requests.begin(), session = sessionGeneration, confirmed = confirmedOnly, unresolved = unresolvedOnly;
    busy = true; armed = false; reviewId = null; nextAfter = null; items = []; error = ''; message = retainedCancelMessage; inspectionError = retainedError; cancelUnconfirmed = retainedCancel; clearError = ''; clearUnconfirmed = false;
    try {
      if (scopedPost !== null && sourcePostId(scopedPost) !== scopedPost) throw new Error('sync_history_contract');
      const after = cursors.at(-1) ?? null;
      const target = jumpOperation !== null && jumpPostId !== null ? { operationId: jumpOperation, postId: jumpPostId } : null;
      const result = await invoke<SyncHistoryPage>('get_account_sync_history', { query: { site, sessionGeneration: session, after, confirmedOnly: confirmed, unresolvedOnly: unresolved, postId: scopedPost } });
      if (requests.accept(request, session, confirmed, result, after, target, unresolved, scopedPost)) { items = result.page.items; nextAfter = result.page.nextAfter; reviewId = result.reviewId; }
      else if (requests.current(request)) error = text.syncHistoryUnavailable;
    } catch (cause) { if (requests.current(request)) error = syncHistoryError(cause); }
    finally {
      if (requests.current(request)) {
        busy = false;
        const dialog = section.closest<HTMLDialogElement>('dialog');
        const selected = jumpOperation !== null && items.some(item => jumpOperation !== null && sameSyncOperationId(item.operationId, jumpOperation))
          ? `.sync-history [data-sync-operation-id="${jumpOperation}"]`
          : '.sync-history [data-status="sync-history-error"], .sync-history [data-status="sync-history-empty"], .sync-history > ol > li';
        if (revealFirst && dialog) await revealPanelPage(dialog, selected, '[data-action="inspect-sync-operation"]:not(:disabled)', origin, () => requests.current(request) && session === sessionGeneration && confirmed === confirmedOnly && unresolved === unresolvedOnly);
      }
    }
    return request;
  }
  async function clear() {
    if (busy || accountPending || !armed || reviewId === null || !confirmedOnly) return;
    const request = requests.begin(), reviewed = reviewId, reviewedCount = items.length;
    const origin = document.activeElement;
    busy = true; armed = false; reviewId = null; error = ''; message = ''; clearError = ''; clearUnconfirmed = false;
    let count: number | null = null, failure = '';
    try {
      count = mutationCount(await invoke<unknown>('clear_account_sync_history', { query: { site, sessionGeneration, reviewId: reviewed } }), reviewedCount);
      if (count === null) failure = text.syncClearReceiptInvalid;
    } catch (cause) { failure = syncHistoryError(cause); }
    finally {
      if (requests.current(request)) {
        // 回执失败也可能已提交；撤销旧页并从首批只读核对，不重复发送清理。
        const refreshed = await load(true);
        if (requests.current(refreshed)) {
          clearError = failure; clearUnconfirmed = !!failure;
          if (!failure && count !== null) message = `${text.syncHistoryCleared}：${count}`;
          await revealFeedback(origin, refreshed);
        }
      }
    }
  }
  async function inspect(item: SyncOperation) {
    if (busy || accountPending || !canInspectSync(item.state)) return;
    const request = requests.begin(), generation = nextIdentityCheck();
    const origin = document.activeElement;
    let refreshedRequest = request;
    busy = true; armed = false; reviewId = null; error = ''; message = ''; inspectionError = ''; cancelUnconfirmed = false; pendingGeneration = generation; onactivity(true);
    let failure = '', outcome: SyncInspection['outcome'] | null = null;
    try {
      const result = await invoke<unknown>('inspect_account_sync', { query: { site, sessionGeneration, operationId: item.operationId }, generation });
      if (requests.current(request)) {
        outcome = syncInspectionOutcome(result, sessionGeneration, item.operationId);
        if (outcome === null) failure = text.syncInspectReceiptInvalid;
      }
    } catch (cause) { if (requests.current(request)) failure = identityError(cause); }
    finally {
      // 核验可能已更新本地记录；失败或回执不符也只读重载，撤销旧页与清理许可。
      if (requests.current(request)) {
        const refreshed = await load();
        refreshedRequest = refreshed;
        if (requests.current(refreshed)) {
          inspectionError = failure;
          if (outcome !== null) message = `#${item.postId} · ${syncInspectionLabel(outcome)}`;
        }
      }
      if (!disposed && pendingGeneration === generation) {
        pendingGeneration = 0; busy = true;
        try { await onrefresh(); }
        finally { if (!disposed) { busy = false; onactivity(false); await revealFeedback(origin, refreshedRequest); } }
      }
    }
  }
  async function cancelInspection() {
    const generation = pendingGeneration;
    if (!generation) return;
    const origin = document.activeElement;
    const request = requests.begin(); pendingGeneration = 0; busy = true;
    let refreshedRequest = request;
    let failure = '';
    try { await accountSession.cancel(site, generation); }
    catch { failure = text.syncCancelReceiptUnknown; }
    finally {
      if (requests.current(request)) {
        const refreshed = await load();
        refreshedRequest = refreshed;
        if (requests.current(refreshed)) { inspectionError = failure; cancelUnconfirmed = !!failure; if (!failure) message = text.syncInspectionCancelled; }
      }
      if (!disposed) {
        busy = true;
        try { await onrefresh(); }
        finally { if (!disposed) { busy = false; onactivity(false); await revealFeedback(origin, refreshedRequest); } }
      }
    }
  }
  $effect(() => {
    const pending = accountPending;
    if (previousPending && !pending) pendingReadback = true;
    if (pending) untrack(() => { armed = false; reviewId = null; });
    previousPending = pending;
  });
  $effect(() => {
    if (pendingReadback && !accountPending && !busy) {
      pendingReadback = false;
      untrack(() => { if (!disposed) void load(false, true); });
    }
  });
  onMount(() => { void load(false, false, anchor !== null || unresolvedOnly); });
  onDestroy(() => { disposed = true; requests.dispose(); onactivity(false); if (pendingGeneration) void accountSession.cancel(site, pendingGeneration).catch(() => {}); });
</script>

<section bind:this={section} class="sync-history" aria-labelledby="sync-history-title">
  <div class="panel-heading"><h3 id="sync-history-title" title={`${text.syncHistoryHint}\n${text.syncInspectHint}`}>{text.syncHistoryTitle}</h3><button class="circle-button" data-action="close-sync-history" title={text.close} aria-label={text.close} onclick={onclose}><Icon name="close" size={18} /></button></div>
  {#if scopedPost !== null}<p class="notice" data-status="sync-history-post-scope">#{scopedPost} · {text.syncHistoryPostScope}</p>{/if}
  {#if jumpOperation !== null && cursors.length === 1 && !busy && !error}<p class="notice" data-status="sync-history-result-context">{items.some(item => jumpOperation !== null && sameSyncOperationId(item.operationId, jumpOperation)) ? text.syncHistoryResultContext : text.syncHistoryResultMissing}</p>{/if}
  <div class="actions">
    <button data-action="sync-all-records" aria-pressed={!confirmedOnly && !unresolvedOnly} disabled={busy} onclick={() => { confirmedOnly = false; unresolvedOnly = false; void load(true); }}>{text.syncAllRecords}</button>
    {#if scopedPost === null}<button data-action="sync-confirmed-records" aria-pressed={confirmedOnly} disabled={busy} onclick={() => { confirmedOnly = true; unresolvedOnly = false; void load(true); }}>{text.syncConfirmedRecords}</button>{/if}
    <button data-action="sync-unresolved-records" aria-pressed={unresolvedOnly} disabled={busy} onclick={() => { confirmedOnly = false; unresolvedOnly = true; void load(true); }}>{text.syncUnresolvedRecords}</button>
    <button data-action="refresh-sync-history" disabled={busy} onclick={() => { void load(); }}>{text.syncHistoryRefresh}</button>
  </div>
  {#if unresolvedOnly}<p class="notice" data-status="sync-history-unresolved-hint">{text.syncUnresolvedHint}</p>{/if}
  {#if busy}<p role="status"><StatusTone label={text.loading} /></p>{/if}
  {#if pendingGeneration}<button data-action="cancel-sync-inspection" onclick={() => { void cancelInspection(); }}>{text.cancel}</button>{/if}
  {#if error}<p role="alert" tabindex="-1" class="error" data-status="sync-history-error">{error}</p>{/if}
  {#if inspectionError}<p role="alert" tabindex="-1" class="error" data-status="sync-inspection-error">{inspectionError}</p><p class="notice" data-status={cancelUnconfirmed ? 'sync-inspection-cancel-unconfirmed' : 'sync-inspection-unconfirmed'}>{cancelUnconfirmed ? text.syncCancelUnconfirmed : text.syncInspectUnconfirmed}</p>{/if}
  {#if clearError}<p role="alert" tabindex="-1" class="error" data-status="sync-history-clear-error">{clearError}</p>{/if}
  {#if clearUnconfirmed}<p role="status" class="notice" data-status="sync-history-clear-unconfirmed">{text.syncClearUnconfirmed}</p>{/if}
  {#if message}<p role="status" tabindex="-1" data-status="sync-history-cleared"><StatusTone showLabel kind="info" label={message} /></p>{/if}
  {#if !busy && !error && items.length === 0}<p class="panel-empty" tabindex="-1" data-status="sync-history-empty">{text.syncHistoryEmpty}</p>{/if}
  <ol>
    {#each items as item (item.operationId)}
      <li tabindex="-1" data-sync-operation-id={item.operationId} data-sync-highlight={jumpOperation !== null && sameSyncOperationId(item.operationId, jumpOperation) ? 'true' : undefined}><strong>#{item.postId}</strong> · {text.syncBaseVote} {item.baseVote ?? '—'} → {text.syncTargetVote} {item.targetVote} · <StatusTone showLabel kind={item.state === 'confirmed' ? 'success' : item.state === 'submitting' ? 'busy' : item.state === 'paused' ? 'paused' : item.state === 'pending' ? 'info' : 'warning'} label={syncStateLabel(item.state)} />
        {#if item.state === 'conflict'}<p class="notice" data-status="sync-conflict-guidance">{text.syncConflictGuidance}</p>{/if}
        {#if canInspectSync(item.state)}<button data-action="inspect-sync-operation" disabled={busy || accountPending} onclick={() => { void inspect(item); }}>{text.syncInspect}</button>{/if}
      </li>
    {/each}
  </ol>
  <div class="actions">
    <button data-action="sync-history-previous" disabled={busy || cursors.length < 2} onclick={() => { cursors = cursors.slice(0, -1); void load(false, false, true); }}>{text.previous}</button><span>{cursors.length}</span>
    <button data-action="sync-history-next" disabled={busy || nextAfter === null || cursors.length >= 1000} onclick={() => { if (nextAfter !== null) { cursors = [...cursors, nextAfter]; void load(false, false, true); } }}>{text.next}</button>
  </div>
  {#if confirmedOnly && reviewId !== null && !busy && !accountPending}
    <p class="notice">{text.syncClearHint}</p>
    {#if armed}
      <p data-status="sync-review-count">{text.syncReviewCount}：{items.length}</p>
      <div class="actions"><button class="danger-button" data-action="confirm-clear-sync-history" onclick={() => { void clear(); }}>{text.syncClearConfirm}</button><button data-action="cancel-clear-sync-history" onclick={() => { armed = false; }}>{text.syncClearCancel}</button></div>
    {:else}<button data-action="review-clear-sync-history" onclick={() => { armed = true; }}>{text.syncReviewClear}</button>{/if}
  {/if}
</section>

<style>
  .sync-history { border-top: 1px solid var(--border); margin-top: 16px; padding-top: 8px; }
  .actions { display: flex; gap: 8px; flex-wrap: wrap; align-items: center; }
  ol { list-style: none; padding: 0; }
  li { padding: 10px 0; border-bottom: 1px solid var(--border); font-variant-numeric: tabular-nums; }
  li[data-sync-highlight="true"] { border-left: 3px solid var(--accent); padding-left: 8px; }
</style>
