<script lang="ts">
  import StatusTone from './StatusTone.svelte';
  import { onMount } from 'svelte';
  import { convertFileSrc, invoke, isDesktop } from './desktop';
  import { text } from './text';
  import { createPreviewLoader, loadPreviewImage, PreviewLoadError, PreviewPriorityDispatch, previewFailure, previewReadFailure, trackViewerLeaseRelease, waitViewerLeaseTurn, type PreviewFailure } from './preview';
  import { previewQueue, type PreviewJob } from './preview-queue';
  import type { PreviewPriority, ViewerVariant } from './contracts';

  let { token, alt, priority, sample = false, viewerVariant = null, urgent = false, onready, onfailure }: { token: string; alt: string; priority: PreviewPriority; sample?: boolean; viewerVariant?: ViewerVariant | null; urgent?: boolean; onready?: (size: { width: number; height: number }, token: string) => void; onfailure?: (kind: PreviewFailure, token: string) => void } = $props();
  let image = $state<HTMLImageElement>();
  let decoded = $state(false);
  let failure = $state<PreviewFailure | null>(null);
  const failureText = $derived(failure === 'network' ? text.previewNetworkFailed : failure === 'response' ? text.previewResponseFailed
    : failure === 'busy' ? text.previewBusy : failure === 'resource_denied' ? text.previewExpired
    : failure === 'display' ? text.previewDisplayFailed : text.previewFailed);
  let resource = $state<string | null>(null);
  const priorityDispatch = new PreviewPriorityDispatch();
  let job = $state<PreviewJob | null>(null);

  $effect(() => {
    if (decoded || failure !== null) return;
    job?.setPriority(priority);
    if (resource === null) return;
    const revision = priorityDispatch.next(priority);
    if (revision === null) return;
    // 滚动更新附带递增版本，Rust 拒绝迟到的旧优先级。
    void invoke('set_preview_priority', { resource, priority, revision }).catch(() => {});
  });

  onMount(() => {
    if (!isDesktop()) return;
    const requestedToken = token;
    const requestedVariant = viewerVariant ?? (sample ? 'sample' : null);
    let acquiredPriority: PreviewPriority = priority;
    let acquireInFlight = false;
    let acquireBarrier: Promise<void> | null = null;
    let releaseBarrier: (() => void) | null = null;
    const settleAcquireBarrier = () => {
      acquireInFlight = false;
      const done = releaseBarrier;
      releaseBarrier = null;
      acquireBarrier = null;
      done?.();
    };
    const loader = createPreviewLoader(
      async () => {
        const requestedPriority = priority;
        acquiredPriority = requestedPriority;
        if (requestedVariant !== null) {
          acquireInFlight = true;
          acquireBarrier = new Promise<void>(resolve => { releaseBarrier = resolve; });
        }
        try {
          const value = requestedVariant === null
            ? await invoke<string>('acquire_preview', { token: requestedToken, priority: requestedPriority })
            : await invoke<string>(requestedVariant === 'sample' ? 'acquire_viewer_sample' : 'acquire_viewer_image', {
              token: requestedToken,
              ...(requestedPriority === 'prefetch' ? { priority: requestedPriority } : {}),
              ...(requestedVariant === 'sample' ? {} : { variant: requestedVariant }),
            });
          priorityDispatch.acquired(requestedPriority);
          return value;
        } catch (error) {
          settleAcquireBarrier();
          throw error;
        }
      },
      (releasedResource) => {
        const releasing = invoke('release_preview', { resource: releasedResource }).catch(() => {});
        if (requestedVariant !== null) trackViewerLeaseRelease(acquiredPriority, releasing);
        if (acquireInFlight) void releasing.finally(settleAcquireBarrier);
        else void releasing;
      },
      async (value, signal) => {
        settleAcquireBarrier();
        resource = value;
        const target = image;
        if (!target) throw new Error('预览卡片已卸载');
        // 同一个 DOM 图片负责加载和异步展示，不另建重复图片。
        const source = convertFileSrc(value);
        const timeout = requestedVariant !== null ? 60_000 : 30_000;
        for (let attempt = 0; attempt < 2; attempt++) {
          try {
            await loadPreviewImage(target, source, signal, timeout);
            return;
          }
          catch (cause) {
            if (signal.aborted) throw new PreviewLoadError('resource_denied');
            // 显示异常也可能是 Rust 读取失败；租约释放前只取固定分类，不重复网络请求。
            let kind: PreviewFailure;
            let readFailure: unknown = undefined;
            try {
              readFailure = await invoke<unknown>('get_preview_failure', { resource: value });
              kind = readFailure === null && cause instanceof PreviewLoadError ? cause.kind : previewReadFailure(readFailure);
            }
            catch (readError) { kind = previewFailure(readError); }
            // 快速滚动导致主进程前一条 preview:// 流尚在收尾时可能返回短暂 403（此时 Rust 无读取失败记录），短退避重试一次。
            if (attempt === 0 && readFailure === null && kind === 'display' && !signal.aborted) {
              target.removeAttribute('src');
              await new Promise<void>((resolve) => {
                const timer = setTimeout(() => { signal.removeEventListener('abort', done); resolve(); }, 90);
                const done = () => { clearTimeout(timer); resolve(); };
                signal.addEventListener('abort', done, { once: true });
              });
              if (!signal.aborted) continue;
            }
            throw new PreviewLoadError(kind);
          }
        }
      },
    );
    const runTask = requestedVariant === null
      ? loader.run
      : async (signal: AbortSignal) => {
        await waitViewerLeaseTurn(priority, signal);
        if (signal.aborted) return;
        return loader.run(signal);
      };
    try {
      const prioritize = urgent || (requestedVariant !== null && priority === 'visible');
      job = previewQueue.enqueue(priority, runTask, () => {
        decoded = true;
        job = null;
        if (image) onready?.({ width: image.naturalWidth, height: image.naturalHeight }, requestedToken);
      }, cause => { job = null; failure = previewFailure(cause); onfailure?.(failure, requestedToken); }, prioritize);
    } catch { failure = 'busy'; onfailure?.('busy', requestedToken); }
    return () => {
      job?.cancel();
      job = null;
      if (requestedVariant !== null && acquireInFlight && acquireBarrier) {
        trackViewerLeaseRelease(acquiredPriority, acquireBarrier);
      }
      loader.dispose();
      image?.removeAttribute('src');
    };
  });
</script>

{#if failure}<span class="failure" data-preview-error={failure}><StatusTone kind="warning" label={failureText} /></span>
{:else}<img bind:this={image} {alt} class:thumb-reveal={viewerVariant === null && !sample} data-priority={priority} data-decoded={decoded} data-quality={viewerVariant ?? (sample ? 'sample' : 'preview')}
  decoding="async" style:opacity={decoded ? 1 : 0} />{/if}

<style>
  img { transition: opacity 180ms var(--ease-out); }
  img.thumb-reveal { transition: opacity 180ms var(--ease-out), scale 220ms var(--ease-out), transform 240ms var(--ease-out); }
  img.thumb-reveal[data-decoded="false"] { scale: .988; }
  img.thumb-reveal[data-decoded="true"] { scale: 1; }
</style>
