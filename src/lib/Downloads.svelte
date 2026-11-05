<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { invoke, supportsDesktopAction } from './desktop';
  import { mutationCount } from './mutation-receipt';
  import type { LocalInteger, DownloadTask, DownloadRecovery, DownloadActivity, DownloadHistoryReview, DownloadPreference, Mode, ConnectionPreference, ReopenedPost } from './contracts';
  import { downloadPreferenceLabel, validDownloadPreference, validDirectoryPreferences } from './download-preference';
  import { text } from './text';
  import { retryWithSavedPost } from './retry-post';
  import { nextSavedPostRequest } from './saved-post-request';
  import { revealPanelPage } from './panel-page';
  import { activityFor, activityDescription, canOpenDownload, canRetryDownload, retryVerification, validDownloadPage, downloadError, downloadStatus, recoverySummary, downloadFailureHint, validDownloadHistoryReview, downloadHistoryError, downloadTaskBefore, downloadFileName, sameDownloadTaskId } from './download-state';
  let { onclose, mode, connection, initialTask = null }: { onclose: () => void; mode: Mode; connection: ConnectionPreference; initialTask?: DownloadTask | null } = $props();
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
  let preference = $state<DownloadPreference | null>(null);
  let preferenceRevision = 0;
  async function loadPreference() {
    const current = ++preferenceRevision;
    try {
      const value = await invoke<unknown>('get_download_preference');
      if (!validDownloadPreference(value)) throw new Error('invalid_download_preference');
      if (!closed && current === preferenceRevision) {
        preference = value;
        if (error === text.downloadPreferenceReadFailed) error = '';
      }
    } catch { if (!closed && current === preferenceRevision) { preference = null; error = text.downloadPreferenceReadFailed; } }
  }
  async function changePreference(value: string) {
    if (blocked || closed || !validDownloadPreference(value)) return;
    let current = ++preferenceRevision;
    const origin=document.activeElement;
    busy = true; error = ''; notice = '';
    try {
      const saved = await invoke<unknown>('save_download_preference', {variant:value});
      if (saved !== value) throw new Error('invalid_download_preference');
      if (!closed && current === preferenceRevision) { preference = value; notice = text.downloadPreferenceSaved; }
    } catch {
      if (!closed && current === preferenceRevision) { preference = null; error = text.downloadPreferenceSaveFailed; await loadPreference(); ++current; }
    } finally { busy = false; await revealSettings(origin,()=>current===preferenceRevision); }
  }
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
  let busy = $state(false);
  let listLoading = $state(false);
  let activityKnown = $state(false);
  let historyReview = $state<DownloadHistoryReview | null>(null);
  const blocked = $derived(busy || historyReview !== null);
  // 读取失败时保留旧行供查看，但不能依据未确认的状态再次操作任务。
  const taskActionsBlocked = $derived(blocked || !listReady || !!listError || !activityKnown);
  let recovery = $state<DownloadRecovery | null>(null);
  let activity = $state<DownloadActivity[]>([]);
  let closed = false;
  let revision = 0, historyRevision = 0;
  let directoryRevision = 0;
  let lookupPending = false;
  let lookupGeneration = 0;
  async function revealSettings(origin:Element|null,current:()=>boolean) {
    const selector=error?'[data-status="download-operation-error"]':directoryError?'[data-status="download-directory-error"]'
      :notice?'[data-status="download-opened"]':'[data-status="download-directory"]';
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
      const [page, status, active] = await Promise.all([
        invoke<unknown>('get_download_tasks', { before: requestedBefore }),
        invoke<DownloadRecovery>('get_download_recovery').catch(() => null),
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
            await revealPanelPage(dialog, listError ? '[data-status="download-list-error"]' : targetFound ? `[data-download-id="${target?.taskId}"]` : '[data-status="download-target-missing"]', '[data-action="verify-download"]', origin, () => !closed && current === revision && !busy);
          }
          if (revealFirst) await revealPanelPage(dialog, '[data-status="download-list-error"], [data-status="download-list-empty"], [data-download-id]', '[data-action="verify-download"]', origin, () => !closed && current === revision && !busy && historyReview === null);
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
  onMount(() => {
    dialog.showModal(); void load(); void loadPreference();
    const current = ++directoryRevision;
    void readDirectory(current);
    const timer = setInterval(() => { void load(); }, 1000);
    return () => { closed = true; ++revision; ++directoryRevision; ++preferenceRevision; clearInterval(timer); if (lookupPending && lookupGeneration) void invoke('cancel_saved_post', {generation:lookupGeneration}).catch(() => {}); if (historyReview?.reviewId != null) void invoke('cancel_download_history_review', { reviewId: historyReview.reviewId }).catch(() => {}); };
  });
</script>
<dialog bind:this={dialog} class="download-panel" aria-labelledby="downloads-title" onclose={onclose}>
  <div class="panel-heading"><h2 id="downloads-title">{text.downloads}</h2><button data-action="close-downloads" aria-label={text.close} onclick={() => dialog.close()}>×</button></div>
  <details class="download-settings"><summary>{text.downloadSettings}</summary>
  <label>{text.downloadPreference}
    <select data-setting="download-preference" value={preference ?? 'preview'} disabled={blocked || preference === null} onchange={event => { void changePreference(event.currentTarget.value); }}>
      {#each ['preview','sample','jpeg','original'] as value}
        {#if validDownloadPreference(value)}<option value={value}>{downloadPreferenceLabel(value)}</option>{/if}
      {/each}
    </select>
  </label>
  {#if preference === null}<button data-action="reload-download-preference" disabled={blocked} onclick={() => { void loadPreference(); }}>{text.downloadPreferenceReload}</button>{/if}
  {#if !activityKnown}<p role="status">{text.downloadActivityUnknown}</p>{/if}
  <p class="notice" role="status" data-status="download-recovery">{recoverySummary(recovery)}</p>
  <p class="directory" tabindex="-1" data-status="download-directory">{text.downloadDirectory}：{directoryKnown ? directory : text.downloadDirectoryUnknown}</p>
  <button data-action="choose-download-directory" disabled={blocked} onclick={() => { void changeDirectory(); }}>{text.downloadChooseDirectory}</button>
  <button data-action="default-download-directory" disabled={blocked} onclick={() => { void changeDirectory(true); }}>{text.downloadDefaultDirectory}</button>
  <button data-action="remember-download-directory" aria-pressed={directoryKnown ? remembered : undefined} disabled={blocked || !directoryKnown || !external} onclick={() => { void rememberDirectory(); }}>{directoryKnown && remembered ? text.downloadForgetDirectory : text.downloadRememberDirectory}</button>
  <button data-action="open-download-directory" title={supportsDesktopAction('open_download_directory') ? text.downloadOpenDirectory : text.desktopActionPending} disabled={blocked || !directoryKnown || !supportsDesktopAction('open_download_directory')} onclick={() => { void openDirectory(); }}>{text.downloadOpenDirectory}</button>
  {#if !directoryKnown}<button data-action="reload-download-directory" disabled={blocked} onclick={() => { void reloadDirectory(); }}>{text.downloadDirectoryReload}</button>{/if}
  </details>
  {#if busy}<p role="status" data-status="download-operation-pending">{text.downloadWorking}</p>{/if}
  {#if directoryError}<p role="alert" tabindex="-1" class="error" data-status="download-directory-error">{directoryError}</p>{/if}
  {#if error}<p role="alert" tabindex="-1" class="error" data-status="download-operation-error">{error}</p>{/if}
  {#if listError}<p role="alert" tabindex="-1" class="error" data-status="download-list-error">{text.downloadListReadFailed} {listError}{listReady && items.length ? ` ${text.downloadListStale}` : ''}</p>{/if}
  {#if notice}<p role="status" tabindex="-1" data-status="download-opened">{notice}</p>{/if}
  {#if historyReview !== null}
    <section class="history-review" aria-labelledby="download-history-review-title" data-status="download-history-review">
      <h3 id="download-history-review-title" tabindex="-1">{text.downloadHistoryReviewTitle}</h3>
      <p>{text.downloadHistoryReviewHint}</p>
      <p>{text.downloadHistoryReviewCount}：{historyReview.items.length}</p>
      <ol>{#each historyReview.items as task (task.taskId)}<li data-history-review-id={task.taskId}><strong>{task.site} #{task.postId} · {task.variant} · {task.format.toUpperCase()}</strong><p class="directory">{task.destination}</p></li>{/each}</ol>
      <div class="actions"><button data-action="confirm-clear-download-history" disabled={busy} onclick={() => { void clearHistory(); }}>{text.downloadHistoryClear}</button><button data-action="cancel-clear-download-history" disabled={busy} onclick={() => { void cancelHistory(); }}>{text.downloadHistoryCancel}</button></div>
    </section>
  {:else}<button data-action="review-download-history" disabled={taskActionsBlocked || activity.length > 0} onclick={() => { void reviewHistory(); }}>{text.downloadHistoryReview}</button>{/if}
  {#if !listReady && !listError}<p role="status" data-status="download-list-loading">{text.loading}</p>{/if}
  {#if listReady && !listError && items.length === 0}<p tabindex="-1" data-status="download-list-empty">{text.downloadEmpty}</p>{/if}
  {#if targetOnPage && listReady && !listError && !targetFound}<p role="status" tabindex="-1" data-status="download-target-missing">{text.downloadTargetMissing} #{target?.taskId}</p>{/if}
  <ol class="download-task-list" aria-busy={busy || listLoading}>{#each items as task (task.taskId)}
    {@const progress = activityFor(task, activity)}
    <li data-download-id={task.taskId} data-download-target={targetFound && target !== null && sameDownloadTaskId(task.taskId,target.taskId) ? true : undefined}>
    <div class="download-heading"><span class="notice" data-download-task-label>{text.downloadTask} #{task.taskId}</span>
    <strong>{task.site} #{task.postId} · {task.variant==='original'?`${text.variantOriginal} · ${task.format.toUpperCase()}`:task.variant==='jpeg'?text.variantJpeg:task.variant==='sample'?text.variantSample:text.variantPreview}</strong><span data-download-state={task.state}>{downloadStatus(task)}</span></div>
    <p class="download-filename" data-download-filename>{downloadFileName(task.destination)}</p>
    <details data-download-location><summary>{text.downloadLocation}</summary><p class="directory">{task.destination}</p></details>
    {#if progress}<p class="notice" data-download-phase={progress.phase}>{activityDescription(progress)}</p>{/if}
    {#if task.errorCode}<p class="notice" data-download-error={task.errorCode}>{downloadFailureHint(task)}</p>{/if}
    <div class="download-task-actions"><button data-action="verify-download" disabled={taskActionsBlocked} onclick={() => act(task, 'verify')}>{text.downloadVerify}</button>
    {#if canRetryDownload(task)}<button data-action="retry-download" disabled={taskActionsBlocked || mode === 'offline'} onclick={() => { void retry(task); }}>{text.downloadRetry}</button>{/if}
    <button data-action="open-download-file" title={supportsDesktopAction('open_download_file') ? text.downloadOpenFile : text.desktopActionPending} disabled={taskActionsBlocked || !canOpenDownload(task) || !supportsDesktopAction('open_download_file')} onclick={() => act(task, 'open')}>{text.downloadOpenFile}</button>
    {#if task.state === 'transferring'}<button data-action="cancel-download" disabled={taskActionsBlocked} onclick={() => act(task, 'cancel')}>{text.downloadCancel}</button>{/if}</div>
  </li>{/each}</ol>
  <div class="actions"><button data-action="download-first-page" disabled={blocked || before === null} onclick={() => changePage(null)}>{text.downloadFirstPage}</button><button data-action="download-previous-page" disabled={blocked || cursors.length < 2} onclick={previousPage}>{text.previous}</button><button data-action="download-next-page" disabled={blocked || next === null || cursors.length >= 1000} onclick={() => changePage(next)}>{text.next}</button><button data-action="refresh-downloads" disabled={blocked || listLoading} onclick={() => { error = ''; void load(); }}>{text.refresh}</button></div>
</dialog>
<style>
  .download-panel { width: min(760px, calc(100vw - 32px)); max-height: 85vh; overflow: auto; }
  .panel-heading, .actions { display:flex; align-items:center; justify-content:space-between; gap:8px; flex-wrap:wrap; }
  .download-task-list { padding:0; list-style:none; } .download-task-list > li { margin:12px 0; padding:12px; border:1px solid var(--border); border-radius:var(--radius); }
  .history-review ol { padding-left:24px; } .history-review li { margin:16px 0; }
  .download-heading, .download-task-actions { display:flex; flex-wrap:wrap; align-items:center; gap:8px; }
  .download-heading strong { overflow-wrap:anywhere; }
  .download-heading [data-download-state] { font-weight:600; }
  .download-filename { overflow-wrap:anywhere; white-space:pre-wrap; font-weight:600; margin:6px 0; }
  details { margin:6px 0; font-size:0.85rem; }
  li[data-download-target] { outline: 2px solid var(--accent); outline-offset: 5px; border-radius: var(--radius); }
  .directory { overflow-wrap:anywhere; white-space:pre-wrap; font-size:0.85rem; } .notice { color:var(--muted); } .error { color:var(--error); }
  .history-review { border: 1px solid var(--border); padding: 12px; margin: 12px 0; }
  .history-review .actions { flex-wrap: wrap; justify-content: flex-start; }
</style>
