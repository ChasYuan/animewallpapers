<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { accountSession } from './account-api';
  import { siteCapability } from './capabilities.svelte.ts';
  import { invoke, supportsDesktopAction } from './desktop';
  import type { LocalInteger, Site, AccountVerification, AccountVoteAvailability } from './contracts';
  import { nextIdentityCheck, identityError } from './account-check';
  import { accountSampleObservation } from './account-samples';
  import { accountVoteAvailability, accountVoteAvailabilityLabel, accountVoteReview, accountVoteReceipt, accountVoteError, accountVoteConfirmationError } from './account-vote';
  import { sameViewerAccount, viewerAccountStatus, type ViewerAccountSession } from './viewer-account';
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
  let hoverVote = $state<number | null>(null);
  let historyOperation = $state<LocalInteger | null>(null), historyPost = $state<number | null>(null);
  const accountBusy = $derived(writeBusy || historyBusy);
  const controlledWrite = $derived(import.meta.env.VITE_ACCOUNT_WRITE === '1' && writeSession !== null);
  const reviewWrite = $derived(controlledWrite);
  const canWrite = $derived(siteCapability(site).accountWrite && writeSession !== null && (writeAvailability?.availability === 'ready' || controlledWrite && writeAvailability?.availability === 'controlledOnly'));
  const canReview = $derived(writeSession !== null && supportsDesktopAction('review_account_vote') && !supportsDesktopAction('confirm_account_vote'));
  let feedback = $state<HTMLElement>();
  let scoreSection: HTMLElement;
  let revision = 0, pendingGeneration = 0, disposed = false;

  async function focusFeedback(origin: Element | null, current: number) {
    await tick();
    if (disposed || current !== revision || !feedback?.isConnected) return;
    if (document.activeElement !== origin && document.activeElement !== document.body) return;
    feedback.focus({ preventScroll: true });
    feedback.scrollIntoView({ block: 'nearest' });
  }
  onMount(() => { void read(false); });
  async function read(focus = true) {
    if (busy || accountBusy || disabled || !siteCapability(site).accountRead) return;
    const current = ++revision, origin = document.activeElement;
    busy = true; stopping = false; submitting = false; error = ''; notice = ''; result = null; writeAvailability = null; writeSession = null; historyOpen = false; writeOpen = false;
    try {
      const status = viewerAccountStatus(await accountSession.status(site), site);
      if (disposed || current !== revision) return;
      if (!status) { error = text.viewerScoreUnavailable; return; }
      if (status.kind !== 'connected') { notice = status.kind === 'busy' ? text.accountBusy : text.viewerScoreLogin; return; }
      const session = status.session, generation = nextIdentityCheck();
      pendingGeneration = generation;
      const value = await invoke<unknown>('probe_account_post', { query: { site, sessionGeneration: session.generation, postId }, generation });
      if (disposed || current !== revision) return;
      const observation = accountSampleObservation(value, session.generation, postId);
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
        error = text.viewerScoreChanged; return;
      }
      result = observation; writeAvailability = availability; writeSession = session;
    } catch (cause) { if (!disposed && current === revision) error = identityError(cause); }
    finally {
      if (!disposed && current === revision) {
        pendingGeneration = 0; busy = false;
        if (focus) await focusFeedback(origin, current);
      }
    }
  }
  export async function rate(target: 0 | 1 | 2 | 3) {
    if (!canWrite || !writeSession || busy || accountBusy || disabled || reviewWrite) return;
    if (result?.observation.score === target) return;
    const session = writeSession, availability = writeAvailability, current = ++revision;
    const reviewGeneration = nextIdentityCheck();
    let reviewId = 0, sending = false;
    busy = true; stopping = false; submitting = false; error = ''; notice = ''; pendingGeneration = reviewGeneration;
    try {
      const value = await invoke<unknown>('review_account_vote', {
        query: { site, sessionGeneration: session.generation, postId, targetVote: target }, generation: reviewGeneration,
      });
      if (disposed || current !== revision) return;
      const review = accountVoteReview(value, session.generation, reviewGeneration, postId, target);
      if (!review) { error = text.accountVoteReceiptInvalid; return; }
      reviewId = review.reviewId;
      pendingGeneration = nextIdentityCheck(); sending = true; submitting = true;
      // 确认一旦开始就可能已持久化／发送；未知回执期间只开放只读恢复。
      writeAvailability = {sessionGeneration: session.generation, postId, availability: 'readbackRequired'};
      // 确认阶段可能已入队；即使回执丢失或随后关闭，账号页也须重读本地记录。
      onaccountchange?.();
      const valueReceipt = await invoke<unknown>('confirm_account_vote', {
        query: { site, sessionGeneration: session.generation, reviewId, confirmedPostId: postId }, generation: pendingGeneration,
      });
      if (disposed || current !== revision) return;
      const receipt = accountVoteReceipt(valueReceipt, session.generation, postId);
      if (!receipt) { result = null; error = text.accountVoteConfirmationUnknown; return; }
      historyOperation = receipt.operationId; historyPost = postId;
      if (receipt.outcome !== 'confirmed') {
        result = null; notice = text.accountVoteUnresolved;
      } else {
        // confirmed 已包含持久化及源站读回；这里只复核会话，避免再次整套网络核验。
        const after = viewerAccountStatus(await accountSession.status(site), site);
        if (disposed || current !== revision) return;
        if (!after || after.kind !== 'connected' || !sameViewerAccount(session, after.session)) {
          result = null; writeSession = null; writeAvailability = null; notice = ''; error = text.viewerScoreChanged; return;
        }
        result = { sessionGeneration: session.generation, postId, observation: {
          score: target, outcome: target === 3 ? 'highestScoreConfirmed' : target === 0 ? 'unvotedConfirmed' : 'lowerScoreObserved',
        } };
        writeAvailability = availability;

      }
    } catch (cause) {
      if (!disposed && current === revision) {
        if (sending) result = null;
        error = sending ? accountVoteConfirmationError(cause) : accountVoteError(cause);
      }
    } finally {
      if (reviewId) void invoke('cancel_account_vote_review', { query: { site, sessionGeneration: session.generation, reviewId } }).catch(() => {});
      if (!disposed && current === revision) { pendingGeneration = 0; busy = false; submitting = false; }
    }
  }
  async function cancel() {
    if (!busy || stopping) return;
    stopping = true;
    const generation = pendingGeneration, current = ++revision, origin = document.activeElement;
    pendingGeneration = 0; result = null; error = ''; notice = submitting ? text.accountVoteUnresolved : text.viewerScoreStopped;
    if (generation) {
      try { await accountSession.cancel(site, generation); }
      catch { if (!disposed && current === revision) error = text.viewerScoreCancelUnknown; }
    }
    if (!disposed && current === revision) { busy = false; await focusFeedback(origin, current); }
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
    scoreSection.querySelector<HTMLButtonElement>('[data-action="open-vote-sync-history"], [data-action="open-viewer-sync-history"]')?.focus();
  }
  onDestroy(() => {
    disposed = true; ++revision;
    if (pendingGeneration) void accountSession.cancel(site, pendingGeneration).catch(() => {});
  });
</script>

<section bind:this={scoreSection} class="viewer-account-score" data-viewer-account-score>
  <div class="star-rating" role="group" aria-label={text.accountMyVote} aria-busy={busy}>
    <strong>{controlledWrite ? text.viewerScoreWriteTitle : text.viewerScoreProductTitle}</strong>
    <div class="stars" title={text.starHint}>
      {#each [1, 2, 3] as star}
        <button class:filled={((busy ? null : hoverVote) ?? result?.observation.score ?? 0) >= star} aria-label={`${star} ${text.starUnit}${star === 3 ? text.starFavorite : ''}`} aria-pressed={(result?.observation.score ?? 0) >= star}
          onpointerenter={() => { hoverVote = star; }} onpointerleave={() => { hoverVote = null; }} onfocus={() => { hoverVote = star; }} onblur={() => { hoverVote = null; }}
          disabled={!canWrite || busy || accountBusy || disabled || reviewWrite} onclick={() => { hoverVote = null; void rate(star === 1 ? 1 : star === 2 ? 2 : 3); }}>★</button>
      {/each}
    </div>
    <button class="rating-refresh" data-action={busy ? 'cancel-viewer-account-score' : 'read-viewer-account-score'}
      aria-label={busy ? text.stopList : text.viewerScoreRead} title={busy ? text.stopList : text.viewerScoreRead}
      disabled={busy ? stopping : accountBusy || disabled || !siteCapability(site).accountRead} onclick={() => busy ? cancel() : read()}>{busy ? '■' : '↻'}</button>
    <button class="clear-rating" disabled={!canWrite || busy || accountBusy || disabled || reviewWrite} onclick={() => rate(0)}>{text.starClear}</button>
  </div>

  {#if !siteCapability(site).accountRead}<p class="notice">{text.accountSiteUnavailable}</p>{/if}
  {#if error || notice || result?.observation.score === null}
    <div bind:this={feedback} tabindex="-1" class="score-feedback" data-status="viewer-account-feedback">
      {#if error}<p class="error" role="alert" data-status="viewer-account-error">{error}</p>{/if}
      {#if notice}<p role="status" data-status="viewer-account-notice">{notice}</p>{/if}
      {#if result?.observation.score === null}<p class="notice" data-status="viewer-account-observation">{result.observation.outcome === 'noVoteEvidence' ? text.viewerScoreNoVote : result.observation.outcome === 'postUnavailable' ? text.viewerScorePostUnavailable : text.viewerScoreObserved}</p>{/if}
    </div>
  {/if}
  {#if !busy && writeSession && supportsDesktopAction('get_account_vote_availability') && writeAvailability?.availability !== 'ready'}<p class="notice" data-status="viewer-account-write-availability">{accountVoteAvailabilityLabel(writeAvailability)}</p>{/if}
  {#if ((reviewWrite && canWrite) || canReview) && writeSession}
    <button data-action="open-viewer-vote-review" disabled={busy || accountBusy || disabled} onclick={openWriteReview}>{text.viewerScoreOpenReview}</button>
    <p class="notice">{text.viewerScoreReviewStep}</p>
  {/if}
  {#if writeSession && !supportsDesktopAction('get_account_vote_availability')}
    <p class="notice">{text.desktopAccountMirrorScope}</p>
  {/if}
  {#if writeSession && supportsDesktopAction('get_account_sync_history')}
    <button data-action="open-viewer-sync-history" disabled={busy || accountBusy || disabled} onclick={() => openWriteHistory(null, postId)}>{text.viewerScoreHistory}</button>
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
  .viewer-account-score { padding: 10px 12px; border-bottom: 1px solid var(--border); font-size: 12px; }
  .star-rating { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; }
  .stars { display: inline-flex; }
  .stars button, .rating-refresh { box-sizing: border-box; width: 28px; height: 30px; padding: 0; }
  .stars button { font-size: 22px; line-height: 1; border: 0; background: transparent; color: var(--muted); }
  .stars button.filled { color: #c88416; }
  .rating-refresh, .clear-rating { font-size: inherit; }
  p { margin: 8px 0; overflow-wrap: anywhere; }
  .score-feedback:focus { outline: 2px solid var(--focus); outline-offset: 2px; }
</style>
