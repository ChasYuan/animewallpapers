<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { accountSession } from './account-api';
  import { siteCapability } from './capabilities.svelte.ts';
  import { invoke, supportsDesktopAction } from './desktop';
  import type { LocalInteger, Site, AccountVerification, AccountVoteAvailability, SyncHistoryPage } from './contracts';
  import { nextIdentityCheck, identityError } from './account-check';
  import { accountSampleObservation } from './account-samples';
  import { accountVoteAvailability, accountVoteAvailabilityLabel, accountVoteReview, accountVoteReceipt, accountVoteError, accountVoteConfirmationError } from './account-vote';
  import { sameViewerAccount, viewerAccountStatus, viewerVoteInspection, viewerVoteRecovery, type ViewerAccountSession, type ViewerVote } from './viewer-account';
  import Icon from './Icon.svelte';
  import AccountVote from './AccountVote.svelte';
  import SyncHistory from './SyncHistory.svelte';
  import { text } from './text';

  let { site, postId, disabled = false, onaccountchange }: { site: Site; postId: number; disabled?: boolean; onaccountchange?: () => void } = $props();
  let busy = $state(false), error = $state(''), notice = $state('');
  let stopping = $state(false);
  let submitting = $state(false);
  let result = $state<AccountVerification | null>(null);
  let writeAvailability = $state<AccountVoteAvailability | null>(null);
  let writeSession = $state<ViewerAccountSession | null>(null), writeBusy = $state(false), historyBusy = $state(false);
  let historyOpen = $state(false), historyRevision = $state(0);
  let writeOpen = $state(false);
  const stars = [1, 2, 3] as const;
  let hoverVote = $state<number | null>(null);
  let historyOperation = $state<LocalInteger | null>(null), historyPost = $state<number | null>(null);
  const accountBusy = $derived(writeBusy || historyBusy);
  const controlledWrite = $derived(import.meta.env.VITE_ACCOUNT_WRITE === '1' && writeSession !== null);
  const reviewWrite = $derived(controlledWrite);
  const canWrite = $derived(siteCapability(site).accountWrite && writeSession !== null && (writeAvailability?.availability === 'ready' || controlledWrite && writeAvailability?.availability === 'controlledOnly'));
  const starInputAvailable = $derived(canWrite && !busy && !accountBusy && !disabled && !reviewWrite);
  const canReview = $derived(writeSession !== null && supportsDesktopAction('review_account_vote') && !supportsDesktopAction('confirm_account_vote'));
  const statusDetail = $derived(error || notice || (!siteCapability(site).accountRead ? text.accountSiteUnavailable : (
    result?.observation.score === null ? (result.observation.outcome === 'postUnavailable' ? text.viewerScorePostUnavailable : text.viewerScoreNoVote)
      : writeSession && !canWrite && !canReview ? availabilityMessage() : ''
  )));
  const syncLabel = $derived(busy ? (submitting ? text.accountVoteStopWaiting : text.stopList) : text.viewerScoreSync);
  const syncHint = $derived(busy ? (submitting ? text.accountVoteSubmitting : text.viewerScoreSyncing)
    : statusDetail || (controlledWrite || canReview ? text.viewerScoreRead : text.viewerScoreSyncHint));
  let scoreSection: HTMLElement;
  let revision = 0, pendingGeneration = 0, disposed = false;

  function availabilityMessage() {
    return writeAvailability?.availability === 'readbackRequired'
      ? text.viewerScoreSyncUnresolved
      : accountVoteAvailabilityLabel(writeAvailability);
  }

  function voteError(cause: unknown, sending: boolean) {
    const message = sending ? accountVoteConfirmationError(cause) : accountVoteError(cause);
    if (message === text.accountVoteUnresolved || message === text.accountVoteConfirmationUnknown || message === text.syncBaseChanged) {
      return text.viewerScoreSyncUnresolved;
    }
    return message;
  }

  onMount(() => { void read(); });
  async function read(sync = false) {
    if (busy || accountBusy || disabled || !siteCapability(site).accountRead) return;
    const current = ++revision, previous = writeSession;
    const mayRetry = sync && !reviewWrite && !canReview && import.meta.env.VITE_ACCOUNT_WRITE !== '1'
      && siteCapability(site).accountWrite && supportsDesktopAction('confirm_account_vote')
      && supportsDesktopAction('get_account_sync_history') && supportsDesktopAction('inspect_account_sync');
    busy = true; stopping = false; submitting = false; error = ''; notice = ''; writeAvailability = null; writeSession = null; historyOpen = false; writeOpen = false;
    try {
      const status = viewerAccountStatus(await accountSession.status(site), site);
      if (disposed || current !== revision) return;
      if (!status) { result = null; error = text.viewerScoreUnavailable; return; }
      if (status.kind !== 'connected') { result = null; notice = status.kind === 'busy' ? text.accountBusy : text.viewerScoreLogin; return; }
      const session = status.session;
      let observation: AccountVerification | null = null;
      let retry: { target: ViewerVote; base: ViewerVote } | null = null;
      if (mayRetry && (!previous || sameViewerAccount(previous, session))) {
        const pending = await pendingVote(session);
        if (disposed || current !== revision) return;
        if (pending === undefined) notice = text.viewerScoreSyncUnresolved;
        if (pending) {
          const generation = nextIdentityCheck();
          pendingGeneration = generation;
          const inspected = await invoke<unknown>('inspect_account_sync', {
            query: { site, sessionGeneration: session.generation, operationId: pending.operationId }, generation,
          });
          if (disposed || current !== revision) return;
          onaccountchange?.();
          const inspectedVote = viewerVoteInspection(inspected, session.generation, pending);
          ({ observation, retry } = inspectedVote);
          if (inspectedVote.outcome === 'conflict') {
            notice = text.viewerScoreSyncConflict;
          } else if (!retry && inspectedVote.outcome !== 'confirmed') {
            notice = text.viewerScoreSyncUnresolved;
          }
        }
      }
      if (!observation) {
        const generation = nextIdentityCheck();
        pendingGeneration = generation;
        const value = await invoke<unknown>('probe_account_post', { query: { site, sessionGeneration: session.generation, postId }, generation });
        if (disposed || current !== revision) return;
        observation = accountSampleObservation(value, session.generation, postId);
      }
      let availability: AccountVoteAvailability | null = null;
      try {
        if (supportsDesktopAction('get_account_vote_availability')) availability = accountVoteAvailability(await invoke<unknown>('get_account_vote_availability', {
          query: { site, sessionGeneration: session.generation, postId },
        }), session.generation, postId);
      } catch { /* 能力读取失败不把已读到的评分当成可修改许可。 */ }
      if (disposed || current !== revision) return;
      const after = viewerAccountStatus(await accountSession.status(site), site);
      if (disposed || current !== revision) return;
      if (!observation || !after || after.kind !== 'connected' || !sameViewerAccount(session, after.session)) {
        result = null; error = text.viewerScoreChanged; return;
      }
      result = observation; writeAvailability = availability; writeSession = session;
      if (retry && !disabled) {
        if (availability?.availability === 'ready' && observation.observation.score === retry.base) {
          await submitVote(retry.target, session, current, retry.base);
        } else {
          notice = text.viewerScoreSyncUnresolved;
        }
      }
    } catch (cause) {
      if (!disposed && current === revision) {
        result = null;
        error = identityError(cause);
      }
    } finally {
      if (!disposed && current === revision) { pendingGeneration = 0; busy = false; submitting = false; }
    }
  }

  async function pendingVote(session: ViewerAccountSession) {
    try {
      const history = await invoke<SyncHistoryPage>('get_account_sync_history', {
        query: { site, sessionGeneration: session.generation, after: null, confirmedOnly: false, unresolvedOnly: true, postId },
      });
      return viewerVoteRecovery(history, session.generation, postId);
    } catch {
      // 无法识别唯一活动记录时仍可只读刷新。
      return undefined;
    }
  }

  export async function rate(target: ViewerVote) {
    if (!canWrite || !writeSession || busy || accountBusy || disabled || reviewWrite || result?.observation.score === target) return;
    const current = ++revision;
    busy = true; stopping = false; submitting = false; error = ''; notice = '';
    try {
      await submitVote(target, writeSession, current);
    } finally {
      if (!disposed && current === revision) { pendingGeneration = 0; busy = false; submitting = false; }
    }
  }

  async function submitVote(target: ViewerVote, session: ViewerAccountSession, current: number, expectedBase?: ViewerVote) {
    const availability = writeAvailability, reviewGeneration = nextIdentityCheck();
    let reviewId = 0, sending = false;
    pendingGeneration = reviewGeneration;
    try {
      const value = await invoke<unknown>('review_account_vote', {
        query: { site, sessionGeneration: session.generation, postId, targetVote: target }, generation: reviewGeneration,
      });
      if (disposed || current !== revision) return;
      const review = accountVoteReview(value, session.generation, reviewGeneration, postId, target);
      if (!review) { error = text.viewerScoreSyncUnresolved; return; }
      reviewId = review.reviewId;
      if (disabled) return;
      if (expectedBase !== undefined && review.baseVote !== expectedBase) {
        result = null; error = text.viewerScoreSyncConflict; return;
      }
      pendingGeneration = nextIdentityCheck(); sending = true; submitting = true;
      writeAvailability = { sessionGeneration: session.generation, postId, availability: 'readbackRequired' };
      // 可能已经入队；即使回执丢失，账号页也须重读本地记录。
      onaccountchange?.();
      const valueReceipt = await invoke<unknown>('confirm_account_vote', {
        query: { site, sessionGeneration: session.generation, reviewId, confirmedPostId: postId }, generation: pendingGeneration,
      });
      if (disposed || current !== revision) return;
      const receipt = accountVoteReceipt(valueReceipt, session.generation, postId);
      if (receipt?.outcome !== 'confirmed') {
        result = null; notice = receipt?.outcome === 'conflict' ? text.viewerScoreSyncConflict : text.viewerScoreSyncUnresolved;
        return;
      }
      // confirmed 已包含持久化及源站读回。
      const after = viewerAccountStatus(await accountSession.status(site), site);
      if (disposed || current !== revision) return;
      if (!after || after.kind !== 'connected' || !sameViewerAccount(session, after.session)) {
        result = null; writeSession = null; writeAvailability = null; error = text.viewerScoreChanged; return;
      }
      result = { sessionGeneration: session.generation, postId, observation: {
        score: target, outcome: target === 3 ? 'highestScoreConfirmed' : target === 0 ? 'unvotedConfirmed' : 'lowerScoreObserved',
      } };
      writeAvailability = availability;
    } catch (cause) {
      if (!disposed && current === revision) {
        if (sending) result = null;
        error = voteError(cause, sending);
      }
    } finally {
      if (reviewId) void invoke('cancel_account_vote_review', { query: { site, sessionGeneration: session.generation, reviewId } }).catch(() => {});
    }
  }

  async function cancel() {
    if (!busy || stopping) return;
    stopping = true;
    const generation = pendingGeneration, current = ++revision;
    pendingGeneration = 0; result = null; error = ''; notice = submitting ? text.viewerScoreSyncUnresolved : text.viewerScoreStopped;
    if (generation) {
      try { await accountSession.cancel(site, generation); }
      catch { if (!disposed && current === revision) error = text.viewerScoreCancelUnknown; }
    }
    if (!disposed && current === revision) { busy = false; submitting = false; }
  }

  async function refreshWriteSession() {
    const session = writeSession, current = revision;
    if (!session) return;
    onaccountchange?.();
    // 写回／审阅后先撤下旧评分；再次显示由用户明确只读重取。
    result = null; notice = text.viewerScoreReread;
    let after;
    try { after = viewerAccountStatus(await accountSession.status(site), site); }
    catch { after = null; }
    if (disposed || current !== revision) return;
    if (!after || after.kind !== 'connected' || !sameViewerAccount(session, after.session)) {
      writeSession = null; writeAvailability = null; historyOpen = false; notice = ''; error = text.viewerScoreChanged;
      return;
    }
    let availability: AccountVoteAvailability | null = null;
    try {
      availability = accountVoteAvailability(await invoke<unknown>('get_account_vote_availability', {
        query: {site, sessionGeneration: session.generation, postId},
      }), session.generation, postId);
    } catch { /* 本地能力失败仍保持不可写；不自动重复源站请求。 */ }
    if (!disposed && current === revision) writeAvailability = availability;
  }
  function openWriteHistory(operationId: LocalInteger | null, selectedPost: number) {
    if (selectedPost !== postId || !writeSession || accountBusy || busy || disabled) return;
    historyOperation = operationId; historyPost = selectedPost; ++historyRevision; historyOpen = true;
  }
  async function openWriteReview() {
    if ((!canWrite && !canReview) || busy || accountBusy || disabled) return;
    const current = revision, origin = document.activeElement;
    writeOpen = true;
    await tick();
    if (disposed || current !== revision || !writeOpen || (!canWrite && !canReview) || document.activeElement !== origin) return;
    const target = scoreSection.querySelector<HTMLSelectElement>('[data-setting="vote-target"]');
    target?.focus({ preventScroll: true });
    target?.scrollIntoView({ block: 'center' });
  }
  async function closeWriteHistory() {
    const origin = document.activeElement, current = revision;
    historyOpen = false;
    await tick();
    if (disposed || current !== revision || historyOpen || (document.activeElement !== origin && document.activeElement !== document.body)) return;
    scoreSection.querySelector<HTMLButtonElement>('[data-action="open-vote-sync-history"]')?.focus();
  }
  onDestroy(() => {
    disposed = true; ++revision;
    if (pendingGeneration) void accountSession.cancel(site, pendingGeneration).catch(() => {});
  });
</script>

<section bind:this={scoreSection} class="viewer-account-score" data-viewer-account-score>
  <div class="star-rating" role="group" aria-label={text.accountMyVote}>
    <span class="score-label">{text.accountMyVote}</span>
    <div class="stars" class:previewing={starInputAvailable && hoverVote !== null} title={statusDetail || text.starHint}>
      {#each stars as star}
        <button class:filled={((starInputAvailable ? hoverVote : null) ?? result?.observation.score ?? 0) >= star} aria-label={`${star} ${text.starUnit}${star === 3 ? text.starFavorite : ''}`} aria-pressed={result?.observation.score === star}
          onpointerenter={() => { if (starInputAvailable) hoverVote = star; }} onpointerleave={() => { hoverVote = null; }} onfocus={() => { hoverVote = star; }} onblur={() => { hoverVote = null; }}
          disabled={!starInputAvailable} onclick={() => { hoverVote = null; void rate(star); }}><Icon name="star" size={18} /></button>
      {/each}
    </div>
    <div class="score-actions">
      <button class="rating-sync" data-ui-status={busy ? 'busy' : undefined} data-action={busy ? 'cancel-viewer-account-score' : 'read-viewer-account-score'}
        aria-label={syncLabel} aria-describedby="viewer-score-status" title={syncHint}
        disabled={busy ? stopping : accountBusy || disabled || !siteCapability(site).accountRead} onclick={() => busy ? cancel() : read(true)}>
        <Icon name="refresh" size={18} />
      </button>
      <button class="rating-clear" aria-label={text.viewerScoreClear} title={text.viewerScoreClear}
        disabled={!canWrite || busy || accountBusy || disabled || reviewWrite || result?.observation.score === 0} onclick={() => rate(0)}><Icon name="close" size={18} /></button>
    </div>
    <span id="viewer-score-status" class:visually-hidden={!error && notice !== text.viewerScoreSyncUnresolved && notice !== text.viewerScoreSyncConflict}
      class="score-status" role="status">{busy || statusDetail ? syncHint : ''}</span>
  </div>
  {#if ((reviewWrite && canWrite) || canReview) && writeSession}
    <button data-action="open-viewer-vote-review" disabled={busy || accountBusy || disabled} onclick={openWriteReview}>{text.viewerScoreOpenReview}</button>
    <p class="notice">{text.viewerScoreReviewStep}</p>
  {/if}
  {#if ((reviewWrite && canWrite) || canReview) && writeSession}
    <div data-viewer-account-write>
      {#key `${site}:${writeSession.generation}:${writeSession.userId}:${postId}`}
        <AccountVote {site} sessionGeneration={writeSession.generation} selectedPostId={postId} bind:expanded={writeOpen} accountPending={busy || historyBusy || disabled}
          onactivity={(active) => { writeBusy = active; }} onrefresh={refreshWriteSession} onhistory={openWriteHistory} />
      {/key}
    </div>
  {/if}
  {#if historyOpen && writeSession}
    {#key `${writeSession.generation}:${historyRevision}`}
      <SyncHistory {site} sessionGeneration={writeSession.generation} initialOperationId={historyOperation} initialPostId={historyPost}
        filterPostId={postId}
        initialUnresolvedOnly={historyOperation === null} accountPending={busy || writeBusy || disabled}
        onactivity={(active) => { historyBusy = active; }} onrefresh={refreshWriteSession} onclose={closeWriteHistory} />
    {/key}
  {/if}
</section>

<style>
  .viewer-account-score { padding: 8px 12px; border-bottom: 1px solid var(--border); font-size: 12px; }
  .star-rating { display: flex; align-items: center; justify-content: space-between; gap: 8px; flex-wrap: wrap; }
  .stars, .score-actions { display: inline-flex; align-items: center; }
  .stars { gap: 8px; padding: 4px; }
  .score-actions { gap: 8px; }
  .stars button, .score-actions button {
    display: grid; place-items: center; width: 34px; height: 34px; min-height: 0; padding: 0;
    border: 1px solid var(--rim-light); border-radius: 50%; color: var(--muted); background-color: var(--surface);
  }
  .stars button :global(svg) { transition: transform var(--motion-fast) var(--ease-out), fill var(--motion-fast) var(--ease-out); }
  .stars button:not(:disabled):hover :global(svg) { transform: scale(1.14); }
  .stars button:not(:disabled):active :global(svg) { transform: scale(.9); }
  .stars button.filled { color: var(--accent); }
  .stars button.filled :global(svg) { fill: currentColor; }
  .stars.previewing button.filled :global(svg) { fill: color-mix(in srgb, currentColor 30%, transparent); }
  .stars button[aria-pressed="true"] { --control-shadow: var(--inset); border-color: transparent; background-color: var(--selected); }
  .score-actions .rating-sync { color: var(--accent); }
  @media (prefers-reduced-motion: no-preference) {
    .score-actions .rating-sync[data-ui-status="busy"] :global(svg) { animation: score-sync-spin 1.1s linear infinite; }
  }
  @keyframes score-sync-spin { to { transform: rotate(360deg); } }
  .score-status:not(.visually-hidden) { flex-basis: 100%; color: var(--error); overflow-wrap: anywhere; }
  @media (forced-colors: active) {
    .stars button, .score-actions button { border-color: ButtonBorder; }
    .stars button[aria-pressed="true"] { border-color: Highlight; }
  }
</style>
