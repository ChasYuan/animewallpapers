<script lang="ts">
  import { onMount } from 'svelte';
  import { convertFileSrc, invoke, isTauri } from '@tauri-apps/api/core';
  import { text } from './text';
  import { createPreviewLoader } from './preview';
  import { previewQueue, type PreviewJob } from './preview-queue';
  import type { PreviewPriority } from './contracts';

  let { token, alt, priority, onready }: { token: string; alt: string; priority: PreviewPriority; onready?: (size: { width: number; height: number }, token: string) => void } = $props();
  let image = $state<HTMLImageElement>();
  let decoded = $state(false);
  let failed = $state(false);
  let resource = $state<string | null>(null);
  let priorityRevision = 0;
  let job = $state<PreviewJob | null>(null);

  $effect(() => {
    job?.setPriority(priority);
    if (resource === null) return;
    // 滚动更新附带递增版本，Rust 拒绝迟到的旧优先级。
    void invoke('set_preview_priority', { resource, priority, revision: ++priorityRevision }).catch(() => {});
  });

  onMount(() => {
    if (!isTauri()) return;
    const requestedToken = token;
    const loader = createPreviewLoader(
      () => invoke<string>('acquire_preview', { token: requestedToken, priority }),
      (resource) => { void invoke('release_preview', { resource }).catch(() => {}); },
      async (value) => {
        resource = value;
        const target = image;
        if (!target) throw new Error('预览卡片已卸载');
        // 同一个 DOM 图片负责加载、显式解码和展示，不另建重复图片。
        target.src = convertFileSrc(value, 'preview');
        await target.decode();
      },
    );
    try {
      job = previewQueue.enqueue(priority, loader.run, () => {
        decoded = true;
        if (image) onready?.({ width: image.naturalWidth, height: image.naturalHeight }, requestedToken);
      }, () => { failed = true; });
    } catch { failed = true; }
    return () => {
      job?.cancel();
      loader.dispose();
      image?.removeAttribute('src');
    };
  });
</script>

{#if failed}<span class="failure">{text.previewFailed}</span>
{:else}<img bind:this={image} {alt} data-priority={priority} data-decoded={decoded}
  decoding="async" style:opacity={decoded ? 1 : 0} />{/if}
