<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import Preview from './Preview.svelte';
  import type { PreviewFailure } from './preview';
  import type { Density, Post } from './contracts';
  import { text } from './text';
  import { CARD_HEIGHT, GRID_GAP, columnsFor, densityGeometry, gridWindow, resizedScrollTop, keyboardIndex, scrollToIndex } from './grid';

  let { posts, loading, showInfo = true, density = 'standard', renderPreviews = true, leaseOnly = false, onselect, onpreviewready, onpreviewfailure }: { posts: Post[]; loading: boolean; showInfo?: boolean; density?: Density; renderPreviews?: boolean; leaseOnly?: boolean; onselect: (post: Post) => void; onpreviewready?: (post: Post, size: {width: number; height: number}, token: string) => void; onpreviewfailure?: (post: Post, kind: PreviewFailure, token: string) => void } = $props();
  let viewport: HTMLElement;
  let columns = $state(1);
  let height = $state(0);
  let scrollTop = $state(0);
  let frame = 0;
  let measuredStride = CARD_HEIGHT + GRID_GAP;
  let activeIndex = $state(0);
  let focusRevision = 0;
  let disposed = false;
  const geometry = $derived(densityGeometry[density]);
  // 只在整数边界变化时重建切片／行数组；可见行仍独立更新预览优先级。
  const { start, end, offset, totalHeight, visibleStart, visibleEnd } = $derived(gridWindow(posts.length, columns, height, scrollTop, geometry.height));
  const window = $derived({ start, end, offset, totalHeight, visibleStart, visibleEnd });
  const visible = $derived(posts.slice(start, end));
  const rows = $derived(Array.from({ length: Math.ceil(visible.length / columns) }, (_, row) => visible.slice(row * columns, (row + 1) * columns)));
  const tabIndex = $derived(activeIndex >= window.start && activeIndex < window.end ? activeIndex : window.visibleStart);

  async function focusIndex(index: number) {
    const current = ++focusRevision;
    const origin = document.activeElement;
    activeIndex = Math.max(0, Math.min(posts.length - 1, index));
    viewport.scrollTop = scrollToIndex(activeIndex, posts.length, columns, height, viewport.scrollTop, geometry.height);
    scrollTop = viewport.scrollTop;
    await tick();
    if (disposed || current !== focusRevision || document.querySelector('dialog[open]')) return;
    // Tab离开、弹窗或其他主动焦点变化不能被迟到的虚拟窗口更新抢回。
    if (document.activeElement !== origin && document.activeElement !== document.body && document.activeElement !== viewport) return;
    const target = viewport.querySelector<HTMLButtonElement>(`[data-grid-index="${activeIndex}"]`);
    (target ?? viewport).focus({ preventScroll: true });
  }

  function navigate(event: KeyboardEvent) {
    if (loading || event.isComposing || event.altKey || event.shiftKey || ((event.ctrlKey || event.metaKey) && event.key !== 'Home' && event.key !== 'End')) return;
    const target = event.target;
    if (!(target instanceof HTMLElement) || (target !== viewport && !target.matches('[data-grid-index]'))) return;
    const index = target === viewport ? window.visibleStart : activeIndex;
    const next = keyboardIndex(index, posts.length, columns, height, geometry.height + GRID_GAP, event.key, event.ctrlKey || event.metaKey);
    if (next !== null) { event.preventDefault(); void focusIndex(next); }
  }

  function scrolled() {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      scrollTop = viewport.scrollTop;
    });
  }

  $effect.pre(() => {
    // 每次换页／查询替换数据时重开窗口，不保留旧图片失败状态。
    void posts;
    untrack(() => {
      ++focusRevision; activeIndex = 0; scrollTop = 0;
      if (viewport) {
        const restore = viewport.contains(document.activeElement);
        viewport.scrollTop = 0;
        if (restore) void focusIndex(0);
      }
    });
  });

  function measure() {
      const focused = viewport.contains(document.activeElement) && document.activeElement instanceof HTMLElement
        ? document.activeElement.dataset.gridIndex : undefined;
      const focusGeneration = focusRevision;
      const nextColumns = columnsFor(viewport.clientWidth, geometry.width);
      const nextStride = geometry.height + GRID_GAP;
      const anchor = resizedScrollTop(viewport.scrollTop, columns, nextColumns, measuredStride, nextStride);
      measuredStride = nextStride;
      columns = nextColumns;
      height = viewport.clientHeight;
      // DOM 高度更新后再设置锚点，避免旧高度将位置提前截断。
      if (frame) cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        frame = 0;
        if (focusGeneration === focusRevision) viewport.scrollTop = anchor;
        scrollTop = viewport.scrollTop;
        if (focused !== undefined && focusGeneration === focusRevision && (viewport.contains(document.activeElement) || document.activeElement === document.body)) void focusIndex(Number(focused));
      });
  }
  $effect.pre(() => { void density; untrack(() => { if (viewport) measure(); }); });
  onMount(() => {
    const observer = new ResizeObserver(measure);
    observer.observe(viewport);
    measure();
    return () => {
      disposed = true; ++focusRevision;
      observer.disconnect();
      if (frame) cancelAnimationFrame(frame);
    };
  });
</script>

<span id="grid-keyboard-hint" hidden>{text.gridKeyboardHint}</span>
<div bind:this={viewport} class="grid-viewport" role="grid" aria-label="图片列表" aria-busy={loading}
  aria-describedby="grid-keyboard-hint"
  aria-rowcount={Math.ceil(posts.length / columns)} aria-colcount={columns}
  tabindex={posts.length === 0 ? 0 : -1} onkeydown={navigate} onscroll={scrolled} data-total={posts.length} data-start={window.start} data-columns={columns} data-stride={geometry.height + GRID_GAP}>
  <div class="grid-space" style:height={`${window.totalHeight}px`}>
    <div class="grid"
      style:gap={`${GRID_GAP}px`} style:transform={`translateY(${window.offset}px)`}>
      {#each rows as row, rowIndex (row[0].previewToken)}
        <div role="row" aria-rowindex={window.start / columns + rowIndex + 1} class="grid-row" style:grid-template-columns={`repeat(${columns}, minmax(0, 1fr))`}>
        {#each row as post, column (post.previewToken)}
        {@const index = window.start + rowIndex * columns + column}
        <div class="post-card" role="gridcell" aria-colindex={column + 1} style:height={`${geometry.height}px`} data-post-id={post.postId} data-sample-download={post.imageVariants.some(variant=>variant.kind==='sample' && variant.downloadAvailable===true)} data-jpeg-download={post.imageVariants.some(variant=>variant.kind==='jpeg' && variant.downloadAvailable===true)} data-original-download={post.imageVariants.some(variant=>variant.kind==='original' && variant.downloadAvailable===true)} data-original-bytes={post.imageVariants.find(variant=>variant.kind==='original')?.sizeBytes ?? ''} data-original-format={post.imageVariants.find(variant=>variant.kind==='original')?.format ?? ''}>
          <button class="preview" data-grid-index={index} tabindex={index === tabIndex ? 0 : -1} onfocus={() => { activeIndex = index; }} aria-label={`${text.imageView}：${post.site} #${post.postId}，${post.width} × ${post.height}`} onclick={() => onselect(post)}>
            {#if !renderPreviews}<span data-preview-placeholder aria-hidden="true"></span>
            {:else if leaseOnly}<Preview token={post.previewToken} alt={`${post.site} #${post.postId}`} leaseOnly
              onready={onpreviewready ? (size, token) => onpreviewready?.(post, size, token) : undefined}
              onfailure={onpreviewfailure ? (kind, token) => onpreviewfailure?.(post, kind, token) : undefined}
              priority={index >= window.visibleStart && index < window.visibleEnd ? 'visible' : 'prefetch'} />
            {:else}<Preview token={post.previewToken} alt={`${post.site} #${post.postId}`}
              onready={onpreviewready ? (size, token) => onpreviewready?.(post, size, token) : undefined}
              onfailure={onpreviewfailure ? (kind, token) => onpreviewfailure?.(post, kind, token) : undefined}
              priority={index >= window.visibleStart && index < window.visibleEnd ? 'visible' : 'prefetch'} />
            {/if}
          </button>
          {#if showInfo}<div class="info"><strong>{post.width} × {post.height}</strong><span title={post.uploader}>{text.uploader}：{post.uploader || text.unknown}</span><span class="secondary-info">#{post.postId} · {text[post.contentRating]} · {text.score} {post.aggregateScore}</span></div>{/if}
        </div>
        {/each}
        </div>
      {/each}
    </div>
  </div>
</div>
