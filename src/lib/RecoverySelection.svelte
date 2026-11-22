<script lang="ts">
  import StatusTone from './StatusTone.svelte';
  import { onMount, onDestroy } from 'svelte';
  import { invoke } from './desktop';
  import type { RecoveryProfile, RecoverySelectionReview, RecoverySelectionStatus } from './contracts';
  import { validSelectionStatus, validSelectionReview, validSelectionToken, selectionError, confirmSelection } from './recovery-selection';
  import { text } from './text';
  import { revealPanelPage } from './panel-page';

  let { profiles, disabled=false }:{profiles:RecoveryProfile[];disabled?:boolean}=$props();
  let status=$state<RecoverySelectionStatus|null>(null), review=$state<RecoverySelectionReview|null>(null);
  let busy=$state(false), error=$state(''), message=$state('');
  let needsReadback=$state(false);
  let section = $state<HTMLElement>();
  let returnSelector = '[data-action="refresh-recovery-selection"]';
  let closed=false, revision=0;
  const label=(id:string|null)=>id??text.selectionOriginal;
  async function release(value:RecoverySelectionReview|null) {
    if(value&&validSelectionToken(value.token)) await invoke('cancel_recovery_selection',{token:value.token});
  }
  async function readStatus() {
    const value=await invoke<RecoverySelectionStatus>('get_recovery_selection');
    if(!validSelectionStatus(value))throw new Error('selection_contract');
    return value;
  }
  async function finishReview(current: number, origin: Element | null, selector: string) {
    if (closed || current !== revision) return;
    busy = false;
    const panel = section?.closest('dialog');
    if (panel) await revealPanelPage(panel, error ? '[data-status="selection-error"]' : selector,
      '[data-selection-instructions]', origin, () => !closed && current === revision);
  }
  async function load() {
    if(busy||closed)return;
    const current=++revision,recovering=needsReadback;busy=true;error='';message='';const old=review;review=null;
    // 读取成功前不把上次快照当作已确认的下次启动选择。
    needsReadback=true;
    if(status)status={...status,nextKnown:false,nextProfileId:null};
    try {await release(old);const value=await readStatus();if(!closed&&current===revision){status=value;if(recovering)message=text.selectionReadBack;needsReadback=false;}}
    catch(cause){if(!closed&&current===revision)error=selectionError(cause);}
    finally{if(!closed&&current===revision)busy=false;}
  }
  async function prepare(id:string|null,discardPending=false) {
    if(busy||disabled||closed||!status||needsReadback)return;
    const context=status, origin=document.activeElement;
    returnSelector = discardPending ? '[data-action="review-pending-selection"]'
      : id === null ? '[data-action="review-original-selection"]' : `[data-selection-profile="${CSS.escape(id)}"]`;
    const current=++revision;busy=true;error='';message='';const old=review;review=null;
    try {
      await release(old);
      const value=await invoke<RecoverySelectionReview>('review_recovery_selection',{profileId:id,discardPending});
      if(!validSelectionReview(value,id,discardPending,context)){void release(value).catch(()=>{});throw new Error('selection_contract');}
      if(closed||current!==revision){void release(value).catch(()=>{});return;}
      review=value;
    }catch(cause){if(!closed&&current===revision)error=selectionError(cause);}
    finally{await finishReview(current, origin, '[data-status="selection-review"]');}
  }
  async function confirm() {
    if(busy||disabled||closed||!review)return;
    const value=review,current=++revision,origin=document.activeElement;review=null;busy=true;error='';message='';
    needsReadback=true;
    if(status)status={...status,nextKnown:false,nextProfileId:null};
    try {
      const result=await confirmSelection(value,token=>invoke('confirm_recovery_selection',{token}),readStatus);
      if(closed||current!==revision)return;
      if(result.status){status=result.status;needsReadback=false;}
      message=result.message;error=result.error;
    }
    finally{await finishReview(current, origin, '[data-status="selection-result"]');}
  }
  async function cancel() {
    if(busy||closed)return;
    const value=review,current=++revision,origin=document.activeElement;review=null;busy=true;error='';
    try{await release(value);}catch(cause){if(!closed&&current===revision)error=selectionError(cause);}
    finally{await finishReview(current, origin, returnSelector);}
  }
  onMount(()=>{void load();});
  onDestroy(()=>{closed=true;++revision;const value=review;review=null;void release(value).catch(()=>{});});
</script>

{#if status?.supported !== false}
  <section bind:this={section} data-recovery-selection>
    <div class="selection-heading">
      <h3 title={text.selectionHint}>{text.selectionTitle}</h3>
      <button data-action="refresh-recovery-selection" disabled={busy||disabled} onclick={()=>{void load();}}>{text.refresh}</button>
    </div>
    {#if status}
    <p data-status="selection-current">{text.selectionCurrent}：{status.blocked?text.selectionBlocked:label(status.currentProfileId)}</p>
    <p data-status="selection-next">{text.selectionNext}：{status.nextKnown?label(status.nextProfileId):text.selectionUnknown}</p>
    {#if status.pending}<p class="notice">{text.selectionPending}</p><button data-action="review-pending-selection" disabled={busy||disabled||needsReadback} onclick={()=>{void prepare(null,true);}}>{text.selectionDiscard}</button>{/if}
    <div class="selection-targets">
      <button data-action="review-original-selection" disabled={busy||disabled||needsReadback||status.pending||(!status.blocked&&status.currentProfileId===null&&status.nextKnown&&status.nextProfileId===null)} onclick={()=>{void prepare(null);}}>{text.selectionReviewOriginal}</button>
      {#each profiles as profile(profile.id)}
        <div class="selection-target"><span>{profile.id}</span><button data-action="review-recovery-selection" data-selection-profile={profile.id} disabled={busy||disabled||needsReadback||status.pending||(!status.blocked&&status.currentProfileId===profile.id&&status.nextKnown&&status.nextProfileId===profile.id)} onclick={()=>{void prepare(profile.id);}}>{text.selectionReview}</button></div>
      {/each}
    </div>
    {#if review}<div class="selection-review" data-status="selection-review" data-review-kind={review.target.kind}>
      <p tabindex="-1" data-selection-instructions>{review.discardPending?text.selectionDiscardHint:text.selectionReviewHint}</p>
      {#if !review.discardPending}<p>{text.selectionNext}：{label(review.profileId)}</p>{/if}
      {#if review.target.kind==='existing'}
        <p class="notice">{text.selectionSummaryHint}</p>
        <dl data-status="selection-summary">
          <dt>{text.localFavorite}</dt><dd data-selection-count="localFavorites">{review.target.summary.localFavorites}</dd>
          <dt>{text.searchHistory}</dt><dd data-selection-count="searchHistory">{review.target.summary.searchHistory}</dd>
          <dt>{text.viewHistory}</dt><dd data-selection-count="viewHistory">{review.target.summary.viewHistory}</dd>
          <dt>{text.savedSearches}</dt><dd data-selection-count="savedSearches">{review.target.summary.savedSearches}</dd>
          <dt>{text.snapshotMirrorCount}</dt><dd data-selection-count="mirrorRecords">{review.target.summary.mirrorRecords}</dd>
          <dt>{text.snapshotSyncCount}</dt><dd data-selection-count="syncRecords">{review.target.summary.syncRecords}</dd>
          <dt>{text.snapshotDownloadCount}</dt><dd data-selection-count="downloadRecords">{review.target.summary.downloadRecords}</dd>
        </dl>
      {:else if review.target.kind==='current'}<p data-status="selection-keep-current">{text.selectionKeepCurrent}</p>
      {:else if review.target.kind==='empty'}<p data-status="selection-empty">{text.selectionEmpty}</p>{/if}
      {#if review.preservesInvalidSelection}<p>{text.selectionPreserve}</p>{/if}
      <div class="actions">
      <button class:primary-button={!review.discardPending} class:danger-button={review.discardPending} data-action="confirm-recovery-selection" disabled={busy||disabled} onclick={()=>{void confirm();}}>{review.discardPending?text.selectionDiscardConfirm:review.target.kind==='empty'?text.selectionEmptyConfirm:text.selectionConfirm}</button>
      <button data-action="cancel-recovery-selection" disabled={busy||disabled} onclick={()=>{void cancel();}}>{text.selectionCancel}</button>
      </div>
    </div>{/if}
    {/if}
    {#if busy}<p role="status"><StatusTone label={text.snapshotWorking} /></p>{/if}
    {#if message}<p role="status" tabindex="-1" data-status="selection-result"><StatusTone showLabel kind="info" label={message} /></p>{/if}
  </section>
{/if}
{#if error}<p role="alert" class="error" tabindex="-1" data-status="selection-error">{error}</p>{/if}
<style>
  section { padding-block: 12px; border-block: 1px solid var(--border); }
  .selection-heading, .selection-target, .actions { display: flex; align-items: center; flex-wrap: wrap; gap: 8px; }
  .selection-heading, .selection-target { justify-content: space-between; }
  .selection-heading h3 { margin: 0; }
  .selection-targets { display: grid; gap: 8px; margin-top: 12px; }
  .selection-targets > button { justify-self: start; }
  .selection-target span { overflow-wrap: anywhere; }
  .selection-review { border: 1px solid var(--border); border-radius: var(--radius); background: var(--card); padding: 12px; margin-top: 12px; }
  .selection-review p { margin: 0 0 8px; }
  dl { display: grid; grid-template-columns: 1fr auto; gap: 4px 10px; font-size: 13px; }
  dd { margin: 0; font-variant-numeric: tabular-nums; }
</style>
