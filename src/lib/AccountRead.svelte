<script lang="ts">
  import BusyLabel from './BusyLabel.svelte';
  import Icon from './Icon.svelte';
  import StatusTone from './StatusTone.svelte';
  import { onMount, onDestroy, untrack, tick } from 'svelte';
  import { accountSession } from './account-api';
  import { siteCapability, platformCapability } from './capabilities.svelte.ts';
  import { invoke, isElectron, supportsDesktopAction } from './desktop';
  import AccountLogin from './AccountLogin.svelte';
  import type { LocalInteger, Site, Rating, AccountReadStatus, AccountMirrorPage, AccountMirrorEntry, AccountVerification, AccountPagination, AccountUnvoted } from './contracts';
  import { nextIdentityCheck, identityError } from './account-check';
  import { accountSampleId, accountSampleObservation, accountUnvotedObservation } from './account-samples';
  import { accountPaginationObservation } from './account-pagination';
  import { readAccountContinuously } from './account-continuation';
  import { revealPanelPage } from './panel-page';
  import { text } from './text';
  import { guardFormComposition } from './form-composition';
  import SavedPostViewer from './SavedPostViewer.svelte';
  import SyncHistory from './SyncHistory.svelte';
  import AccountVote from './AccountVote.svelte';
  import Preview from './Preview.svelte';
  import { FavoritePreviewLoader, type FavoriteThumbnail } from './favorite-previews';
  let { initialSite, rating, onclose, onsearch, onuploader }: { initialSite: Site; rating: Rating; onclose: () => void; onuploader?: (site: Site, name: string) => void; onsearch: (site: Site, tag: string) => void } = $props();
  let site = $state<Site>(untrack(() => initialSite));
  const webpageLogin = isElectron();
  let loginOpen = $state(false);
  let dialog: HTMLDialogElement;
  let paginationFooter: HTMLElement;
  let footerObserver: ResizeObserver | null = null;
  let passwordInput = $state<HTMLInputElement>();
  let usernameInput = $state<HTMLInputElement>();
  let status = $state<AccountReadStatus | null>(null);
  let statusKnown = $state(false);
  let statusUnavailable = $state(false);
  let items = $state<AccountMirrorEntry[]>([]);
  let cursors = $state<(number | null)[]>([null]);
  let nextBefore = $state<number | null>(null);
  let busy = $state(false), loading = $state(false), switching = $state(false);
  let continuous = $state(false);
  let continuousController: AbortController | null = null;
  let error = $state('');
  let remember = $state(true), persistenceNotice = $state('');
  let pageError = $state(''), pageReady = $state(false);
  const scanLabelsReady = $derived(pageReady && !busy && !loading && !pageError && !statusUnavailable && status?.pending !== true);
  let pageKey = '';
  let verification = $state<AccountVerification | null>(null);
  let sampleInput = $state(''), sampleError = $state('');
  let openPostInput = $state(''), openPostError = $state('');
  let sample = $state<AccountVerification | null>(null);
  let unvoted = $state<AccountUnvoted | null>(null), unvotedError = $state('');
  let pagination = $state<AccountPagination | null>(null), paginationError = $state('');
  let showSyncHistory = $state(false);
  let syncHistoryOperationId = $state<LocalInteger | null>(null), syncHistoryRevision = $state(0);
  let syncHistoryPostId = $state<number | null>(null);
  let syncHistoryReturnAction = $state('open-sync-history');
  let syncHistoryBusy = $state(false), voteBusy = $state(false);
  const syncBusy = $derived(syncHistoryBusy || voteBusy);
  const writeEnabled = import.meta.env.VITE_ACCOUNT_WRITE === '1';
  let thumbnails = $state<Record<string, FavoriteThumbnail>>({});
  let thumbnailEnabled = $state(false), thumbnailBusy = $state(false), thumbnailError = $state('');
  const thumbnailLoader = new FavoritePreviewLoader({
    load: (session, item) => invoke<string>('load_favorite_preview', { session, key: item, mode: 'live', connection: 'auto' }),
    cancel: (session) => invoke('cancel_favorite_previews', { session }),
    item: (id, value) => { thumbnails[id] = value; },
    busy: (value) => { thumbnailBusy = value; },
    error: () => text.accountThumbnailsFailed,
    failed: (message) => { thumbnailError = message; },
    clear: () => { thumbnails = {}; thumbnailEnabled = false; thumbnailError = ''; },
  });
  async function loadThumbnails() {
    const session = status?.sessionGeneration;
    if (!session || !scanLabelsReady || switching || syncBusy || thumbnailBusy) return;
    const selected = items.filter(item => item.post !== null).map(item => ({site, postId: item.postId}));
    const query = {site, sessionGeneration: session, rating, before: cursors.at(-1)};
    const request = thumbnailLoader.start(selected, () => invoke<string>('begin_account_previews', {query}));
    thumbnailEnabled = true;
    await request;
  }
  let opened = $state<{ site: Site; postId: number } | null>(null);
  function openPostById(event: SubmitEvent) {
    event.preventDefault();
    if (busy || loading || syncBusy || switching || status?.pending || opened || !status?.identity) return;
    const postId = accountSampleId(openPostInput);
    openPostError = postId === null ? text.accountSampleInvalid : '';
    if (postId !== null) { viewerAccountChanged = false; opened = { site, postId }; }
  }
  let viewerAccountChanged = false;
  let disposed = false, revision = 0, pageRevision = 0, statusRevision = 0;
  let pendingGeneration = $state(0);
  let timer: ReturnType<typeof setInterval>;
  function clearPassword() { if (passwordInput) passwordInput.value = ''; }
  function clearSample(clearInput = true) { sample = null; sampleError = ''; unvoted = null; unvotedError = ''; pagination = null; paginationError = ''; if (clearInput) sampleInput = ''; }
  function safeError(cause: unknown) {
    const code = typeof cause === 'object' && cause !== null && 'code' in cause ? cause.code : '';
    return code === 'login_required' ? text.accountReadLoginRequired : code === 'mirror_capacity' ? text.accountMirrorCapacity : code === 'storage' || code === 'storage_contract' ? text.accountMirrorUnavailable : identityError(cause);
  }
  async function load(reset = false, revealFirst = false) {
    thumbnailLoader.stop();
    const origin = document.activeElement;
    if (reset) { cursors = [null]; verification = null; }
    const session = status?.sessionGeneration;
    if (!session || statusUnavailable || !siteCapability(site).accountRead) return;
    const key = JSON.stringify([site, session, rating, cursors.at(-1)]);
    if (key !== pageKey) { items = []; pageReady = false; pageKey = key; }
    const current = ++pageRevision; loading = true; pageError = ''; nextBefore = null; opened = null;
    try {
      const result = await invoke<AccountMirrorPage>('get_account_mirror', { query: { site, sessionGeneration: session, rating, before: cursors.at(-1) } });
      if (!disposed && current === pageRevision) {
        if (result.sessionGeneration !== session || session !== status?.sessionGeneration) pageError = text.accountMirrorUnavailable;
        else {
          items = result.page.items; nextBefore = result.page.nextBefore; pageReady = true;
        }
      }
    } catch (cause) { if (!disposed && current === pageRevision) pageError = safeError(cause); }
    finally { if (!disposed && current === pageRevision) {
      loading = false;
      if (revealFirst) await revealPanelPage(dialog,
        pageError ? '[data-status="account-list-error"]' : items.length ? '.account-mirror-list > li' : '[data-status="account-list-empty"]',
        'button:not(:disabled)', origin, () => !disposed && current === pageRevision && session === status?.sessionGeneration
          && !busy && !loading && !switching && !syncBusy && !showSyncHistory);
    } }
  }
  async function readStatus(current: number, readPage = false) {
    if (!siteCapability(site).accountRead) return;
    const statusRequest = ++statusRevision;
    try {
      const result = await accountSession.status(site);
      if (!disposed && current === revision && statusRequest === statusRevision) {
        const settled = status?.pending === true && result.pending === false;
        const scopeChanged = status?.sessionGeneration !== result.sessionGeneration;
        statusUnavailable = false; statusKnown = true;
        const expired = status?.identity && !result.identity;
        if (scopeChanged) {
          thumbnailLoader.stop();
          clearSample(); ++pageRevision; loading = false; items = []; pageReady = false; pageError = ''; opened = null; showSyncHistory = false;
        }
        status = result;
        if (expired) { items = []; opened = null; verification = null; showSyncHistory = false; error = text.accountReadLoginRequired; }
        if ((readPage || settled && !continuous) && result.identity) await load(readPage || scopeChanged);
      }
    } catch (cause) {
      if (!disposed && current === revision && statusRequest === statusRevision) {
        statusUnavailable = true; statusKnown = false; error = safeError(cause);
        ++pageRevision; loading = false; items = []; pageReady = false; pageError = ''; nextBefore = null;
        opened = null; verification = null; clearSample(false); showSyncHistory = false;
      }
    }
  }
  async function retryStatus() {
    if (disposed || busy || syncBusy) return;
    const current = ++revision;
    busy = true; error = '';
    try { await readStatus(current, true); }
    finally { if (!disposed && current === revision) busy = false; }
  }
  async function connect(event: SubmitEvent) {
    event.preventDefault(); if (webpageLogin || busy || !statusKnown || statusUnavailable || !siteCapability(site).accountRead || (site === 'yandere' && (!usernameInput || !passwordInput))) return;
    const restoreOnly = event.submitter instanceof HTMLButtonElement && event.submitter.value === 'mirror';
    const current = ++revision, generation = nextIdentityCheck(); pendingGeneration = generation;
    clearSample();
    busy = true; error = ''; ++pageRevision; loading = false; ++statusRevision; status = null; items = []; pageReady = false; pageError = ''; opened = null; verification = null; nextBefore = null;
    try {
      const request = site === 'konachan' ? accountSession.connectKonachan(generation) : accountSession.connect({ input: { site, username: usernameInput?.value ?? '', password: passwordInput?.value ?? '' }, generation, remember: remember && platformCapability().secureStorage });
      clearPassword();
      const result = await request;
      persistenceNotice = await accountSession.notice(site);
      if (!disposed && current === revision) { ++statusRevision; status = result; statusKnown = true; statusUnavailable = false; switching = false; busy = false; pendingGeneration = 0; if (restoreOnly) await load(true); else await refresh(); }
    } catch (cause) {
      clearPassword();
      // 输入拒绝可能未撤销旧会话；失败回执也不能说明当前账号身份。
      if (!disposed && current === revision) { error = safeError(cause); await readStatus(current, true); }
    }
    finally { if (!disposed && current === revision) { busy = false; pendingGeneration = 0; } }
  }
  function openLogin() {
    if (busy || loading || syncBusy || status?.pending) return;
    thumbnailLoader.stop(); clearSample(); loginOpen = true;
  }
  async function finishLogin() {
    loginOpen = false;
    if (disposed) return;
    // 官网窗口只负责登录；返回后核对身份并读本地镜像，不自动扫描源站收藏。
    const current = ++revision;
    busy = true; error = '';
    try { await readStatus(current, true); }
    finally { if (!disposed && current === revision) busy = false; }
  }
  async function refresh(continuing = false, continuously = false) {
    const origin = document.activeElement;
    const session = status?.sessionGeneration;
    if (!session || statusUnavailable || busy || syncBusy || loading || switching || continuing && status?.canContinue !== true) return;
    const current = ++revision;
    const initial = status;
    const controller = continuously ? new AbortController() : null;
    continuousController = controller; continuous = continuously;
    clearSample();
    busy = true; error = ''; opened = null; verification = null;
    try {
      const read = async (next: boolean) => {
        const generation = nextIdentityCheck(); pendingGeneration = generation;
        const result = await invoke<AccountReadStatus>(next ? 'continue_account_mirror' : 'refresh_account_mirror', { site, sessionGeneration: session, generation });
        if (!disposed && current === revision) pendingGeneration = 0;
        return result;
      };
      const publish = (result: AccountReadStatus) => {
        ++statusRevision; status = result; statusKnown = true; statusUnavailable = false;
      };
      if (controller && initial) {
        await readAccountContinuously({ initial, continuing, signal: controller.signal,
          current: () => !disposed && current === revision && session === status?.sessionGeneration,
          read, publish });
      } else {
        const result = await read(continuing);
        if (!disposed && current === revision) publish(result);
      }
      if (!disposed && current === revision) await load(true);
    } catch (cause) {
      if (!disposed && current === revision) {
        error = safeError(cause); await readStatus(current, true);
        await revealPanelPage(dialog, '[data-status="account-read-error"]', 'button', origin, () => !disposed && current === revision);
      }
    } finally { if (!disposed && current === revision) { busy = false; pendingGeneration = 0; continuous = false; continuousController = null; } }
  }
  async function verify(postId: number) {
    const session = status?.sessionGeneration;
    if (!session || busy || loading || syncBusy) return;
    const current = ++revision, generation = nextIdentityCheck(); pendingGeneration = generation;
    clearSample();
    busy = true; error = ''; opened = null; verification = null;
    try {
      const result = await invoke<unknown>('verify_account_mirror', { query: { site, sessionGeneration: session, postId }, generation });
      if (!disposed && current === revision && session === status?.sessionGeneration) {
        verification = accountSampleObservation(result, session, postId);
        if (!verification) error = text.accountVerifyContract;
        // 回执不符也只读重载镜像；不把它当作核验成功或自动重发。
        await load();
      }
    } catch (cause) {
      if (!disposed && current === revision) { error = safeError(cause); await readStatus(current, true); }
    } finally { if (!disposed && current === revision) { busy = false; pendingGeneration = 0; } }
  }
  async function probeSample(event: SubmitEvent) {
    event.preventDefault();
    const session = status?.sessionGeneration;
    if (!session || busy || loading || syncBusy || switching) return;
    const postId = accountSampleId(sampleInput);
    clearSample(false);
    if (postId === null) { sampleError = text.accountSampleInvalid; return; }
    const current = ++revision, generation = nextIdentityCheck(); pendingGeneration = generation;
    busy = true; error = ''; opened = null; verification = null;
    try {
      const result = await invoke<unknown>('probe_account_post', { query: { site, sessionGeneration: session, postId }, generation });
      if (!disposed && current === revision && session === status?.sessionGeneration) {
        sample = accountSampleObservation(result, session, postId);
        if (!sample) sampleError = text.accountSampleContract;
      }
    } catch (cause) {
      if (!disposed && current === revision) { sampleError = safeError(cause); await readStatus(current); }
    } finally { if (!disposed && current === revision) { busy = false; pendingGeneration = 0; } }
  }
  async function probeUnvoted() {
    const session = status?.sessionGeneration;
    if (!session || busy || loading || syncBusy || switching || statusUnavailable) return;
    const postId = accountSampleId(sampleInput);
    clearSample(false);
    if (postId === null) { unvotedError = text.accountSampleInvalid; return; }
    const current = ++revision, generation = nextIdentityCheck(); pendingGeneration = generation;
    busy = true; error = ''; opened = null; verification = null;
    try {
      const result = await invoke<unknown>('probe_account_unvoted', { query: { site, sessionGeneration: session, postId }, generation });
      if (!disposed && current === revision && session === status?.sessionGeneration) {
        unvoted = accountUnvotedObservation(result, session, postId);
        if (!unvoted) unvotedError = text.accountUnvotedContract;
      }
    } catch (cause) {
      if (!disposed && current === revision) { unvotedError = safeError(cause); await readStatus(current); }
    } finally { if (!disposed && current === revision) { busy = false; pendingGeneration = 0; } }
  }
  async function probePagination() {
    const session = status?.sessionGeneration;
    if (!session || busy || loading || syncBusy || switching || statusUnavailable) return;
    const current = ++revision, generation = nextIdentityCheck(); pendingGeneration = generation;
    clearSample(false); busy = true; error = ''; opened = null; verification = null;
    try {
      const result = await invoke<unknown>('probe_account_pagination', { query: { site, sessionGeneration: session }, generation });
      if (!disposed && current === revision && session === status?.sessionGeneration) {
        pagination = accountPaginationObservation(result, session);
        if (!pagination) paginationError = text.accountPaginationContract;
      }
    } catch (cause) {
      if (!disposed && current === revision) { paginationError = safeError(cause); await readStatus(current); }
    } finally { if (!disposed && current === revision) { busy = false; pendingGeneration = 0; } }
  }
  async function cancel() {
    const wasContinuous = continuous;
    const origin = document.activeElement;
    const restoreFocus = async (current: number) => {
      if (!wasContinuous || !(origin instanceof HTMLElement) || origin.dataset.action !== 'cancel-account-read') return;
      await tick();
      if (!disposed && current === revision && dialog.open
        && (document.activeElement === origin || document.activeElement === document.body || document.activeElement === dialog))
        dialog.querySelector<HTMLButtonElement>('[data-action="continuous-account-mirror"]')?.focus();
    };
    continuousController?.abort(); continuousController = null; continuous = false;
    clearPassword();
    clearSample(false);
    // 重开面板时不持有原请求代次；明确停止仍须能撤销本站后台读取。
    const generation = pendingGeneration || (status?.pending ? nextIdentityCheck() : 0);
    if (!generation) {
      if (wasContinuous) {
        const current = ++revision;
        if (!disposed) { busy = false; await readStatus(current, true); await restoreFocus(current); }
      }
      return;
    }
    const current = ++revision; pendingGeneration = 0; ++pageRevision;
    try { await accountSession.cancel(site, generation); }
    catch (cause) { if (!disposed && current === revision) error = safeError(cause); }
    finally {
      // 取消回执失败也可能已经撤销会话；始终读回身份，不能保留过期的已连接状态。
      if (!disposed && current === revision) await readStatus(current, true);
      if (!disposed && current === revision) { busy = false; loading = false; }
      await restoreFocus(current);
    }
  }
  async function logout() {
    const current = ++revision, generation = nextIdentityCheck(); pendingGeneration = 0;
    clearPassword(); clearSample(); ++pageRevision; loading = false; ++statusRevision; busy = true; opened = null; verification = null; items = []; pageReady = false; pageError = ''; nextBefore = null; error = '';
    try { await accountSession.disconnect(site, generation); if (!disposed && current === revision) { ++statusRevision; status = null; statusKnown = true; statusUnavailable = false; switching = false; } }
    catch (cause) { if (!disposed && current === revision) { error = safeError(cause); await readStatus(current, true); } }
    finally { if (!disposed && current === revision) busy = false; }
  }
  function changeSite() {
    thumbnailLoader.stop();
    ++revision; ++pageRevision; clearPassword(); clearSample(); if (usernameInput) usernameInput.value = '';
    status = null; statusKnown = false; statusUnavailable = false; items = []; loading = false; pageReady = false; pageError = ''; opened = null; verification = null; error = ''; switching = false; nextBefore = null; cursors = [null];
    void readStatus(revision, true);
  }
  function changePage(next: boolean) {
    if (busy || loading || syncBusy || switching || statusUnavailable) return;
    if (next) {
      if (nextBefore === null || cursors.length >= 1000) return;
      cursors = [...cursors, nextBefore];
    } else {
      if (cursors.length < 2) return;
      cursors = cursors.slice(0, -1);
    }
    void load(false, true);
  }
  function close() { thumbnailLoader.stop(); void cancel(); dialog.close(); }
  function measureFooter() {
    if (disposed || !dialog?.isConnected || !paginationFooter) return;
    dialog.style.setProperty('--account-panel-bottom', getComputedStyle(dialog).paddingBottom);
    dialog.style.scrollPaddingBottom = `${Math.ceil(paginationFooter.getBoundingClientRect().height) + 8}px`;
  }
  function revealFocusedControl(event: FocusEvent) {
    if (disposed || !paginationFooter) return;
    const target = event.target;
    if (!(target instanceof HTMLElement) || target === dialog || target.closest('dialog') !== dialog || paginationFooter.contains(target)) return;
    const bounds = target.getBoundingClientRect(), panel = dialog.getBoundingClientRect(), footer = paginationFooter.getBoundingClientRect();
    if (bounds.bottom > footer.top - 8) dialog.scrollTop += bounds.bottom - footer.top + 8;
    else if (bounds.top < panel.top + dialog.clientTop + 8) dialog.scrollTop += bounds.top - panel.top - dialog.clientTop - 8;
  }
  async function finishViewer() {
    const key = opened, current = pageRevision, origin = document.activeElement, owner = status?.sessionGeneration;
    const refreshMirror = viewerAccountChanged;
    viewerAccountChanged = false;
    opened = null;
    await tick();
    if (!key || disposed || current !== pageRevision || !dialog.open) return;
    if (refreshMirror) {
      // 只刷新当前页的本地镜像；不重新扫描源站，不沿旧账号／旧游标发布结果。
      const request = ++revision;
      await readStatus(request);
      if (disposed || request !== revision || current !== pageRevision || !dialog.open
        || site !== key.site || statusUnavailable || !owner || owner !== status?.sessionGeneration) return;
      const refreshedPage = pageRevision + 1;
      await load();
      await tick();
      if (disposed || request !== revision || refreshedPage !== pageRevision || !dialog.open || owner !== status?.sessionGeneration) return;
    }
    if (document.activeElement !== origin && document.activeElement !== document.body) return;
    (dialog.querySelector<HTMLButtonElement>(`[data-account-post-id="${key.postId}"] [data-action="open-account-post"]`)
      ?? dialog.querySelector<HTMLButtonElement>('[data-action="reload-account-mirror"]'))?.focus();
  }
  async function closeSyncHistory() {
    const origin = document.activeElement, session = status?.sessionGeneration;
    showSyncHistory = false;
    await tick();
    if (disposed || showSyncHistory || !dialog.open || session !== status?.sessionGeneration
      || (document.activeElement !== origin && document.activeElement !== document.body)) return;
    (dialog.querySelector<HTMLButtonElement>(`[data-action="${syncHistoryReturnAction}"]`)
      ?? dialog.querySelector<HTMLButtonElement>('[data-action="open-sync-history"]'))?.focus();
  }
  function openVoteHistory(operationId: LocalInteger | null, postId: number) {
    if (busy || switching || syncBusy) return;
    syncHistoryOperationId = operationId; syncHistoryPostId = postId; syncHistoryReturnAction = 'open-vote-sync-history';
    ++syncHistoryRevision; showSyncHistory = true;
  }
  onMount(() => {
    dialog.showModal();
    footerObserver = new ResizeObserver(measureFooter); footerObserver.observe(paginationFooter); measureFooter();
    void readStatus(++revision, true);
    timer = setInterval(() => { if (!statusUnavailable && (busy || status?.pending === true) && status?.sessionGeneration) void readStatus(revision); }, 1000);
  });
  onDestroy(() => { disposed = true; footerObserver?.disconnect(); thumbnailLoader.stop(); clearInterval(timer); void cancel(); ++revision; ++pageRevision; if (usernameInput) usernameInput.value = ''; });
  $effect(() => { rating; untrack(() => { if (dialog && status?.sessionGeneration) void load(true); }); });
  $effect(() => {
    if (busy || loading || switching || syncBusy || statusUnavailable || status?.pending || !status?.identity)
      untrack(() => thumbnailLoader.stop());
  });
</script>

<dialog bind:this={dialog} class="favorites-panel account-read" aria-labelledby="account-read-title" onfocusin={revealFocusedControl} oncancel={() => { void cancel(); }} onclose={onclose}>
  <div class="panel-heading"><h2 id="account-read-title">{text.accountSourceFavorites}</h2><button class="circle-button" aria-label={text.close} title={text.close} data-action="close-account-read" onclick={close}><Icon name="close" size={18} /></button></div>

  <label>{text.site}<select data-setting="account-read-site" bind:value={site} disabled={busy || syncBusy} onchange={changeSite}><option value="yandere">Yande.re</option><option value="konachan" disabled={!siteCapability('konachan').accountRead}>{siteCapability('konachan').accountRead ? 'Konachan' : 'Konachan · 暂不可用'}</option></select></label>
  {#if !siteCapability(site).accountRead}<p class="notice">{text.accountSiteUnavailable}</p>
  {:else}
    {#if error}<p role="alert" tabindex="-1" class="error" data-status="account-read-error">{error}</p><p class="notice">{text.accountReadFailureHint}</p>{/if}
    {#if !statusKnown && !statusUnavailable}<p class="notice" role="status" data-status="account-state-loading"><StatusTone label={text.accountReadStatusLoading} /></p>{/if}
    {#if statusUnavailable}
      <p class="notice" role="status" data-status="account-state-unknown">{text.accountReadStatusUnknown}</p>
      <button data-action="retry-account-status" disabled={busy || syncBusy} onclick={retryStatus}><BusyLabel label={text.accountReadStatusRetry} busy={busy} message={text.loading} /></button>
    {/if}
    {#if statusKnown && !statusUnavailable && (!status?.identity || switching)}
      {#if webpageLogin}
        <p class="notice">{site === 'yandere' ? text.apiCollectionsHint : text.konachanCollectionsHint}</p>
        <button class="primary-button" data-action="connect-account-read" disabled={busy || loading || syncBusy || status?.pending} onclick={openLogin}>{text.accountReadConnect}</button>
      {:else}
      <form use:guardFormComposition onsubmit={connect} autocomplete="off">
        {#if site === 'konachan'}<p class="notice">{text.konachanLoginHint}</p>
        {:else}
        <label>{text.accountUsername}<input bind:this={usernameInput} data-setting="account-read-username" autocomplete="off" autocapitalize="none" spellcheck="false" maxlength="128" required disabled={busy || syncBusy} /></label>
        <label>{text.accountPassword}<input bind:this={passwordInput} data-setting="account-read-password" type="password" autocomplete="off" maxlength="1024" required disabled={busy || syncBusy} /></label>
        <label class="remember"><input type="checkbox" bind:checked={remember} disabled={busy || syncBusy} />{text.rememberLogin}</label>
        {/if}
        <div class="actions"><button class="primary-button" data-action="connect-account-read" disabled={busy || syncBusy}><BusyLabel label={text.accountReadConnect} busy={busy} message={text.accountChecking} /></button><button data-action="restore-account-mirror" value="mirror" disabled={busy || syncBusy}>{text.accountReadRestore}</button></div>

      </form>
      {/if}
    {/if}
    {#if persistenceNotice}<p class="notice" role="status">{persistenceNotice}</p>{/if}
    {#if status?.identity && !statusUnavailable}
      <p data-status="account-read-connected">{writeEnabled ? text.accountWriteConnected : text.accountReadConnected}：{status.identity.username}</p>
      {#if !busy && status.pending}<p role="status" class="notice" data-status="account-backend-pending"><StatusTone label={text.accountReadBackendPending} /></p>{/if}
      <div class="actions">
        {#if status?.canContinue}<button data-action="continue-account-mirror" disabled={busy || loading || syncBusy || switching} onclick={() => refresh(true)}>{text.accountReadContinue}</button>{/if}
        <button data-action="continuous-account-mirror" disabled={busy || loading || syncBusy || switching || status.pending} onclick={() => refresh(status?.canContinue === true, true)}>{status?.canContinue ? text.accountReadContinuous : text.accountReadContinuousStart}</button>
      </div>

      {#if status.limits}<p class="hint" data-status="account-read-limits">{text.accountReadLimits}：{status.limits.mirrorItems} {text.count} · {status.limits.scanPages} {text.accountReadPageLimit}</p>{/if}
      {#if continuous}<p role="status" data-status="account-continuous-reading"><StatusTone label={text.accountReadContinuousRunning} /></p>{/if}
      <div class="actions"><button data-action="refresh-account-mirror" disabled={busy || syncBusy} onclick={() => refresh()}>{text.accountReadRefresh}</button><button data-action="switch-account-read" disabled={busy || loading || syncBusy || status.pending} onclick={() => { if (webpageLogin) openLogin(); else { switching = !switching; clearPassword(); clearSample(); } }}>{text.accountReadSwitch}</button><button data-action="disconnect-account-read" disabled={busy || syncBusy} onclick={logout}>{text.accountReadLogout}</button></div>
      {#if !switching}<details class="account-samples">
        <summary>{text.accountOpenPostTitle}</summary>
        <form use:guardFormComposition onsubmit={openPostById}>
          <label>{text.accountSamplePostId}<input data-setting="account-open-post-id" bind:value={openPostInput} inputmode="numeric" maxlength="33" disabled={busy || loading || syncBusy || status.pending || opened !== null} /></label>
          <button data-action="open-account-post-id" disabled={busy || loading || syncBusy || status.pending || opened !== null}>{text.reopenPost}</button>
        </form>
        {#if openPostError}<p class="error" role="alert">{openPostError}</p>{/if}
      </details>{/if}
      {#if !switching}<details class="account-samples" data-account-samples>
        <summary>{text.accountSampleTitle}</summary>
        <p class="notice" id="account-sample-hint">{text.accountSampleHint}</p>
        <form use:guardFormComposition onsubmit={probeSample}>
          <label>{text.accountSamplePostId}<input data-setting="account-sample-id" bind:value={sampleInput} inputmode="numeric" maxlength="33" aria-describedby="account-sample-hint" disabled={busy || loading || syncBusy} oninput={() => clearSample(false)} /></label>
          <button data-action="probe-account-post" disabled={busy || loading || syncBusy || !supportsDesktopAction('probe_account_post')}>{text.accountSampleSubmit}</button>
        </form>
        {#if site === 'yandere'}<p class="hint">{text.accountUnvotedHint}</p>
        <button type="button" data-action="probe-account-unvoted" disabled={busy || loading || syncBusy || !supportsDesktopAction('probe_account_unvoted') || isElectron() && site !== 'yandere'} onclick={probeUnvoted}>{text.accountUnvotedSubmit}</button>
        {#if unvotedError}<p role="alert" class="error" data-status="account-unvoted-error">{unvotedError}</p>{/if}
        {#if unvoted}<p role="status" data-status="account-unvoted">#{unvoted.postId} · {text.accountUnvotedResult}</p>{/if}{/if}
        {#if sampleError}<p role="alert" class="error" data-status="account-sample-error">{sampleError}</p>{/if}
        {#if sample}<p role="status" data-status="account-sample">#{sample.postId} · {text.accountMyVote} {sample.observation.score ?? '—'} · {text[sample.observation.outcome === 'unvotedConfirmed' ? 'accountUnvotedResult' : sample.observation.outcome === 'highestScoreConfirmed' ? 'accountSampleHighest' : sample.observation.outcome === 'lowerScoreObserved' ? 'accountSampleLower' : sample.observation.outcome === 'noVoteEvidence' ? 'accountSampleNoVote' : 'accountSampleUnavailable']}</p>{/if}
      </details>{/if}
      {#if !switching && site === 'yandere'}<details class="account-samples" data-account-pagination>
        <summary>{text.accountPaginationTitle}</summary>
        <p class="notice">{text.accountPaginationHint}</p>
        <button data-action="probe-account-pagination" disabled={busy || loading || syncBusy || !supportsDesktopAction('probe_account_pagination') || isElectron() && site !== 'yandere'} onclick={probePagination}>{text.accountPaginationSubmit}</button>
        {#if paginationError}<p role="alert" class="error" data-status="account-pagination-error">{paginationError}</p>{/if}
        {#if pagination}<div role="status" data-status="account-pagination">
          <p>{text.accountPaginationPages}：{pagination.report.pageSizes.join(' / ')} · {text.accountReadThisScan}：{pagination.report.sampledPosts}</p>
          <p>{text.accountPaginationScores}：{pagination.report.scoresObserved.join(' / ') || '—'} · {text.accountPaginationUnmapped}：{pagination.report.unmappedPosts}</p>
          <p class="notice">{pagination.report.reachedShortPage ? text.accountPaginationShort : text.accountPaginationLimited}</p>
          <p class="notice">{text.accountPaginationRechecked}</p>
        </div>{/if}
      </details>{/if}
      {#if status.progress}<div class="account-read-progress" role="status" data-status="account-read-progress"><p>{text.accountReadThisScan}：{status.progress.seen} <StatusTone kind={status.progress.state === 'scanning' ? 'busy' : status.progress.state === 'paused' ? 'paused' : 'info'} label={text[status.progress.state === 'scanning' ? 'accountScanRunning' : status.progress.state === 'paused' ? 'accountScanPaused' : status.progress.state === 'limited' ? status.canContinue ? 'accountScanLimited' : 'accountScanBoundedStop' : 'accountScanShort']} /></p>
        {#if pendingGeneration || continuous || status.pending}<button data-action="stop-account-progress" title={text.accountReadWaitingHint} onclick={cancel}>{text.accountReadContinuousStop}</button>{/if}
      </div>{/if}
      {#if !supportsDesktopAction('get_account_vote_availability')}<p class="notice">{text.desktopAccountMirrorScope}</p>{/if}
      <p class="notice">{text.accountMirrorHint} · {text.contentRating}：{text[rating]}</p>
      <button data-action="open-sync-history" aria-expanded={showSyncHistory && !busy && !switching && !!status.sessionGeneration} disabled={busy || switching || syncBusy || !supportsDesktopAction('get_account_sync_history')} onclick={() => { syncHistoryOperationId = null; syncHistoryReturnAction = 'open-sync-history'; ++syncHistoryRevision; showSyncHistory = !showSyncHistory; }}>{text.syncHistoryTitle}</button>
      {#if showSyncHistory && !busy && !switching && status.sessionGeneration}
        {#key `${site}:${status.sessionGeneration}:${syncHistoryRevision}`}<SyncHistory {site} sessionGeneration={status.sessionGeneration} accountPending={status.pending || voteBusy} initialOperationId={syncHistoryOperationId} initialPostId={syncHistoryPostId} initialUnresolvedOnly={syncHistoryReturnAction === 'open-vote-sync-history' && syncHistoryOperationId === null} onclose={closeSyncHistory} onactivity={(active) => { syncHistoryBusy = active; }} onrefresh={() => readStatus(++revision, true)} />{/key}
      {/if}
      {#if writeEnabled && !switching && !busy && status.sessionGeneration}
        {#key `${site}:${status.sessionGeneration}`}<AccountVote {site} sessionGeneration={status.sessionGeneration} accountPending={status.pending || syncHistoryBusy} onactivity={(active) => { voteBusy = active; }} onrefresh={() => readStatus(++revision, true)} onhistory={openVoteHistory} />{/key}
      {/if}
      <p class="notice">{text.accountVerifyHint}</p>
      {#if verification}<p role="status" data-status="account-verification">#{verification.postId} · {verification.observation.score ?? '—'} · {text[verification.observation.outcome === 'unvotedConfirmed' ? 'accountUnvotedResult' : verification.observation.outcome === 'highestScoreConfirmed' ? 'accountVerifyHighest' : verification.observation.outcome === 'lowerScoreObserved' ? verification.observation.score === 2 ? 'accountVerifyTwo' : 'accountVerifyLower' : verification.observation.outcome === 'noVoteEvidence' ? 'accountVerifyNoVote' : 'accountVerifyUnavailable']}</p>{/if}
      <button data-action="reload-account-mirror" disabled={loading || busy || syncBusy} onclick={() => load(false, true)}>{text.accountMirrorReload}</button>
      <div class="account-thumbnail-controls">
        <button data-action="load-account-thumbnails" disabled={!scanLabelsReady || switching || syncBusy || thumbnailBusy || !items.some(item => item.post !== null) || !supportsDesktopAction('begin_account_previews')} onclick={loadThumbnails}><BusyLabel label={text.accountThumbnailsLoad} busy={thumbnailBusy} message={text.favoriteThumbnailsLoading} /></button>
        {#if thumbnailEnabled}<button data-action="hide-account-thumbnails" onclick={() => thumbnailLoader.stop()}>{text.favoriteThumbnailsHide}</button>{/if}
        <p class="hint">{text.accountThumbnailsHint}</p>
        {#if thumbnailError}<p role="alert" class="error">{thumbnailError}</p>{/if}
      </div>
      {#if loading}<p role="status" data-status="account-list-loading"><StatusTone label={text.loading} /></p>{/if}
      {#if pageError}<p role="alert" class="error" data-status="account-list-error" tabindex="-1">{pageError}</p>{/if}
      {#if pageError && pageReady}<p class="notice" data-status="account-list-stale">{text.accountMirrorStale}</p>{/if}
      {#if pageReady && !loading && !busy && !pageError && items.length === 0}<p class="panel-empty" data-status="account-list-empty" tabindex="-1">{text.accountMirrorEmpty}</p>{/if}
      <ol class="account-mirror-list" aria-busy={loading}>
        {#each items as item (item.postId)}
          {@const thumbnail = thumbnails[String(item.postId)]}
          <li data-account-post-id={item.postId} class:has-thumbnail={thumbnailEnabled && item.post !== null}>
            {#if thumbnailEnabled && item.post}
              <div class="account-thumbnail" data-account-thumbnail={item.postId}>
                {#if thumbnail?.token}{#key thumbnail.token}<Preview token={thumbnail.token} alt={`${site} #${item.postId}`} priority="visible" onfailure={() => { if (thumbnails[String(item.postId)]?.token === thumbnail.token) thumbnails[String(item.postId)] = {token:null,error:text.favoriteThumbnailFailed}; }} />{/key}
                {:else if thumbnail?.error}<span class="account-thumbnail-failure"><StatusTone kind="warning" label={text.accountThumbnailUnavailable} /></span>{:else}<StatusTone kind="info" label={text.loading} />{/if}
              </div>
            {/if}
            <div class="account-summary">
              <strong>#{item.postId}</strong> · {text.accountMyVote} {item.myVote ?? '—'}
              <p class="hint">{item.post ? `${item.post.width}×${item.post.height} · ${text[item.post.contentRating]}` : text.accountMetadataUnknown}</p>
            </div>
            <div class="account-details">
              <p class="hint scan-origin" class:scan-unconfirmed={!scanLabelsReady} aria-hidden={!scanLabelsReady} data-status={!scanLabelsReady ? 'account-row-scan-unconfirmed' : item.seenInCurrentScan === true ? 'account-row-current-scan' : 'account-row-old-scan'}>{item.seenInCurrentScan === true ? text.accountSeenCurrentScan : text.accountKeptOldScan}</p>
              {#if item.needsVerification}<p class="notice">{text.accountNeedsVerification}</p>{/if}
              {#if thumbnailEnabled && thumbnail?.error}<p class="account-thumbnail-error" data-account-thumbnail-error={item.postId}>{thumbnail.error}</p>{/if}
              <div class="actions"><button data-action="open-account-post" disabled={!item.post || loading || busy || syncBusy || status.pending || opened !== null} onclick={() => { if (!opened && !syncBusy && !status?.pending) { viewerAccountChanged = false; opened = { site, postId: item.postId }; } }}>{text.reopenPost}</button>
                <button data-action="verify-account-post" disabled={loading || busy || syncBusy || !supportsDesktopAction('verify_account_mirror')} onclick={() => { void verify(item.postId); }}>{text.accountVerify}</button></div>
            </div>
          </li>
        {/each}
      </ol>
      {#if opened}{#key `${opened.site}-${opened.postId}`}<SavedPostViewer {onuploader} selected={opened} mode="live" connection="auto" onclose={finishViewer} onaccountchange={() => { viewerAccountChanged = true; }} onsearch={(selectedSite, tag) => { close(); onsearch(selectedSite, tag); }} />{/key}{/if}
    {/if}
    {#if busy && pendingGeneration && !continuous}<p role="status"><StatusTone label={text.accountChecking} /></p>{/if}
  {/if}
  <footer bind:this={paginationFooter} class="account-pagination" data-account-pagination-footer>
    {#if siteCapability(site).accountRead && status?.identity && !statusUnavailable}
      <span aria-live="polite">{continuous ? `${text.accountReadThisScan} ${status.progress?.seen ?? 0}` : `${text.accountMirrorPage} ${cursors.length} · ${items.length} ${text.count}`}</span>
      <div class="actions"><button data-action="account-mirror-previous" disabled={loading || busy || syncBusy || switching || cursors.length < 2} onclick={() => changePage(false)}>{text.previous}</button><button data-action="account-mirror-next" disabled={loading || busy || syncBusy || switching || nextBefore === null || cursors.length >= 1000} onclick={() => changePage(true)}>{text.next}</button></div>
    {/if}
    {#if pendingGeneration || continuous || status?.pending}<button data-action="cancel-account-read" onclick={cancel}>{text.accountReadContinuousStop}</button>{/if}
    <button data-action="close-account-read-bottom" onclick={close}>{text.close}</button>
  </footer>
</dialog>
{#if loginOpen}<AccountLogin initialSite={site} onclose={() => { void finishLogin(); }} />{/if}

<style>
  .account-read { width: 700px; --account-panel-bottom: 22px; scroll-padding-top: 8px; scroll-padding-bottom: 96px; }
  form, label { display: flex; flex-direction: column; gap: 6px; }
  form { gap: 12px; margin: 16px 0; }
  input:not([type="checkbox"]), select { width: 100%; box-sizing: border-box; }
  .remember { flex-direction: row; align-items: center; width: fit-content; }
  .actions { display: flex; gap: 8px; flex-wrap: wrap; align-items: center; }
  .account-mirror-list { padding: 0; list-style: none; }
  .scan-unconfirmed { visibility: hidden; }
  .account-mirror-list li { display: grid; grid-template-columns: minmax(0, 1fr); column-gap: 12px; row-gap: 4px; padding: 12px 0; border-bottom: 1px solid var(--border); }
  .account-mirror-list .has-thumbnail { grid-template-columns: 104px minmax(0, 1fr); }
  .has-thumbnail .account-thumbnail { grid-row: 1 / 3; }
  .has-thumbnail .account-summary, .has-thumbnail .account-details { grid-column: 2; }
  .account-summary, .account-details { min-width: 0; }
  .account-summary p, .account-details p { margin: 4px 0; }
  .account-details .actions { margin-top: 8px; }
  .account-thumbnail-error { color: var(--error); font-size: 12px; }
  .account-thumbnail-failure { color: var(--error); font-size: 12px; padding: 4px; }
  .account-pagination { position: sticky; bottom: 0; border-top: 1px solid var(--border); background: var(--surface); padding: 12px 0; gap: 8px; z-index: 1; }
  .account-pagination > span { margin-right: auto; }
  .account-thumbnail { display: inline-flex; align-items: center; justify-content: center; width: 104px; height: 88px; overflow: hidden; border-radius: var(--radius); background: var(--card); }
  .account-thumbnail :global(img) { width: 100%; height: 100%; object-fit: contain; }
  .account-thumbnail-controls { margin: 10px 0; }
  .account-samples { border: 1px solid transparent; border-radius: var(--radius); padding: 12px; margin: 12px 0; background: var(--surface);  box-shadow: var(--inset); }
  .account-samples summary { cursor: pointer; font-size: 13px; }
  @media (max-width: 480px) {
    .account-mirror-list li { column-gap: 8px; }
    .account-mirror-list .has-thumbnail { grid-template-columns: 80px minmax(0, 1fr); }
    .account-thumbnail { width: 80px; height: 80px; }
  }
  @media (max-width: 360px) {
    .account-mirror-list .has-thumbnail { grid-template-columns: 56px minmax(0, 1fr); }
    .has-thumbnail .account-thumbnail { grid-row: 1; width: 56px; height: 56px; }
    .has-thumbnail .account-details { grid-column: 1 / -1; }
  }
</style>
