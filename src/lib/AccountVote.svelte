<script lang="ts">
  import StatusTone from './StatusTone.svelte';
  import { onMount, onDestroy } from 'svelte';
  import { accountSession } from './account-api';
  import { invoke, supportsDesktopAction } from './desktop';
  import type { LocalInteger, Site, AccountVoteReview, AccountVoteScope } from './contracts';
  import { accountSampleId } from './account-samples';
  import { accountVoteScope, accountVoteReview, accountVoteReceipt, accountVoteError, accountVoteConfirmationError } from './account-vote';
  import { nextIdentityCheck } from './account-check';
  import { syncInspectionLabel } from './sync-history';
  import { guardFormComposition } from './form-composition';
  import { revealPanelPage } from './panel-page';
  import { text } from './text';
  let { site, sessionGeneration, accountPending, selectedPostId = null, expanded = $bindable(false), onactivity, onrefresh, onhistory }: {
    site: Site; sessionGeneration: number; accountPending: boolean;
    selectedPostId?: number | null;
    expanded?: boolean;
    onactivity: (active: boolean) => void; onrefresh: () => Promise<void>; onhistory: (operationId: LocalInteger | null, postId: number) => void;
  } = $props();
  const controlled = import.meta.env.VITE_ACCOUNT_WRITE === '1';
  const readOnly = !supportsDesktopAction('confirm_account_vote');
  let postInput = $state(''), targetVote = $state<0 | 1 | 2 | 3>(3), confirmedPost = $state('');
  let scope = $state<AccountVoteScope | null>(null), scopeLoading = $state(true), scopeError = $state('');
  let review = $state<AccountVoteReview | null>(null), busy = $state(false);
  let submitting = $state(false), stopping = $state(false);
  let error = $state(''), message = $state(''), unconfirmed = $state(false);
  let operationId = $state<LocalInteger | null>(null);
  let pendingGeneration = $state(0), reviewGeneration = 0, revision = 0, disposed = false;
  let section: HTMLDetailsElement;
  async function revealResult(origin: Element | null, current: number) {
    const dialog = section.closest<HTMLDialogElement>('dialog');
    if (!dialog) return;
    const selector = error ? '[data-status="account-vote-error"]'
      : review ? readOnly ? '[data-status="account-vote-readonly"]' : '[data-vote-confirmation]'
      : unconfirmed ? '[data-status="account-vote-unconfirmed"]'
      : message ? '[data-status="account-vote-result"]'
      : '[data-action="review-account-vote"]';
    await revealPanelPage(dialog, `.account-vote ${selector}`, '[data-setting="vote-confirm-id"]', origin,
      () => !disposed && current === revision);
  }
  async function loadScope() {
    scopeLoading = true; scopeError = '';
    try {
      const result = accountVoteScope(await invoke<unknown>('get_account_vote_scope', { postId: selectedPostId }), selectedPostId);
      if (!disposed) {
        scope = result;
        if (result) {
          postInput = String(result.postId);
          if (!result.targets.includes(targetVote)) targetVote = result.targets.includes(1) ? 1 : 0;
        }
        else scopeError = text.accountVoteScopeUnavailable;
      }
    } catch { if (!disposed) { scope = null; scopeError = text.accountVoteScopeUnavailable; } }
    finally { if (!disposed) scopeLoading = false; }
  }
  onMount(() => { void loadScope(); });
  function discard() {
    const id = review?.reviewId ?? reviewGeneration;
    review = null; reviewGeneration = 0; confirmedPost = '';
    if (id) void invoke('cancel_account_vote_review', { query: { site, sessionGeneration, reviewId: id } }).catch(() => {});
  }
  function edit() { discard(); error = ''; message = ''; }
  async function prepare(event: SubmitEvent) {
    event.preventDefault(); if (busy || accountPending || !scope || scopeLoading) return;
    submitting = false; stopping = false;
    const origin = document.activeElement;
    const postId = accountSampleId(postInput); discard(); error = ''; message = ''; unconfirmed = false; operationId = null;
    if (postId === null) { error = text.accountSampleInvalid; return; }
    if (postId !== scope.postId || (selectedPostId !== null && postId !== selectedPostId) || !scope.targets.includes(targetVote)) { error = text.accountVoteScope; return; }
    const current = ++revision, generation = nextIdentityCheck();
    pendingGeneration = generation; reviewGeneration = generation; busy = true; onactivity(true);
    try {
      const result = await invoke<unknown>('review_account_vote', { query: { site, sessionGeneration, postId, targetVote }, generation });
      if (!disposed && current === revision) {
        review = accountVoteReview(result, sessionGeneration, generation, postId, targetVote);
        if (!review) {
          error = typeof result === 'object' && result !== null && 'baseVote' in result && (result.baseVote === 1 || result.baseVote === 2)
            ? text.accountVoteBaseScope : text.accountVoteReceiptInvalid;
          discard();
        }
      }
    } catch (cause) { if (!disposed && current === revision) { error = accountVoteError(cause); discard(); } }
    finally {
      if (!disposed && current === revision) {
        pendingGeneration = 0;
        try { await onrefresh(); } finally { if (!disposed && current === revision) { busy = false; onactivity(false); await revealResult(origin, current); } }
      }
    }
  }
  async function confirm(event: SubmitEvent) {
    event.preventDefault(); const selected = review;
    if (readOnly || !selected || busy || accountPending || accountSampleId(confirmedPost) !== selected.postId
      || (selectedPostId !== null && selected.postId !== selectedPostId)) return;
    const origin = document.activeElement;
    const current = ++revision, generation = nextIdentityCheck();
    submitting = true; stopping = false;
    review = null; reviewGeneration = 0; confirmedPost = ''; error = ''; message = ''; unconfirmed = true;
    pendingGeneration = generation; busy = true; onactivity(true);
    try {
      const result = await invoke<unknown>('confirm_account_vote', { query: { site, sessionGeneration, reviewId: selected.reviewId, confirmedPostId: selected.postId }, generation });
      if (!disposed && current === revision) {
        const receipt = accountVoteReceipt(result, sessionGeneration, selected.postId);
        if (!receipt) error = text.accountVoteReceiptInvalid;
        else { operationId = receipt.operationId; message = `#${selected.postId} · ${syncInspectionLabel(receipt.outcome)}`; unconfirmed = receipt.outcome === 'unknown'; }
      }
    } catch (cause) {
      if (!disposed && current === revision) {
        error = accountVoteConfirmationError(cause);
        // 此错误只来自入队前的基准保护，本次没有发送；旧记录仍须只读核验。
        if (typeof cause === 'object' && cause !== null && 'code' in cause && cause.code === 'sync_base_changed') unconfirmed = false;
      }
    }
    finally {
      if (!disposed && current === revision) {
        pendingGeneration = 0;
        try { await onrefresh(); } finally { if (!disposed && current === revision) { busy = false; onactivity(false); await revealResult(origin, current); } }
      }
    }
  }
  async function cancel() {
    const origin = document.activeElement;
    const generation = pendingGeneration;
    if (!generation) { discard(); return; }
    stopping = true;
    const current = ++revision; pendingGeneration = 0; discard(); busy = true;
    try { await accountSession.cancel(site, generation); }
    catch { if (!disposed && current === revision) { error = submitting ? text.accountVoteCancelUnknown : text.accountVoteReviewCancelUnknown; unconfirmed = submitting; } }
    finally {
      if (!disposed && current === revision) {
        try { await onrefresh(); } finally { if (!disposed && current === revision) { busy = false; onactivity(false); await revealResult(origin, current); } }
      }
    }
  }
  onDestroy(() => { disposed = true; ++revision; discard(); if (pendingGeneration) void accountSession.cancel(site, pendingGeneration).catch(() => {}); onactivity(false); });
</script>

<details bind:this={section} bind:open={expanded} class="account-vote" data-account-vote>
  <summary>{readOnly ? text.accountVoteReadOnlyTitle : controlled ? text.accountVoteTitle : text.accountVoteProductTitle}</summary>
  <p class="notice">{readOnly ? text.accountVoteReadOnlyHint : controlled ? text.accountVoteHint : text.accountVoteProductHint}</p>
  {#if scopeLoading}<p role="status"><StatusTone label={text.loading} /></p>{/if}
  {#if scopeError}<p role="alert" class="error" data-status="account-vote-scope-error">{scopeError}</p><button type="button" data-action="retry-account-vote-scope" onclick={loadScope} disabled={scopeLoading}>{text.accountVoteRetryScope}</button>{/if}
  <form use:guardFormComposition onsubmit={prepare}>
    <label>{controlled ? text.accountVoteScopedId : text.accountVoteCurrentId}<input data-setting="vote-post-id" bind:value={postInput} readonly inputmode="numeric" maxlength="33" disabled={busy || accountPending || !scope} oninput={edit} /></label>
    <label>{text.syncTargetVote}<select data-setting="vote-target" bind:value={targetVote} disabled={busy || accountPending || !scope} onchange={edit}>{#if scope?.targets.includes(3)}<option value={3}>{text.accountVoteThree}</option>{/if}{#if scope?.targets.includes(1)}<option value={1}>1 {text.starUnit}</option>{/if}{#if scope?.targets.includes(2)}<option value={2}>2 {text.starUnit}</option>{/if}<option value={0}>{text.accountVoteZero}</option></select></label>
    <button data-action="review-account-vote" disabled={busy || accountPending || !scope || scopeLoading}>{text.accountVoteReview}</button>
  </form>
  {#if review}
    <p data-status="account-vote-review">{review.username} · #{review.postId} · {text.syncBaseVote} {review.baseVote} → {text.syncTargetVote} {review.targetVote}</p>
    {#if readOnly}
      <p tabindex="-1" class="notice" data-status="account-vote-readonly">{text.accountVoteReadOnlyResult}</p>
      <button type="button" data-action="discard-account-vote" disabled={busy} onclick={discard}>{text.cancel}</button>
    {:else}
    <p class="notice">{controlled ? text.accountVoteConfirmHint : text.accountVoteProductConfirmHint}</p>
    <form data-vote-confirmation use:guardFormComposition onsubmit={confirm}>
      <label>{text.accountVoteTypeId}<input data-setting="vote-confirm-id" bind:value={confirmedPost} inputmode="numeric" maxlength="33" disabled={busy || accountPending} /></label>
      <div class="actions"><button data-action="confirm-account-vote" disabled={busy || accountPending || accountSampleId(confirmedPost) !== review.postId}>{text.accountVoteConfirm}</button><button type="button" data-action="discard-account-vote" disabled={busy} onclick={discard}>{text.cancel}</button></div>
    </form>
    {/if}
  {/if}
  {#if busy}<p role="status" data-status="account-vote-pending"><StatusTone label={submitting ? stopping ? text.accountVoteStopping : text.accountVoteSubmitting : stopping ? text.accountVoteStoppingRead : text.accountVoteReviewing} /></p><button data-action="cancel-account-vote" disabled={stopping} onclick={cancel}>{submitting ? text.accountVoteStopWaiting : text.stopList}</button>{/if}
  {#if error}<p role="alert" tabindex="-1" class="error" data-status="account-vote-error">{error}</p>{/if}
  {#if message}<p role="status" tabindex="-1" data-status="account-vote-result"><StatusTone showLabel kind="info" label={message} /></p>{/if}
  {#if unconfirmed}<p tabindex="-1" class="notice" data-status="account-vote-unconfirmed">{text.accountVoteUnresolved}</p>{/if}
  {#if unconfirmed || message}<button type="button" data-action="open-vote-sync-history" disabled={busy || accountPending || !scope} onclick={() => { if (scope) onhistory(operationId, scope.postId); }}>{text.accountVoteOpenHistory}</button>{/if}
</details>

<style>
  .account-vote { border: 1px solid transparent; border-radius: var(--radius); padding: 12px; margin: 12px 0; background: var(--surface);  box-shadow: var(--inset); }
  summary { cursor: pointer; font-size: 13px; }
  form, label { display: flex; flex-direction: column; gap: 6px; }
  form { margin: 12px 0; }
  .actions { display: flex; flex-wrap: wrap; gap: 8px; }
  input, select { width: 100%; box-sizing: border-box; }
</style>
