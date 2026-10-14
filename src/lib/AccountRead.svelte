<script lang="ts">
  import { onMount, onDestroy, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import type { Site, Rating, AccountReadStatus, AccountMirrorPage, AccountMirrorEntry, AccountVerification } from './contracts';
  import { nextIdentityCheck, identityError } from './account-check';
  import { text } from './text';
  import SavedPostViewer from './SavedPostViewer.svelte';
  import SyncHistory from './SyncHistory.svelte';
  let { initialSite, rating, onclose, onsearch }: { initialSite: Site; rating: Rating; onclose: () => void; onsearch: (site: Site, tag: string) => void } = $props();
  let site = $state<Site>(untrack(() => initialSite));
  let dialog: HTMLDialogElement;
  let passwordInput = $state<HTMLInputElement>();
  let usernameInput = $state<HTMLInputElement>();
  let status = $state<AccountReadStatus | null>(null);
  let items = $state<AccountMirrorEntry[]>([]);
  let cursors = $state<(number | null)[]>([null]);
  let nextBefore = $state<number | null>(null);
  let busy = $state(false), loading = $state(false), switching = $state(false);
  let error = $state('');
  let verification = $state<AccountVerification | null>(null);
  let showSyncHistory = $state(false);
  let syncBusy = $state(false);
  let opened = $state<{ site: Site; postId: number } | null>(null);
  let disposed = false, revision = 0, pageRevision = 0, statusRevision = 0;
  let pendingGeneration = $state(0);
  let timer: ReturnType<typeof setInterval>;
  function clearPassword() { if (passwordInput) passwordInput.value = ''; }
  function safeError(cause: unknown) {
    const code = typeof cause === 'object' && cause !== null && 'code' in cause ? cause.code : '';
    return code === 'login_required' ? text.accountReadLoginRequired : code === 'storage' || code === 'storage_contract' || code === 'mirror_capacity' ? text.accountMirrorUnavailable : identityError(cause);
  }
  async function load(reset = false) {
    if (reset) { cursors = [null]; items = []; verification = null; }
    const session = status?.sessionGeneration;
    if (!session || site !== 'yandere') return;
    const current = ++pageRevision; loading = true; nextBefore = null; opened = null;
    try {
      const result = await invoke<AccountMirrorPage>('get_account_mirror', { query: { site, sessionGeneration: session, rating, before: cursors.at(-1) } });
      if (!disposed && current === pageRevision && result.sessionGeneration === status?.sessionGeneration) { items = result.page.items; nextBefore = result.page.nextBefore; }
    } catch (cause) { if (!disposed && current === pageRevision) error = safeError(cause); }
    finally { if (!disposed && current === pageRevision) loading = false; }
  }
  async function readStatus(current: number, readPage = false) {
    if (site !== 'yandere') return;
    const statusRequest = ++statusRevision;
    try {
      const result = await invoke<AccountReadStatus>('get_account_read_status', { site });
      if (!disposed && current === revision && statusRequest === statusRevision) {
        const expired = status?.identity && !result.identity;
        status = result;
        if (expired) { items = []; opened = null; verification = null; showSyncHistory = false; error = text.accountReadLoginRequired; }
        if (readPage && result.identity) await load(true);
      }
    } catch (cause) { if (!disposed && current === revision && statusRequest === statusRevision) error = safeError(cause); }
  }
  async function connect(event: SubmitEvent) {
    event.preventDefault(); if (busy || site !== 'yandere' || !usernameInput || !passwordInput) return;
    const restoreOnly = event.submitter instanceof HTMLButtonElement && event.submitter.value === 'mirror';
    const current = ++revision, generation = nextIdentityCheck(); pendingGeneration = generation;
    busy = true; error = ''; ++pageRevision; ++statusRevision; status = null; items = []; opened = null; verification = null; nextBefore = null;
    let request: Promise<AccountReadStatus>;
    try { request = invoke('connect_account_read', { input: { site, username: usernameInput.value, password: passwordInput.value }, generation }); }
    catch (cause) { clearPassword(); busy = false; error = safeError(cause); return; }
    clearPassword();
    try {
      const result = await request;
      if (!disposed && current === revision) { ++statusRevision; status = result; switching = false; busy = false; pendingGeneration = 0; if (restoreOnly) await load(true); else await refresh(); }
    } catch (cause) { if (!disposed && current === revision) { status = null; error = safeError(cause); } }
    finally { if (!disposed && current === revision) { busy = false; pendingGeneration = 0; } }
  }
  async function refresh() {
    const session = status?.sessionGeneration;
    if (!session || busy || syncBusy) return;
    const current = ++revision, generation = nextIdentityCheck(); pendingGeneration = generation;
    busy = true; error = ''; opened = null; verification = null;
    try {
      const result = await invoke<AccountReadStatus>('refresh_account_mirror', { site, sessionGeneration: session, generation });
      if (!disposed && current === revision) { ++statusRevision; status = result; await load(true); }
    } catch (cause) {
      if (!disposed && current === revision) { error = safeError(cause); await readStatus(current, true); }
    } finally { if (!disposed && current === revision) { busy = false; pendingGeneration = 0; } }
  }
  async function verify(postId: number) {
    const session = status?.sessionGeneration;
    if (!session || busy || loading || syncBusy) return;
    const current = ++revision, generation = nextIdentityCheck(); pendingGeneration = generation;
    busy = true; error = ''; opened = null; verification = null;
    try {
      const result = await invoke<AccountVerification>('verify_account_mirror', { query: { site, sessionGeneration: session, postId }, generation });
      if (!disposed && current === revision && result.sessionGeneration === status?.sessionGeneration) {
        verification = result; await load();
      }
    } catch (cause) {
      if (!disposed && current === revision) { error = safeError(cause); await readStatus(current, true); }
    } finally { if (!disposed && current === revision) { busy = false; pendingGeneration = 0; } }
  }
  async function cancel() {
    clearPassword();
    if (!pendingGeneration) return;
    const current = ++revision, generation = pendingGeneration; pendingGeneration = 0; ++pageRevision;
    try { await invoke('cancel_account_read', { site, generation }); if (!disposed && current === revision) await readStatus(current, true); }
    catch (cause) { if (!disposed && current === revision) error = safeError(cause); }
    finally { if (!disposed && current === revision) { busy = false; loading = false; } }
  }
  async function logout() {
    const current = ++revision, generation = nextIdentityCheck(); pendingGeneration = 0;
    clearPassword(); ++pageRevision; busy = true; opened = null; verification = null; items = []; nextBefore = null; error = '';
    try { await invoke('disconnect_account_read', { site, generation }); if (!disposed && current === revision) { status = null; switching = false; } }
    catch (cause) { if (!disposed && current === revision) { error = safeError(cause); await readStatus(current); } }
    finally { if (!disposed && current === revision) busy = false; }
  }
  function changeSite() {
    ++revision; ++pageRevision; clearPassword(); if (usernameInput) usernameInput.value = '';
    status = null; items = []; opened = null; verification = null; error = ''; switching = false; nextBefore = null; cursors = [null];
    void readStatus(revision, true);
  }
  function close() { void cancel(); dialog.close(); }
  onMount(() => {
    dialog.showModal(); void readStatus(++revision, true);
    timer = setInterval(() => { if (busy && status?.sessionGeneration) void readStatus(revision); }, 1000);
  });
  onDestroy(() => { disposed = true; clearInterval(timer); void cancel(); ++revision; ++pageRevision; if (usernameInput) usernameInput.value = ''; });
  $effect(() => { rating; untrack(() => { if (dialog && status?.sessionGeneration) void load(true); }); });
</script>

<dialog bind:this={dialog} class="favorites-panel account-read" aria-labelledby="account-read-title" oncancel={() => { void cancel(); }} onclose={onclose}>
  <div class="panel-heading"><h2 id="account-read-title">{text.accountReadTitle}</h2><button class="circle-button" aria-label={text.close} data-action="close-account-read" onclick={close}>×</button></div>
  <p class="notice">{text.accountReadHint}</p>
  <label>{text.site}<select data-setting="account-read-site" bind:value={site} disabled={busy || syncBusy} onchange={changeSite}><option value="yandere">yande.re</option><option value="konachan">Konachan</option></select></label>
  {#if site !== 'yandere'}<p class="notice">{text.accountSiteUnavailable}</p>
  {:else}
    {#if !status?.identity || switching}
      <form onsubmit={connect} autocomplete="off">
        <label>{text.accountUsername}<input bind:this={usernameInput} data-setting="account-read-username" autocomplete="off" autocapitalize="none" spellcheck="false" maxlength="128" required disabled={busy || syncBusy} /></label>
        <label>{text.accountPassword}<input bind:this={passwordInput} data-setting="account-read-password" type="password" autocomplete="off" maxlength="1024" required disabled={busy || syncBusy} /></label>
        <div class="actions"><button data-action="connect-account-read" disabled={busy || syncBusy}>{busy ? text.accountChecking : text.accountReadConnect}</button><button data-action="restore-account-mirror" value="mirror" disabled={busy || syncBusy}>{text.accountReadRestore}</button></div>
        <p class="notice">{text.accountReadRestoreHint}</p>
      </form>
    {/if}
    {#if status?.identity}
      <p data-status="account-read-connected">{text.accountReadConnected}：{status.identity.username}</p>
      <div class="actions"><button data-action="refresh-account-mirror" disabled={busy || syncBusy} onclick={refresh}>{text.accountReadRefresh}</button><button data-action="switch-account-read" disabled={busy || syncBusy} onclick={() => { switching = !switching; clearPassword(); }}>{text.accountReadSwitch}</button><button data-action="disconnect-account-read" disabled={busy || syncBusy} onclick={logout}>{text.accountReadLogout}</button></div>
      {#if status.progress}<p role="status" data-status="account-read-progress">{text.accountReadThisScan}：{status.progress.seen} · {text[status.progress.state === 'scanning' ? 'accountScanRunning' : status.progress.state === 'paused' ? 'accountScanPaused' : status.progress.state === 'limited' ? 'accountScanLimited' : 'accountScanShort']}</p>{/if}
      <p class="notice">{text.accountMirrorHint} · {text.contentRating}：{text[rating]}</p>
      <button data-action="open-sync-history" disabled={busy || switching || syncBusy} onclick={() => { showSyncHistory = !showSyncHistory; }}>{text.syncHistoryTitle}</button>
      {#if showSyncHistory && !busy && !switching && status.sessionGeneration}
        {#key `${site}:${status.sessionGeneration}`}<SyncHistory {site} sessionGeneration={status.sessionGeneration} onclose={() => { showSyncHistory = false; }} onactivity={(active) => { syncBusy = active; }} onrefresh={() => { void readStatus(++revision, true); }} />{/key}
      {/if}
      <p class="notice">{text.accountVerifyHint}</p>
      {#if verification}<p role="status" data-status="account-verification">#{verification.postId} · {verification.observation.score ?? '—'} · {text[verification.observation.outcome === 'highestScoreConfirmed' ? 'accountVerifyHighest' : verification.observation.outcome === 'lowerScoreObserved' ? 'accountVerifyLower' : verification.observation.outcome === 'noVoteEvidence' ? 'accountVerifyNoVote' : 'accountVerifyUnavailable']}</p>{/if}
      <div class="actions"><button data-action="account-mirror-previous" disabled={loading || cursors.length < 2} onclick={() => { cursors = cursors.slice(0, -1); void load(); }}>{text.previous}</button><span>{cursors.length}</span><button data-action="account-mirror-next" disabled={loading || nextBefore === null || cursors.length >= 1000} onclick={() => { if (nextBefore !== null) { cursors = [...cursors, nextBefore]; void load(); } }}>{text.next}</button></div>
      {#if loading}<p role="status">{text.loading}</p>{/if}
      {#if !loading && !busy && !error && items.length === 0}<p class="notice">{text.accountMirrorEmpty}</p>{/if}
      <ol class="account-mirror-list">
        {#each items as item (item.postId)}
          <li data-account-post-id={item.postId}><strong>#{item.postId}</strong> · {text.accountMyVote} {item.myVote ?? '—'} · {item.post ? `${item.post.width}×${item.post.height} · ${text[item.post.contentRating]}` : text.accountMetadataUnknown}
            {#if item.needsVerification}<span class="notice"> · {text.accountNeedsVerification}</span>{/if}
            <button data-action="open-account-post" disabled={!item.post || loading || busy} onclick={() => { opened = { site, postId: item.postId }; }}>{text.reopenPost}</button>
            <button data-action="verify-account-post" disabled={loading || busy || syncBusy} onclick={() => { void verify(item.postId); }}>{text.accountVerify}</button>
          </li>
        {/each}
      </ol>
      {#if opened}<SavedPostViewer selected={opened} mode="live" connection="auto" onclose={() => { opened = null; }} onsearch={(selectedSite, tag) => { close(); onsearch(selectedSite, tag); }} />{/if}
    {/if}
    {#if busy && pendingGeneration}<p role="status">{text.accountChecking}</p><button data-action="cancel-account-read" onclick={cancel}>{text.cancel}</button>{/if}
    {#if error}<p role="alert" class="error">{error}</p><p class="notice">{text.accountReadFailureHint}</p>{/if}
  {/if}
</dialog>

<style>
  .account-read { width: 700px; }
  form, label { display: flex; flex-direction: column; gap: 6px; }
  form { gap: 12px; margin: 16px 0; }
  input, select { width: 100%; box-sizing: border-box; }
  .actions { display: flex; gap: 8px; flex-wrap: wrap; align-items: center; }
  .account-mirror-list { padding-left: 22px; }
  .account-mirror-list li { padding: 8px 0; border-bottom: 1px solid var(--border); }
  .account-mirror-list button { margin-left: 8px; }
</style>
