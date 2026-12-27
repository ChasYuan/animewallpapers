<script lang="ts">
  import StatusTone from './StatusTone.svelte';
  import { onMount, untrack } from 'svelte';
  import { invoke, supportsDesktopAction } from './desktop';
  import { mutationCount } from './mutation-receipt';
  import type { LocalInteger, DownloadTask, DownloadRecovery, DownloadActivity, DownloadHistoryReview, Mode, ConnectionPreference, ReopenedPost } from './contracts';
  import { downloadPreferenceLabel, validDirectoryPreferences } from './download-preference';
  import { text } from './text';
  import Icon from './Icon.svelte';
  import { retryWithSavedPost } from './retry-post';
  import { nextSavedPostRequest } from './saved-post-request';
  import { revealPanelPage } from './panel-page';
  import { activityFor, activityDescription, downloadPhaseLabel, formatDownloadBytes, canOpenDownload, canRetryDownload, retryVerification, validDownloadPage, downloadError, downloadStatus, recoverySummary, downloadFailureHint, validDownloadHistoryReview, downloadHistoryError, downloadTaskBefore, downloadFileName, sameDownloadTaskId } from './download-state';
  let { onclose, mode, connection, initialTask = null, onactivitychange }: { onclose: () => void; mode: Mode; connection: ConnectionPreference; initialTask?: DownloadTask | null; onactivitychange?: (active: boolean) => void } = $props();
  const target = untrack(() => initialTask);
  let initialLanding = target !== null;
  let dialog: HTMLDialogElement;
  let items = $state<DownloadTask[]>([]);
  let cursors = $state<(LocalInteger | null)[]>([downloadTaskBefore(target?.taskId ?? null)]);
  const before = $derived(cursors.at(-1) ?? null);
  let next = $state<LocalInteger | null>(null);
  let directory = $state('');
  let listReady = $state(false), listError = $state('');
  let listBefore: LocalInteger | null = null;
  const targetOnPage = $derived(target !== null && before === downloadTaskBefore(target.taskId));
  const targetFound = $derived(targetOnPage && items.some(task => target !== null && sameDownloadTaskId(task.taskId,target.taskId) && task.site === target.site && task.postId === target.postId && task.variant === target.variant));
  let remembered = $state(false);
  let external = $state(false);
  let directoryKnown = $state(false), directoryError = $state('');
  function directoryWriteError(cause: unknown): string {
    const failure = downloadError(cause);
    return failure === text.downloadDirectoryFailed || failure === text.downloadFailed ? text.downloadDirectoryWriteUnknown : failure;
  }
  async function readDirectory(current: number): Promise<boolean> {
    try {
      const path = await invoke<unknown>('get_download_directory');
      if (closed || current !== directoryRevision) return false;
      const preferences = await invoke<unknown>('get_download_directory_preferences');
      if (typeof path !== 'string' || !path || path.includes('\0') || !validDirectoryPreferences(preferences)) throw new Error('invalid_directory_preferences');
      if (closed || current !== directoryRevision) return false;
      directory = path; remembered = preferences.remembered; external = preferences.external; directoryKnown = true;
      directoryError = preferences.restoreError ? text.downloadDirectoryRestoreFailed : '';
      return true;
    } catch {
      if (!closed && current === directoryRevision) { directoryKnown = false; directoryError = text.downloadDirectoryReadFailed; }
      return false;
    }
  }
  async function reloadDirectory() {
    if (blocked || closed) return;
    const current = ++directoryRevision,origin=document.activeElement;
    busy = true; directoryKnown = false; directoryError = ''; error = ''; notice = '';
    try { await readDirectory(current); }
    finally { if (current === directoryRevision) { busy = false; await revealSettings(origin,()=>current===directoryRevision); } }
  }
  async function rememberDirectory() {
    if (blocked || closed || !directoryKnown || !external) return;
    const current = ++directoryRevision,origin=document.activeElement;
    const remember = !remembered;
    busy = true; error = ''; notice = ''; directoryKnown = false; directoryError = '';
    let acknowledged = false;
    try {
      await invoke('remember_download_directory', { remember }); acknowledged = true;
    } catch (cause) { if (!closed && current === directoryRevision) error = directoryWriteError(cause); }
    finally {
      const confirmed = !closed && current === directoryRevision && await readDirectory(current);
      if (!closed && current === directoryRevision) {
        if (acknowledged && confirmed) notice = remembered ? text.downloadDirectoryRemembered : text.downloadDirectoryForgotten;
        busy = false;
        await revealSettings(origin,()=>current===directoryRevision);
      }
    }
  }
  let error = $state('');
  let notice = $state('');
  let settingsOpen = $state(true);
  let busy = $state(false);
  let listLoading = $state(false);
  let activityKnown = $state(false);
  let historyReview = $state<DownloadHistoryReview | null>(null);
  const blocked = $derived(busy || historyReview !== null);
  // 读取失败时保留旧行供查看，但不能依据未确认的状态再次操作任务。
  const taskActionsBlocked = $derived(blocked || !listReady || !!listError || !activityKnown);
  let recovery = $state<DownloadRecovery | null>(null);
  const recoveryNotice = $derived(recoverySummary(recovery));
  const showRecoveryNotice = $derived(recoveryNotice === text.downloadRecoveryUnavailable || recovery?.running === true || recovery?.incomplete === true);
  let activity = $state<DownloadActivity[]>([]);
  let closed = false;
  let revision = 0, historyRevision = 0;
  let directoryRevision = 0;
  let lookupPending = false;
  let lookupGeneration = 0;
  async function revealSettings(origin:Element|null,current:()=>boolean) {
    const selector=error?'[data-status="download-operation-error"]':directoryError?'[data-status="download-directory-error"]'
      :notice?'[data-status="download-opened"]':'[data-status="download-directory"]';
    if (selector === '[data-status="download-directory"]') settingsOpen = true;
    await revealPanelPage(dialog,selector,'button',origin,()=>!closed&&!busy&&current());
  }
  function invalidateListRead() {
    ++historyRevision;
    listLoading = false;
    return ++revision;
  }
  async function load(revealFirst = false) {
    if (busy || listLoading || closed || historyReview !== null) return;
    const origin = document.activeElement;
    const current = ++revision;
    const requestedBefore = before;
    if (listBefore !== requestedBefore) { listReady = false; listError = ''; items = []; next = null; listBefore = requestedBefore; }
    listLoading = true;
    try {
      const shouldCheckRecovery = recovery === null || recovery.running;
      const [page, status, active] = await Promise.all([
        invoke<unknown>('get_download_tasks', { before: requestedBefore }),
        shouldCheckRecovery ? invoke<DownloadRecovery>('get_download_recovery').catch(() => null) : Promise.resolve(recovery),
        invoke<DownloadActivity[]>('get_download_activity').catch(() => null),
      ]);
      if (!validDownloadPage(page,requestedBefore)) throw {code:'download_list_invalid'};
      if (!closed && current === revision) { items = page.items; next = page.nextBefore; recovery = status; activityKnown = active !== null; activity = active ?? []; listReady = true; listError = ''; }
    } catch (cause) { if (!closed && current === revision) listError = downloadError(cause); }
    finally {
      if (current === revision) {
        try {
          if (initialLanding) {
            initialLanding = false;
            await revealPanelPage(dialog, listError ? '[data-status="download-list-error"]' : targetFound ? `[data-download-id="${target?.taskId}"]` : '[data-status="download-target-missing"]', '[data-download-primary]:not(:disabled)', origin, () => !closed && current === revision && !busy);
          }
          if (revealFirst) await revealPanelPage(dialog, '[data-status="download-list-error"], [data-status="download-list-empty"], [data-download-id]', '[data-download-primary]:not(:disabled)', origin, () => !closed && current === revision && !busy && historyReview === null);
        } finally {
          // 明确落点完成后再开放轮询；否则同页后台读会在布局帧间隙换代，取消用户翻页的焦点恢复。
          if (current === revision) listLoading = false;
        }
      }
    }
  }
  function changePage(value: LocalInteger | null) {
    if (blocked || closed || value !== null && (value !== next || cursors.length >= 1000)) return;
    invalidateListRead();
    cursors = value === null ? [null] : [...cursors, value];
    void load(true);
  }
  function previousPage() {
    if (blocked || closed || cursors.length < 2) return;
    invalidateListRead();
    cursors = cursors.slice(0, -1);
    void load(true);
  }
  async function reviewHistory() {
    if (taskActionsBlocked || closed) return;
    busy = true; error = ''; notice = '';
    const current = invalidateListRead();
    const historyRequest = historyRevision, origin = document.activeElement;
    try {
      const review = await invoke<DownloadHistoryReview>('review_download_history', { before });
      if (closed || current !== revision) {
        if (review.reviewId !== null) void invoke('cancel_download_history_review', { reviewId: review.reviewId }).catch(() => {});
        return;
      }
      if (!validDownloadHistoryReview(review)) { error = text.downloadHistoryStale; return; }
      if (review.items.length === 0) notice = text.downloadHistoryEmpty;
      else historyReview = review;
    } catch (cause) { if (!closed && current === revision) error = downloadHistoryError(cause, 'review'); }
    finally { if (current === revision) { busy = false; await revealHistory(origin, historyRequest, 'review'); } }
  }
  async function revealHistory(origin: Element | null, request: number, kind: 'review' | 'cancel' | 'result') {
    const reviewing = kind === 'review' && historyReview !== null;
    const selector = reviewing ? '[data-status="download-history-review"]'
      : kind === 'cancel' ? '[data-status="download-operation-error"], [data-status="download-list-error"], [data-action="review-download-history"]:not(:disabled)'
      : '[data-status="download-operation-error"], [data-status="download-list-error"], [data-status="download-opened"]';
    await revealPanelPage(dialog, selector, reviewing ? 'h3' : 'button', origin,
      () => !closed && !busy && historyRevision === request);
  }
  async function cancelHistory() {
    if (busy || historyReview === null) return;
    const reviewId = historyReview.reviewId;
    invalidateListRead();
    const current = historyRevision, origin = document.activeElement;
    busy = true;
    historyReview = null;
    if (reviewId !== null) await invoke('cancel_download_history_review', { reviewId }).catch(() => {});
    if (!closed && current === historyRevision) {
      busy = false; await load(); await revealHistory(origin, current, 'cancel');
    }
  }
  async function clearHistory() {
    if (busy || closed || historyReview?.reviewId == null) return;
    const reviewId = historyReview.reviewId, reviewedCount = historyReview.items.length;
    invalidateListRead();
    const current = historyRevision, origin = document.activeElement;
    busy = true; error = ''; notice = '';
    try {
      const count = mutationCount(await invoke<unknown>('clear_download_history', { reviewId }), reviewedCount);
      if (count === null) throw new Error('download_history_receipt_invalid');
      if (!closed) {
        notice = `${text.downloadHistoryCleared}${count}`; cursors = [null];
        // 清理已成功，下一次读取失败也不能继续显示已删除的任务快照。
        items = []; next = null; listReady = false; listError = '';
      }
    } catch (cause) { if (!closed) error = downloadHistoryError(cause, 'clear'); }
    finally { historyReview = null; busy = false; if (!closed && current === historyRevision) { await load(); await revealHistory(origin, current, 'result'); } }
  }
  async function act(task: DownloadTask, action: 'verify' | 'cancel' | 'open') {
    if (taskActionsBlocked || closed) return;
    const current = invalidateListRead();
    const request = historyRevision, origin = document.activeElement;
    busy = true; error = ''; notice = '';
    try {
      await invoke(action === 'verify' ? 'verify_download' : action === 'cancel' ? 'cancel_download' : 'open_download_file', { taskId: task.taskId });
      if (!closed && current === revision) notice = `${task.site} #${task.postId} · ${action === 'open' ? text.downloadOpened : action === 'verify' ? text.downloadVerified : text.downloadCancelRequested}`;
    }
    catch (cause) { if (!closed && current === revision) error = downloadError(cause); }
    finally {
      if (current === revision) {
        busy = false;
        if (!closed) { await load(); await revealHistory(origin, request, 'result'); }
      }
    }
  }
  async function retry(task: DownloadTask) {
    if (taskActionsBlocked || closed || mode === 'offline' || !canRetryDownload(task)) return;
    busy = true; error = ''; notice = '';
    const current = invalidateListRead();
    const request = historyRevision, origin = document.activeElement;
    try {
      const checked = await invoke<unknown>('verify_download', { taskId: task.taskId });
      if (closed || current !== revision) return;
      const verification=retryVerification(task,checked);
      if (verification==='invalid') { error=text.downloadVerificationMismatch; return; }
      if (verification!=='missing') { notice = text.downloadRetryUnavailable; return; }
      lookupPending = true;
      lookupGeneration = nextSavedPostRequest();
      const requestGeneration = lookupGeneration;
      const submitted = await retryWithSavedPost(
        async () => {
          try { return (await invoke<ReopenedPost>('reopen_saved_post', { key: { site: task.site, postId: task.postId }, mode, connection, generation:requestGeneration })).post.previewToken; }
          finally { lookupPending = false; }
        },
        () => !closed && current === revision,
        token => invoke<DownloadTask>('retry_download', { taskId: task.taskId, token }),
        token => invoke('release_saved_post', { token }),
      );
      if (submitted && !closed && current === revision) { cursors = [null]; notice = text.downloadRetryQueued; }
    } catch (cause) { if (!closed && current === revision) error = downloadError(cause); }
    finally {
      lookupPending = false;
      if (current === revision) {
        busy = false;
        if (!closed) { await load(); await revealHistory(origin, request, 'result'); }
      }
    }
  }
  async function openDirectory() {
    if (blocked || closed) return;
    const current=directoryRevision,origin=document.activeElement;
    busy = true; error = ''; notice = '';
    try { await invoke('open_download_directory'); if (!closed) notice = text.downloadOpened; }
    catch (cause) { if (!closed) error = downloadError(cause); }
    finally { busy = false; await revealSettings(origin,()=>current===directoryRevision); }
  }
  async function changeDirectory(useDefault = false) {
    if (blocked || closed) return;
    busy = true; error = ''; notice = '';
    const current = ++directoryRevision,origin=document.activeElement;
    directoryKnown = false; directoryError = '';
    let changed = false;
    try {
      const selected = await invoke<string | null>(useDefault ? 'use_default_download_directory' : 'choose_download_directory');
      changed = selected !== null;
    } catch (cause) { if (!closed && current === directoryRevision) error = directoryWriteError(cause); }
    finally {
      const confirmed = !closed && current === directoryRevision && await readDirectory(current);
      if (!closed && current === directoryRevision) {
        if (changed && confirmed) notice = text.downloadDirectorySelected;
        busy = false;
        await revealSettings(origin,()=>current===directoryRevision);
      }
    }
  }
  $effect(() => {
    if (listReady) onactivitychange?.(activity.length > 0 || items.some(item => item.state === 'transferring' || item.state === 'pending'));
  });
  onMount(() => {
    dialog.showModal(); void load();
    const current = ++directoryRevision;
    void readDirectory(current);
    const timer = setInterval(() => {
      if (listError) return;
      if (activity.length > 0 || recovery?.running === true || (listReady && !activityKnown) || items.some(item => item.state === 'transferring' || item.state === 'pending')) void load();
    }, 1000);
    return () => { closed = true; ++revision; ++directoryRevision; clearInterval(timer); if (lookupPending && lookupGeneration) void invoke('cancel_saved_post', {generation:lookupGeneration}).catch(() => {}); if (historyReview?.reviewId != null) void invoke('cancel_download_history_review', { reviewId: historyReview.reviewId }).catch(() => {}); };
  });
</script>
<dialog bind:this={dialog} class="download-panel" aria-labelledby="downloads-title" onclose={onclose}>
  <div class="panel-heading">
    <div class="download-title">
      <h2 id="downloads-title"><Icon name="download" />{text.downloads}</h2>
      {#if listReady}<span class="notice">{text.downloadCurrentPage} · {items.length}</span>{/if}
    </div>
    <div class="heading-actions">
      <button class="circle-button" data-action="refresh-downloads" aria-label={text.refresh} title={text.refresh} disabled={blocked || listLoading} onclick={() => { error = ''; void load(); }}><Icon name="refresh" size={18} /></button>
      <button class="circle-button" data-action="close-downloads" aria-label={text.close} title={text.close} onclick={() => dialog.close()}><Icon name="close" size={18} /></button>
    </div>
  </div>
  <div class="download-toolbar">
  <details bind:open={settingsOpen} class="download-settings"><summary><span>{text.downloadSettings}</span><span class="settings-preview" title={directoryKnown ? directory : text.downloadDirectoryUnknown}>{directoryKnown ? external ? downloadFileName(directory) : text.downloadAppDirectory : text.downloadDirectoryUnknown}</span></summary><div class="download-settings-body">
  <p class="directory" tabindex="-1" data-status="download-directory">{text.downloadDirectory}：{directoryKnown ? directory : text.downloadDirectoryUnknown}</p>
  <div class="actions">
  <button data-action="choose-download-directory" disabled={blocked} onclick={() => { void changeDirectory(); }}>{text.downloadChooseDirectory}</button>
  <button data-action="default-download-directory" disabled={blocked} onclick={() => { void changeDirectory(true); }}>{text.downloadDefaultDirectory}</button>
  <button data-action="remember-download-directory" aria-pressed={directoryKnown ? remembered : undefined} disabled={blocked || !directoryKnown || !external} onclick={() => { void rememberDirectory(); }}>{directoryKnown && remembered ? text.downloadForgetDirectory : text.downloadRememberDirectory}</button>
  <button data-action="open-download-directory" title={supportsDesktopAction('open_download_directory') ? text.downloadOpenDirectory : text.desktopActionPending} disabled={blocked || !directoryKnown || !supportsDesktopAction('open_download_directory')} onclick={() => { void openDirectory(); }}>{text.downloadOpenDirectory}</button>
  {#if !directoryKnown}<button data-action="reload-download-directory" disabled={blocked} onclick={() => { void reloadDirectory(); }}>{text.downloadDirectoryReload}</button>{/if}
  </div>
  <details class="download-notes">
    <summary>{text.downloadNotes}</summary>
    {#if !showRecoveryNotice}<p class="notice" data-status="download-recovery">{recoveryNotice}</p>{/if}
    <p class="notice">{text.downloadProgressHint}</p><p class="notice">{text.downloadHistoryHint}</p>
  </details>
  </div></details>

  </div>
  {#if listReady && !activityKnown}<p class="notice" role="status" data-status="download-activity-unknown"><StatusTone kind="warning" label={text.downloadActivityUnknown} /></p>{/if}
  {#if showRecoveryNotice && listReady}<p class="notice" role="status" data-status="download-recovery"><StatusTone showLabel kind={recovery?.running ? 'busy' : 'warning'} label={recoveryNotice} /></p>{/if}
  {#if busy}<p role="status" data-status="download-operation-pending"><StatusTone label={text.downloadWorking} /></p>{/if}
  {#if directoryError}<p role="alert" tabindex="-1" class="error" data-status="download-directory-error">{directoryError}</p>{/if}
  {#if error}<p role="alert" tabindex="-1" class="error" data-status="download-operation-error">{error}</p>{/if}
  {#if listError}<p role="alert" tabindex="-1" class="error" data-status="download-list-error">{text.downloadListReadFailed} {listError}{listReady && items.length ? ` ${text.downloadListStale}` : ''}</p>{/if}
  {#if notice}<p role="status" tabindex="-1" data-status="download-opened"><StatusTone showLabel kind="info" label={notice} /></p>{/if}
  {#if historyReview !== null}
    <section class="history-review" aria-labelledby="download-history-review-title" data-status="download-history-review">
      <h3 id="download-history-review-title" tabindex="-1">{text.downloadHistoryReviewTitle}</h3>
      <p>{text.downloadHistoryReviewHint}</p>
      <p>{text.downloadHistoryReviewCount}：{historyReview.items.length}</p>
      <ol>{#each historyReview.items as task (task.taskId)}<li data-history-review-id={task.taskId}><strong>{task.site} #{task.postId} · {task.variant} · {task.format.toUpperCase()}</strong><p class="directory">{task.destination}</p></li>{/each}</ol>
      <div class="actions"><button class="danger-button" data-action="confirm-clear-download-history" disabled={busy} onclick={() => { void clearHistory(); }}>{text.downloadHistoryClear}</button><button data-action="cancel-clear-download-history" disabled={busy} onclick={() => { void cancelHistory(); }}>{text.downloadHistoryCancel}</button></div>
    </section>
  {/if}
  {#if !listReady && !listError}<p role="status" data-status="download-list-loading"><StatusTone label={text.loading} /></p>{/if}
  {#if listReady && !listError && items.length === 0}<p class="panel-empty" tabindex="-1" data-status="download-list-empty">{text.downloadEmpty}</p>{/if}
  {#if targetOnPage && listReady && !listError && !targetFound}<p role="status" tabindex="-1" data-status="download-target-missing">{text.downloadTargetMissing} #{target?.taskId}</p>{/if}
  <ol class="download-task-list" aria-busy={busy || listLoading}>{#each items as task (task.taskId)}
    {@const progress = activityFor(task, activity)}
    <li tabindex="-1" data-download-id={task.taskId} data-download-target={targetFound && target !== null && sameDownloadTaskId(task.taskId,target.taskId) ? true : undefined}>
      <div class="download-task-main">
        <p class="download-filename" data-download-filename title={downloadFileName(task.destination)}>{downloadFileName(task.destination)}</p>
        <div class="download-meta"><span>{task.site === 'yandere' ? 'Yande.re' : 'Konachan'} #{task.postId}</span><span>{downloadPreferenceLabel(task.variant)} · {task.format.toUpperCase()}</span>{#if task.expectedBytes > 0 && !progress}<span>{formatDownloadBytes(task.expectedBytes)}</span>{/if}{#if task.width && task.height}<span>{task.width} × {task.height}</span>{/if}

        </div>

      </div>
      <div class="download-task-status">
        <span class="download-state" data-download-state={task.state} data-needs-verification={task.needsVerification}>
          <StatusTone showLabel kind={progress?.cancelRequested ? 'busy' : task.state === 'transferring' ? 'transfer' : task.needsVerification || task.state === 'failed' ? 'warning' : task.state === 'completed' ? 'success' : task.state === 'pending' ? 'info' : 'paused'}
            label={progress?.cancelRequested ? text.downloadCancellingShort : progress ? downloadPhaseLabel(progress) : task.needsVerification ? text.downloadNeedsVerification : downloadStatus(task)} />
        </span>
        {#if progress}
          <div class="download-progress" data-download-phase={progress.phase}>
            <span class="progress-bytes">{formatDownloadBytes(progress.phase === 'writing' ? progress.writtenBytes : progress.receivedBytes)}{progress.totalBytes !== null ? ` / ${formatDownloadBytes(progress.totalBytes)}` : ''}</span>
            {#if progress.totalBytes !== null}<progress aria-label={activityDescription(progress)} max={progress.totalBytes} value={progress.phase === 'writing' ? progress.writtenBytes : progress.receivedBytes}></progress>{:else}<StatusTone label={activityDescription(progress)} stretch />{/if}
          </div>
        {/if}</div>
      <div class="download-task-side">
        <div class="download-task-actions">
          {#if task.state === 'transferring'}<button data-download-primary data-action="cancel-download" disabled={taskActionsBlocked} onclick={() => act(task, 'cancel')}>{text.downloadCancelShort}</button>
          {:else if canOpenDownload(task)}<button data-download-primary data-action="open-download-file" title={supportsDesktopAction('open_download_file') ? text.downloadOpenFile : text.desktopActionPending} disabled={taskActionsBlocked || !supportsDesktopAction('open_download_file')} onclick={() => act(task, 'open')}>{text.downloadOpenShort}</button>
          {:else if canRetryDownload(task)}<button data-download-primary data-action="retry-download" title={text.downloadRetry} disabled={taskActionsBlocked || mode === 'offline'} onclick={() => { void retry(task); }}>{text.downloadRetryShort}</button>
          {:else}<button data-download-primary data-action="verify-download" disabled={taskActionsBlocked} onclick={() => act(task, 'verify')}>{text.downloadVerifyShort}</button>{/if}
        </div>
      </div>
      <details class="download-details" data-download-location><summary>{text.downloadDetails}</summary>
        <p class="notice" data-download-task-label>{text.downloadTask} #{task.taskId}</p><p class="directory">{task.destination}</p>
        {#if task.state === 'transferring' || canOpenDownload(task) || canRetryDownload(task)}<button data-action="verify-download" disabled={taskActionsBlocked} onclick={() => act(task, 'verify')}>{text.downloadVerify}</button>{/if}
      </details>
      {#if task.errorCode}<p class="download-error-hint notice" data-download-error={task.errorCode}>{downloadFailureHint(task)}</p>{/if}

  </li>{/each}</ol>
  <nav class="download-pagination" aria-label={text.downloads}><span class="notice">{text.downloadPageNumber} {cursors.length}</span><div class="actions"><button data-action="download-first-page" disabled={blocked || before === null} onclick={() => changePage(null)}>{text.downloadFirstPage}</button><button data-action="download-previous-page" disabled={blocked || cursors.length < 2} onclick={previousPage}>{text.previous}</button><button data-action="download-next-page" disabled={blocked || next === null || cursors.length >= 1000} onclick={() => changePage(next)}>{text.next}</button></div>  {#if historyReview === null}<button class="history-cleanup" data-action="review-download-history" disabled={taskActionsBlocked || activity.length > 0} onclick={() => { void reviewHistory(); }}>{text.downloadHistoryReview}</button>{/if}</nav>
</dialog>
<style>
  .download-panel { width: min(1120px, calc(100vw - 32px)); max-height: 85dvh; overflow: auto; padding: 20px; }
  .panel-heading, .download-title, .heading-actions, .actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .panel-heading { justify-content: space-between; margin-bottom: 16px; padding-bottom: 16px; border-bottom: 1px solid var(--border); }
  .download-title h2 { display: flex; align-items: center; gap: 10px; font-size: 20px; }
  .heading-actions { flex-wrap: nowrap; }
  .download-panel button { min-height: 30px; padding: 4px 10px; font-size: 12px; }
  .heading-actions .circle-button { padding: 0; }
  .download-toolbar { display: flex; align-items: flex-start; gap: 8px; padding-bottom: 10px; border-bottom: 1px solid var(--border); }
  .download-settings { flex: 1; min-width: 0; padding: 0; margin: 0; border: 0; }
  .download-settings > summary { display: list-item; padding: 5px 8px; font-size: 12px; color: var(--ink); cursor: pointer; }
  .settings-preview { display: inline-block; max-width: 260px; margin-left: 8px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; vertical-align: bottom; color: var(--muted); }
  .download-settings[open] > summary { margin-bottom: 8px; }
  .download-settings-body { display: grid; gap: 10px; padding: 12px; border-radius: var(--radius); background: var(--card); }
  .download-settings-body p { margin: 0; }
  .download-notes { font-size: 12px; }
  .download-notes summary { width: fit-content; color: var(--muted); }
  .download-notes p { margin-top: 8px; }
  .history-cleanup { flex-shrink: 0; }
  .download-task-list { padding: 0; margin: 0; list-style: none; }
  .download-task-list > li { display: grid; grid-template-columns: minmax(0, 1fr) minmax(160px, .55fr) 88px 64px; gap: 4px 12px; min-height: 88px; align-items: center; padding: 14px 8px; margin: 0; border: 0; border-bottom: 1px solid var(--border); border-radius: var(--radius); transition: background-color var(--motion-fast) var(--ease-out); }
  .download-task-list > li:hover { background: color-mix(in srgb, var(--hover) 68%, transparent); }
  .download-task-main { min-width: 0; }
  .download-filename { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 14px; font-weight: 600; margin: 0 0 4px; }
  .download-meta { display: flex; gap: 2px 10px; flex-wrap: wrap; margin: 0; color: var(--muted); font-size: 12px; font-variant-numeric: tabular-nums; }
  .download-meta span { white-space: nowrap; }
  .download-task-side, .download-task-status, .download-details { align-self: center; }
  .download-state { flex-shrink: 0; }
  .download-task-actions { display: flex; gap: 6px; }
  .download-task-actions button { background: var(--selected); border-color: transparent; color: var(--accent); }
  .download-progress { display: flex; flex-direction: column; align-items: stretch; gap: 8px; margin-top: 6px; font-size: 11px; color: var(--muted); }
  .progress-bytes { order: -1; flex-shrink: 0; font-variant-numeric: tabular-nums; }
  .download-progress progress { min-width: 36px; width: 100%; height: 8px; }
  .download-error-hint { grid-column: 1 / -1; margin: 2px 0; font-size: 12px; }
  .download-details { min-width: 0; margin: 0; font-size: 11px; }
  .download-details[open] { grid-column: 1 / -1; padding: 8px; background: var(--surface);  box-shadow: var(--inset); }
  .download-details summary { cursor: pointer; width: fit-content; color: var(--muted); }
  .download-details p { margin: 6px 0; }
  .directory { overflow-wrap: anywhere; white-space: pre-wrap; font-size: 12px; }
  li[data-download-target] { outline: 2px solid var(--accent); outline-offset: 3px; border-radius: var(--radius); }
  .download-pagination { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 8px; padding-top: 12px; }
  .history-review { padding: 12px; margin: 12px 0; border: 1px solid transparent; border-radius: var(--radius); background: var(--surface);  box-shadow: var(--inset); }
  .history-review h3 { font-size: 14px; margin: 0 0 8px; }
  .history-review p { margin: 6px 0; font-size: 12px; }
  .history-review ol { padding-left: 24px; max-height: 220px; overflow: auto; overscroll-behavior: contain; }
  .history-review li { margin: 8px 0; font-size: 12px; }
  @media (max-width: 700px) {
    .download-panel { padding: 14px; }
    .download-toolbar { flex-wrap: wrap; }
    .download-settings { flex-basis: 100%; }
    .settings-preview { max-width: 170px; }
    .download-task-list > li { grid-template-columns: minmax(0, 1fr) auto; gap: 8px; }
    .download-task-status { grid-column: 1; grid-row: 2; }
    .download-task-side { grid-column: 2; grid-row: 1; }
    .download-meta { gap: 2px 6px; }
  }
</style>
