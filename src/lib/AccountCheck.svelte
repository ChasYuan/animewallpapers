<script lang="ts">
  import Icon from './Icon.svelte';
  import BusyLabel from './BusyLabel.svelte';
  import { siteCapability } from './capabilities.svelte.ts';
  import { onMount, onDestroy } from 'svelte';
  import { invoke } from './desktop';
  import type { Site } from './contracts';
  import { nextIdentityCheck, identityError } from './account-check';
  import { text } from './text';
  import { guardFormComposition } from './form-composition';
  let { initialSite, onclose }: { initialSite: Site; onclose: () => void } = $props();
  let dialog: HTMLDialogElement;
  let passwordInput: HTMLInputElement;
  let usernameInput: HTMLInputElement;
  let site = $state<Site>('yandere');
  let busy = $state(false);
  let error = $state('');
  type IdentityReport = { site: Site; remoteUserId: number; username: string; applicationLogin: boolean };
  type CollectionReport = { identity: IdentityReport; pageSizes: number[]; sampledPosts: number; samplePostIds: number[]; sessionVotesConfirmed: boolean; paginationObserved: boolean; reachedShortPage: boolean; semantics: null | { favoritePageSizes: number[]; favoriteSampleMatches: boolean | null; favoriteScoreCounts: number[]; lowerScoreSamples: number[]; sessionReconfirmed: boolean } };
  let scope = $state<'identity' | 'collection' | 'semantics'>('identity');
  let report = $state<IdentityReport | null>(null);
  let collectionReport = $state<CollectionReport | null>(null);
  let generation = 0;
  let disposed = false;
  function clearPassword() { if (passwordInput) passwordInput.value = ''; }
  function cancel() {
    clearPassword();
    if (generation) void invoke('cancel_account_identity', { site, generation }).catch(() => {});
    generation = 0; busy = false;
  }
  function changeScope() { error = ''; report = null; collectionReport = null; clearPassword(); }
  function changeSite() { changeScope(); usernameInput.value = ''; }
  async function check(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !siteCapability(site).accountRead) return;
    const current = nextIdentityCheck(); generation = current;
    busy = true; error = ''; report = null; collectionReport = null;
    // 密码不进入响应式状态；invoke完成参数序列化后立即清空DOM。
    let pending: Promise<IdentityReport | CollectionReport>;
    try {
      pending = invoke(scope === 'semantics' ? 'check_account_collection_semantics' : scope === 'collection' ? 'check_account_collection' : 'check_account_identity', { input: { site, username: usernameInput.value, password: passwordInput.value }, generation: current });
    } catch (cause) {
      clearPassword(); busy = false; error = identityError(cause); return;
    }
    clearPassword();
    try {
      const result = await pending;
      if (!disposed && generation === current) {
        if ('identity' in result) collectionReport = result;
        else report = result;
      }
    } catch (cause) { if (!disposed && generation === current) error = identityError(cause); }
    finally { if (!disposed && generation === current) busy = false; }
  }
  function close() { cancel(); dialog.close(); }
  onMount(() => { site = initialSite; dialog.showModal(); });
  onDestroy(() => { disposed = true; cancel(); if (usernameInput) usernameInput.value = ''; });
</script>

<dialog bind:this={dialog} class="account-panel" aria-labelledby="account-check-title" oncancel={cancel} onclose={() => { cancel(); onclose(); }}>
  <div class="panel-heading"><h2 id="account-check-title">{text.accountCheck}</h2><button class="circle-button" data-action="close-account" aria-label={text.close} title={text.close} onclick={close}><Icon name="close" size={18} /></button></div>
  <p class="notice">{scope === 'semantics' ? text.accountSemanticsHint : scope === 'collection' ? text.accountCollectionHint : text.accountCheckHint}</p>
  <form use:guardFormComposition onsubmit={check} autocomplete="off">
    <label>{text.site}<select data-setting="account-site" bind:value={site} disabled={busy} onchange={changeSite}><option value="yandere">Yande.re</option><option value="konachan" disabled>Konachan · 暂不可用</option></select></label>
    <label>{text.accountCheckScope}<select data-setting="account-scope" bind:value={scope} disabled={busy} onchange={changeScope}><option value="identity">{text.accountCheckSubmit}</option><option value="collection">{text.accountCollectionSubmit}</option><option value="semantics">{text.accountSemanticsSubmit}</option></select></label>
    {#if site === 'konachan'}<p role="status" class="notice">{text.accountSiteUnavailable}</p>{/if}
    <label>{text.accountUsername}<input bind:this={usernameInput} data-setting="account-username" autocomplete="off" autocapitalize="none" spellcheck="false" maxlength="128" required disabled={busy || !siteCapability(site).accountRead} /></label>
    <label>{text.accountPassword}<input bind:this={passwordInput} data-setting="account-password" type="password" autocomplete="off" maxlength="1024" required disabled={busy || !siteCapability(site).accountRead} /></label>
    <button type="submit" class="primary-button" data-action="check-account" disabled={busy || !siteCapability(site).accountRead}><BusyLabel label={scope === 'semantics' ? text.accountSemanticsSubmit : scope === 'collection' ? text.accountCollectionSubmit : text.accountCheckSubmit} busy={busy} message={text.accountChecking} /></button>
    {#if busy}<button type="button" data-action="cancel-account" onclick={cancel}>{text.cancel}</button>{/if}
  </form>
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if report}<p role="status" data-status="account-check">{text.accountCheckPassed}：{report.username} · ID {report.remoteUserId}</p><p class="notice">{text.accountCheckNoSession}</p>{/if}
  {#if collectionReport}
    <p role="status" data-status="collection-check">{text.accountCollectionRead}：{collectionReport.sampledPosts} · {text.accountCollectionPages}：{collectionReport.pageSizes.join(' / ')}</p>
    <p class="notice">{collectionReport.sessionVotesConfirmed ? text.accountCollectionVotesConfirmed : text.accountCollectionEmptyUnverified}</p>
    <p class="notice">{collectionReport.paginationObserved ? text.accountCollectionPaginationObserved : text.accountCollectionPaginationUnverified}</p>
    {#if collectionReport.semantics}
      {@const semantics = collectionReport.semantics}
      <p class="notice">{text.accountLocalSampleIds}：{collectionReport.samplePostIds.join(' / ') || '—'}<br />{text.accountLocalCompareHint}</p>
      <p role="status" data-status="collection-semantics">{text.accountFavoritePages}：{semantics.favoritePageSizes.join(' / ')}<br />{semantics.favoriteSampleMatches === null ? text.accountFavoriteUnknown : semantics.favoriteSampleMatches ? text.accountFavoriteMatches : text.accountFavoriteDiffers}</p>
      <p class="notice">{text.accountFavoriteScores}：{semantics.favoriteScoreCounts.join(' / ')}<br />{text.accountLowerScores}：{semantics.lowerScoreSamples.join(' / ')}<br />{semantics.sessionReconfirmed ? text.accountSessionReconfirmed : text.accountSessionNotReconfirmed}</p>
    {/if}
    <p class="notice">{text.accountCollectionNoMirror}</p>
  {/if}
</dialog>

<style>
  .account-panel { width: 460px; }
  form { display: flex; flex-direction: column; gap: 16px; }
  label { display: flex; flex-direction: column; gap: 6px; }
  input, select { width: 100%; min-width: 0; box-sizing: border-box; }
</style>
