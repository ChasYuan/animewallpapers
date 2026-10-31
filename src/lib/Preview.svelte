<script lang="ts">
  import { onMount } from 'svelte';
  import { convertFileSrc, invoke, isTauri } from '@tauri-apps/api/core';
  import { text } from './text';
  import { createPreviewLoader, PreviewLoadError, PreviewPriorityDispatch, previewFailure, previewReadFailure, type PreviewFailure } from './preview';
  import { previewQueue, type PreviewJob } from './preview-queue';
  import type { PreviewPriority, ViewerVariant } from './contracts';

  let { token, alt, priority, leaseOnly = false, sample = false, viewerVariant = null, onready, onfailure }: { token: string; alt: string; priority: PreviewPriority; leaseOnly?: boolean; sample?: boolean; viewerVariant?: ViewerVariant | null; onready?: (size: { width: number; height: number }, token: string) => void; onfailure?: (kind: PreviewFailure, token: string) => void } = $props();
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
    job?.setPriority(priority);
    if (resource === null) return;
    const revision = priorityDispatch.next(priority);
    if (revision === null) return;
    // 滚动更新附带递增版本，Rust 拒绝迟到的旧优先级。
    void invoke('set_preview_priority', { resource, priority, revision }).catch(() => {});
  });

  onMount(() => {
    if (!isTauri()) return;
    const requestedToken = token;
    const requestedLeaseOnly = leaseOnly;
    const requestedVariant = viewerVariant ?? (sample ? 'sample' : null);
    const loader = createPreviewLoader(
      async () => {
        const requestedPriority = priority;
        const value = await invoke<string>(requestedVariant === 'sample' ? 'acquire_viewer_sample' : requestedVariant !== null ? 'acquire_viewer_image' : 'acquire_preview', { token: requestedToken, priority: requestedPriority, ...(requestedVariant !== null ? { variant: requestedVariant } : {}) });
        priorityDispatch.acquired(requestedPriority);
        return value;
      },
      (resource) => { void invoke('release_preview', { resource }).catch(() => {}); },
      async (value, signal) => {
        resource = value;
        if (requestedLeaseOnly) return;
        const target = image;
        if (!target) throw new Error('预览卡片已卸载');
        // 同一个 DOM 图片负责加载、显式解码和展示，不另建重复图片。
        const displayedResource = import.meta.env.VITE_ANIMEWALLPAPER_PERFORMANCE === '1'
          ? window.__ANIMEWALLPAPER_RESOURCE_URI__?.(value) ?? value : value;
        const originalSource = convertFileSrc(displayedResource, 'preview');
        const source = import.meta.env.VITE_ANIMEWALLPAPER_PERFORMANCE === '1'
          ? window.__ANIMEWALLPAPER_TRANSPORT_SOURCE__?.(value, originalSource) ?? originalSource : originalSource;
        try {
          if (import.meta.env.VITE_ANIMEWALLPAPER_PERFORMANCE === '1' && window.__ANIMEWALLPAPER_LOAD_IMAGE__)
            await window.__ANIMEWALLPAPER_LOAD_IMAGE__(target, source, signal);
          else { target.src = source; await target.decode(); }
        }
        catch {
          // decode异常也可能是Rust读取失败；租约释放前只取固定分类，不重复网络请求。
          let kind: PreviewFailure;
          try { kind = previewReadFailure(await invoke<unknown>('get_preview_failure', { resource: value })); }
          catch (cause) { kind = previewFailure(cause); }
          throw new PreviewLoadError(kind);
        }
      },
    );
    try {
      job = previewQueue.enqueue(priority, loader.run, () => {
        decoded = true;
        if (image) onready?.({ width: image.naturalWidth, height: image.naturalHeight }, requestedToken);
      }, cause => { failure = previewFailure(cause); onfailure?.(failure, requestedToken); });
    } catch { failure = 'busy'; onfailure?.('busy', requestedToken); }
    return () => {
      job?.cancel();
      loader.dispose();
      image?.removeAttribute('src');
    };
  });
</script>

{#if failure}<span class="failure" data-preview-error={failure}>{failureText}</span>
{:else if leaseOnly}<span data-preview-placeholder aria-hidden="true"></span>
{:else}<img bind:this={image} {alt} data-priority={priority} data-decoded={decoded} data-quality={viewerVariant ?? (sample ? 'sample' : 'preview')}
  decoding="async" style:opacity={decoded ? 1 : 0} />{/if}
