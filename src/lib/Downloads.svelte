<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import type { DownloadTask, DownloadPage, DownloadRecovery, DownloadActivity, DownloadHistoryReview, Mode, ConnectionPreference, ReopenedPost } from './contracts';
  import { text } from './text';
  import { activityFor, activityDescription, canOpenDownload, canRetryDownload, retryFileMissing, downloadError, downloadStatus, recoverySummary, downloadFailureHint, validDownloadHistoryReview, downloadHistoryError } from './download-state';
  let { onclose, mode, connection }: { onclose: () => void; mode: Mode; connection: ConnectionPreference } = $props();
  let dialog: HTMLDialogElement;
  let items = $state<DownloadTask[]>([]);
  let before = $state<number | null>(null);
  let next = $state<number | null>(null);
  let directory = $state('');
  let remembered = $state(false);
  let external = $state(false);
  type DirectoryPreferences = { remembered: boolean; external: boolean; restoreError: string | null };
  async function refreshDirectoryPreferences() {
    const preferences = await invoke<DirectoryPreferences>('get_download_directory_preferences');
    if (closed) return;
    remembered = preferences.remembered; external = preferences.external;
    if (preferences.restoreError) error = text.downloadDirectoryRestoreFailed;
  }
  async function rememberDirectory() {
    if (busy || closed) return;
    busy = true; error = ''; notice = '';
    try {
      await invoke('remember_download_directory', { remember: !remembered });
      if (!closed) { await refreshDirectoryPreferences(); notice = remembered ? text.downloadDirectoryRemembered : text.downloadDirectoryForgotten; }
    } catch (cause) { if (!closed) error = downloadError(cause); }
    finally { busy = false; }
  }
  let error = $state('');
  let notice = $state('');
  let busy = $state(false);
  let historyReview = $state<DownloadHistoryReview | null>(null);
  const blocked = $derived(busy || historyReview !== null);
  let recovery = $state<DownloadRecovery | null>(null);
  let activity = $state<DownloadActivity[]>([]);
  let closed = false;
  let revision = 0;
  let directoryRevision = 0;
  let lookupPending = false;
  async function load() {
    if (busy || closed || historyReview !== null) return;
    const current = ++revision;
    busy = true;
    try {
      const [page, status, active] = await Promise.all([
        invoke<DownloadPage>('get_download_tasks', { before }),
        invoke<DownloadRecovery>('get_download_recovery').catch(() => null),
        invoke<DownloadActivity[]>('get_download_activity').catch(() => []),
      ]);
      if (!closed && current === revision) { items = page.items; next = page.nextBefore; recovery = status; activity = active; }
    } catch (cause) { if (!closed && current === revision) error = downloadError(cause); }
    finally { if (current === revision) busy = false; }
  }
  async function reviewHistory() {
    if (blocked || closed) return;
    busy = true; error = ''; notice = '';
    const current = ++revision;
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
    finally { if (current === revision) busy = false; }
  }
  async function cancelHistory() {
    if (busy || historyReview === null) return;
    const reviewId = historyReview.reviewId;
    historyReview = null;
    if (reviewId !== null) await invoke('cancel_download_history_review', { reviewId }).catch(() => {});
    if (!closed) await load();
  }
  async function clearHistory() {
    if (busy || closed || historyReview?.reviewId == null) return;
    const reviewId = historyReview.reviewId;
    busy = true; error = ''; notice = '';
    try {
      const count = await invoke<number>('clear_download_history', { reviewId });
      if (!closed) { notice = `${text.downloadHistoryCleared}${count}`; before = null; }
    } catch (cause) { if (!closed) error = downloadHistoryError(cause, 'clear'); }
    finally { historyReview = null; busy = false; if (!closed) await load(); }
  }
  async function act(task: DownloadTask, action: 'verify' | 'cancel' | 'open') {
    if (busy) return;
    busy = true; error = ''; notice = '';
    try { await invoke(action === 'verify' ? 'verify_download' : action === 'cancel' ? 'cancel_download' : 'open_download_file', { taskId: task.taskId }); if (!closed && action === 'open') notice = text.downloadOpened; }
    catch (cause) { if (!closed) error = downloadError(cause); }
    finally { busy = false; if (!closed) await load(); }
  }
  async function retry(task: DownloadTask) {
    if (busy || closed || mode === 'offline' || !canRetryDownload(task)) return;
    busy = true; error = ''; notice = '';
    const current = ++revision;
    try {
      const checked = await invoke<DownloadTask>('verify_download', { taskId: task.taskId });
      if (closed || current !== revision) return;
      if (!retryFileMissing(checked)) { notice = text.downloadRetryUnavailable; return; }
      lookupPending = true;
      const result = await invoke<ReopenedPost>('reopen_saved_post', { key: { site: task.site, postId: task.postId }, mode, connection });
      lookupPending = false;
      if (closed || current !== revision) return;
      await invoke<DownloadTask>('retry_download', { taskId: task.taskId, token: result.post.previewToken });
      if (!closed && current === revision) { before = null; notice = text.downloadRetryQueued; }
    } catch (cause) { if (!closed && current === revision) error = downloadError(cause); }
    finally { lookupPending = false; if (current === revision) { busy = false; if (!closed) await load(); } }
  }
  async function openDirectory() {
    if (busy || closed) return;
    busy = true; error = ''; notice = '';
    try { await invoke('open_download_directory'); if (!closed) notice = text.downloadOpened; }
    catch (cause) { if (!closed) error = downloadError(cause); }
    finally { busy = false; }
  }
  async function changeDirectory(useDefault = false) {
    if (busy || closed) return;
    busy = true; error = ''; notice = '';
    const current = ++directoryRevision;
    try {
      const selected = await invoke<string | null>(useDefault ? 'use_default_download_directory' : 'choose_download_directory');
      if (!closed && current === directoryRevision && selected !== null) {
        directory = selected; notice = text.downloadDirectorySelected;
        await refreshDirectoryPreferences();
      }
    } catch (cause) { if (!closed && current === directoryRevision) error = downloadError(cause); }
    finally { if (current === directoryRevision) busy = false; }
  }
  onMount(() => {
    dialog.showModal(); void load();
    const current = ++directoryRevision;
    void invoke<string>('get_download_directory').then(async value => { if (!closed && current === directoryRevision) { directory = value; await refreshDirectoryPreferences(); } }).catch(cause => { if (!closed && current === directoryRevision) error = downloadError(cause); });
    const timer = setInterval(() => { void load(); }, 1000);
    return () => { closed = true; ++revision; ++directoryRevision; clearInterval(timer); if (lookupPending) void invoke('cancel_saved_post').catch(() => {}); if (historyReview?.reviewId != null) void invoke('cancel_download_history_review', { reviewId: historyReview.reviewId }).catch(() => {}); };
  });
</script>
<dialog bind:this={dialog} class="download-panel" aria-labelledby="downloads-title" onclose={onclose}>
  <div class="panel-heading"><h2 id="downloads-title">{text.downloads}</h2><button data-action="close-downloads" aria-label={text.close} onclick={() => dialog.close()}>×</button></div>
  <p class="notice">{text.previewSaveHint}</p><p class="notice">{text.downloadHistoryHint}</p>
  <p class="notice" role="status" data-status="download-recovery">{recoverySummary(recovery)}</p>
  <p class="notice">{text.downloadRecoveryHint}</p>
  <p class="notice">{text.downloadProgressHint}</p>
  <p class="directory">{text.downloadDirectory}：{directory}</p>
  <p class="notice">{text.downloadDirectoryHint}</p>
  <button data-action="choose-download-directory" disabled={blocked} onclick={() => { void changeDirectory(); }}>{text.downloadChooseDirectory}</button>
  <button data-action="default-download-directory" disabled={blocked} onclick={() => { void changeDirectory(true); }}>{text.downloadDefaultDirectory}</button>
  <button data-action="remember-download-directory" aria-pressed={remembered} disabled={blocked || !external} onclick={() => { void rememberDirectory(); }}>{remembered ? text.downloadForgetDirectory : text.downloadRememberDirectory}</button>
  <button data-action="open-download-directory" disabled={blocked || !directory} onclick={() => { void openDirectory(); }}>{text.downloadOpenDirectory}</button>
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if notice}<p role="status" data-status="download-opened">{notice}</p>{/if}
  {#if historyReview !== null}
    <section class="history-review" aria-labelledby="download-history-review-title" data-status="download-history-review">
      <h3 id="download-history-review-title">{text.downloadHistoryReviewTitle}</h3>
      <p>{text.downloadHistoryReviewHint}</p>
      <p>{text.downloadHistoryReviewCount}：{historyReview.items.length}</p>
      <ol>{#each historyReview.items as task (task.taskId)}<li data-history-review-id={task.taskId}><strong>{task.site} #{task.postId} · {task.variant} · {task.format.toUpperCase()}</strong><p class="directory">{task.destination}</p></li>{/each}</ol>
      <div class="actions"><button data-action="confirm-clear-download-history" disabled={busy} onclick={() => { void clearHistory(); }}>{text.downloadHistoryClear}</button><button data-action="cancel-clear-download-history" disabled={busy} onclick={() => { void cancelHistory(); }}>{text.downloadHistoryCancel}</button></div>
    </section>
  {:else}<button data-action="review-download-history" disabled={blocked || activity.length > 0} onclick={() => { void reviewHistory(); }}>{text.downloadHistoryReview}</button>{/if}
  {#if items.length === 0}<p>{text.downloadEmpty}</p>{/if}
  <ol>{#each items as task (task.taskId)}
    {@const progress = activityFor(task, activity)}
    <li data-download-id={task.taskId}>
    <strong>{task.site} #{task.postId} · {task.variant==='original'?`${text.variantOriginal} · ${task.format.toUpperCase()}`:task.variant==='jpeg'?text.variantJpeg:task.variant==='sample'?text.variantSample:text.variantPreview}</strong><span data-download-state={task.state}>{downloadStatus(task)}</span>
    <p class="directory">{task.destination}</p>
    {#if progress}<p class="notice" data-download-phase={progress.phase}>{activityDescription(progress)}</p>{/if}
    {#if task.expectedBytes}<p>{task.width ?? '？'} × {task.height ?? '？'} · {task.expectedBytes} B</p>{/if}
    {#if task.errorCode}<p class="notice" data-download-error={task.errorCode}>{downloadFailureHint(task)}</p>{/if}
    <button data-action="verify-download" disabled={blocked} onclick={() => act(task, 'verify')}>{text.downloadVerify}</button>
    {#if canRetryDownload(task)}<button data-action="retry-download" disabled={blocked || mode === 'offline'} onclick={() => { void retry(task); }}>{text.downloadRetry}</button>{/if}
    <button data-action="open-download-file" disabled={blocked || !canOpenDownload(task)} onclick={() => act(task, 'open')}>{text.downloadOpenFile}</button>
    {#if task.state === 'transferring'}<button data-action="cancel-download" disabled={blocked} onclick={() => act(task, 'cancel')}>{text.downloadCancel}</button>{/if}
  </li>{/each}</ol>
  <div class="actions"><button disabled={blocked || before === null} onclick={() => { before = null; void load(); }}>{text.downloadFirstPage}</button><button disabled={blocked || next === null} onclick={() => { before = next; void load(); }}>{text.next}</button><button disabled={blocked} onclick={() => { error = ''; void load(); }}>{text.refresh}</button></div>
</dialog>
<style>
  .download-panel { width: min(760px, calc(100vw - 32px)); max-height: 85vh; overflow: auto; }
  .panel-heading, .actions { display:flex; align-items:center; justify-content:space-between; gap:8px; }
  ol { padding-left:24px; } li { margin:16px 0; } li span { margin-left:12px; }
  .directory { overflow-wrap:anywhere; font-size:0.85rem; } .notice { color:var(--muted); } .error { color:var(--error); }
  .history-review { border: 1px solid var(--border); padding: 12px; margin: 12px 0; }
  .history-review .actions { flex-wrap: wrap; justify-content: flex-start; }
</style>
