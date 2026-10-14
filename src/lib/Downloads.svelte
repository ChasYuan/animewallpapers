<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import type { DownloadTask, DownloadPage, DownloadRecovery, DownloadActivity } from './contracts';
  import { text } from './text';
  import { activityFor, activityDescription, canOpenDownload, downloadError, downloadStatus, recoverySummary } from './download-state';
  let { onclose }: { onclose: () => void } = $props();
  let dialog: HTMLDialogElement;
  let items = $state<DownloadTask[]>([]);
  let before = $state<number | null>(null);
  let next = $state<number | null>(null);
  let directory = $state('');
  let error = $state('');
  let notice = $state('');
  let busy = $state(false);
  let recovery = $state<DownloadRecovery | null>(null);
  let activity = $state<DownloadActivity[]>([]);
  let closed = false;
  let revision = 0;
  let directoryRevision = 0;
  async function load() {
    if (busy || closed) return;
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
  async function act(task: DownloadTask, action: 'verify' | 'cancel' | 'open') {
    if (busy) return;
    busy = true; error = ''; notice = '';
    try { await invoke(action === 'verify' ? 'verify_download' : action === 'cancel' ? 'cancel_download' : 'open_download_file', { taskId: task.taskId }); if (!closed && action === 'open') notice = text.downloadOpened; }
    catch (cause) { if (!closed) error = downloadError(cause); }
    finally { busy = false; if (!closed) await load(); }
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
      }
    } catch (cause) { if (!closed && current === directoryRevision) error = downloadError(cause); }
    finally { if (current === directoryRevision) busy = false; }
  }
  onMount(() => {
    dialog.showModal(); void load();
    const current = ++directoryRevision;
    void invoke<string>('get_download_directory').then(value => { if (!closed && current === directoryRevision) directory = value; }).catch(cause => { if (!closed && current === directoryRevision) error = downloadError(cause); });
    const timer = setInterval(() => { void load(); }, 1000);
    return () => { closed = true; ++revision; ++directoryRevision; clearInterval(timer); };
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
  <button data-action="choose-download-directory" disabled={busy} onclick={() => { void changeDirectory(); }}>{text.downloadChooseDirectory}</button>
  <button data-action="default-download-directory" disabled={busy} onclick={() => { void changeDirectory(true); }}>{text.downloadDefaultDirectory}</button>
  <button data-action="open-download-directory" disabled={busy || !directory} onclick={() => { void openDirectory(); }}>{text.downloadOpenDirectory}</button>
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if notice}<p role="status" data-status="download-opened">{notice}</p>{/if}
  {#if items.length === 0}<p>{text.downloadEmpty}</p>{/if}
  <ol>{#each items as task (task.taskId)}
    {@const progress = activityFor(task, activity)}
    <li data-download-id={task.taskId}>
    <strong>{task.site} #{task.postId} · {task.variant==='jpeg'?text.variantJpeg:task.variant==='sample'?text.variantSample:text.variantPreview}</strong><span data-download-state={task.state}>{downloadStatus(task)}</span>
    <p class="directory">{task.destination}</p>
    {#if progress}<p class="notice" data-download-phase={progress.phase}>{activityDescription(progress)}</p>{/if}
    {#if task.expectedBytes}<p>{task.width ?? '？'} × {task.height ?? '？'} · {task.expectedBytes} B</p>{/if}
    {#if task.errorCode}<p class="notice">{task.errorCode === 'download_exists' ? '同名文件已存在，未覆盖。' : task.errorCode === 'file_missing' ? '文件不存在，可从图片详情重新保存。' : task.errorCode === 'cancelled' ? '已请求取消，请先核验文件结果。' : task.errorCode === 'interrupted' ? '上次任务被中断，未自动重试。' : '上次操作未完成，请核验或刷新后重试。'}</p>{/if}
    <button data-action="verify-download" disabled={busy} onclick={() => act(task, 'verify')}>{text.downloadVerify}</button>
    <button data-action="open-download-file" disabled={busy || !canOpenDownload(task)} onclick={() => act(task, 'open')}>{text.downloadOpenFile}</button>
    {#if task.state === 'transferring'}<button data-action="cancel-download" disabled={busy} onclick={() => act(task, 'cancel')}>{text.downloadCancel}</button>{/if}
  </li>{/each}</ol>
  <div class="actions"><button disabled={busy || before === null} onclick={() => { before = null; void load(); }}>{text.downloadFirstPage}</button><button disabled={busy || next === null} onclick={() => { before = next; void load(); }}>{text.next}</button><button disabled={busy} onclick={() => { error = ''; void load(); }}>{text.refresh}</button></div>
</dialog>
<style>
  .download-panel { width: min(760px, calc(100vw - 32px)); max-height: 85vh; overflow: auto; }
  .panel-heading, .actions { display:flex; align-items:center; justify-content:space-between; gap:8px; }
  ol { padding-left:24px; } li { margin:16px 0; } li span { margin-left:12px; }
  .directory { overflow-wrap:anywhere; font-size:0.85rem; } .notice { color:var(--muted); } .error { color:var(--error); }
</style>
