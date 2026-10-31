<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import Preview from './Preview.svelte';
  import type { PreviewFailure } from './preview';
  import type { Density, Post } from './contracts';
  import { text } from './text';
  import { CARD_HEIGHT, GRID_GAP, columnsFor, densityGeometry, gridWindow, resizedScrollTop, keyboardIndex, scrollToIndex } from './grid';

  let { posts, loading, showInfo = true, density = 'standard', renderPreviews = true, leaseOnly = false, resetKey, onnearend, onnearstart, onposition, onselect, onpreviewready, onpreviewfailure }: { posts: Post[]; loading: boolean; resetKey?: number; onnearend?: () => void; onnearstart?: () => void; onposition?: (index: number, end?: number, atEnd?: boolean) => void; showInfo?: boolean; density?: Density; renderPreviews?: boolean; leaseOnly?: boolean; onselect: (post: Post) => void; onpreviewready?: (post: Post, size: {width: number; height: number}, token: string) => void; onpreviewfailure?: (post: Post, kind: PreviewFailure, token: string) => void } = $props();
  let viewport: HTMLElement;
  let columns = $state(1);
  let height = $state(0);
  let scrollTop = $state(0);
  let frame = 0;
  let motionFrame = 0, wheelTarget = 0, motionTime = 0;
  function stopMotion() {
    if (motionFrame) cancelAnimationFrame(motionFrame);
    motionFrame = 0;
  }
  function smoothWheel(event: WheelEvent) {
    if (event.ctrlKey || event.metaKey || event.shiftKey || Math.abs(event.deltaX) > Math.abs(event.deltaY)
      || matchMedia('(prefers-reduced-motion: reduce)').matches || document.querySelector('dialog[open]')) return;
    // 小幅像素事件交给触控板的原生惯性；仅平滑离散滚轮。
    if (event.deltaMode === 0 && Math.abs(event.deltaY) < 50) { stopMotion(); return; }
    const delta = event.deltaY * (event.deltaMode === 1 ? 20 : event.deltaMode === 2 ? height : 1);
    if (!delta) return;
    event.preventDefault();
    wheelTarget = Math.max(0, Math.min(viewport.scrollHeight - viewport.clientHeight, (motionFrame ? wheelTarget : viewport.scrollTop) + delta));
    if (motionFrame) return;
    motionTime = performance.now();
    const advance = (now: number) => {
      const remaining = wheelTarget - viewport.scrollTop;
      const blend = 1 - Math.exp(-Math.min(now - motionTime, 50) / 55);
      motionTime = now;
      viewport.scrollTop += Math.abs(remaining) < 2 ? remaining : remaining * blend;
      if (Math.abs(wheelTarget - viewport.scrollTop) < 2) { viewport.scrollTop = wheelTarget; motionFrame = 0; }
      else motionFrame = requestAnimationFrame(advance);
    };
    motionFrame = requestAnimationFrame(advance);
  }
  let measuredStride = CARD_HEIGHT + GRID_GAP;
  let activeIndex = $state(0);
  let focusRevision = 0;
  let disposed = false;
  export function position() { return { scrollTop: viewport?.scrollTop ?? 0, activeIndex, containerScrollTop: viewport?.parentElement?.scrollTop ?? 0 }; }
  export async function restorePosition(position: { scrollTop: number; activeIndex: number; containerScrollTop?: number }) {
    await tick(); stopMotion();
    if (disposed || !viewport) return;
    activeIndex = Math.max(0, Math.min(posts.length - 1, position.activeIndex));
    viewport.scrollTop = position.scrollTop; scrollTop = viewport.scrollTop;
    if (viewport.parentElement) viewport.parentElement.scrollTop = position.containerScrollTop ?? 0;
  }
  const geometry = $derived(densityGeometry[density]);
  // 只在整数边界变化时重建切片／行数组；可见行仍独立更新预览优先级。
  const { start, end, offset, totalHeight, visibleStart, visibleEnd } = $derived(gridWindow(posts.length, columns, height, scrollTop, geometry.height));
  const window = $derived({ start, end, offset, totalHeight, visibleStart, visibleEnd });
  const visible = $derived(posts.slice(start, end));
  const rows = $derived(Array.from({ length: Math.ceil(visible.length / columns) }, (_, row) => visible.slice(row * columns, (row + 1) * columns)));
  const tabIndex = $derived(activeIndex >= window.start && activeIndex < window.end ? activeIndex : window.visibleStart);

  async function focusIndex(index: number) {
    stopMotion();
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

  export async function restorePostFocus(post: Post) {
    // 原生已恢复到卡片时保留原锚点；只补页面空白或列表容器，不覆盖主动移焦。
    if (disposed || !viewport || (document.activeElement !== document.body && document.activeElement !== viewport)) return;
    const index = posts.indexOf(post);
    if (index >= 0) {
      const target = viewport.querySelector<HTMLButtonElement>(`[data-grid-index="${index}"]`);
      const bounds = target?.getBoundingClientRect(), visible = viewport.getBoundingClientRect();
      if (target && bounds && bounds.bottom > visible.top && bounds.top < visible.bottom) {
        activeIndex = index; target.focus({preventScroll: true});
      } else await focusIndex(index);
    }
  }

  function navigate(event: KeyboardEvent) {
    if (loading || event.isComposing || event.altKey || event.shiftKey || ((event.ctrlKey || event.metaKey) && event.key !== 'Home' && event.key !== 'End')) return;
    const target = event.target;
    if (!(target instanceof HTMLElement) || (target !== viewport && !target.matches('[data-grid-index]'))) return;
    const index = target === viewport ? window.visibleStart : activeIndex;
    const next = keyboardIndex(index, posts.length, columns, height, geometry.height + GRID_GAP, event.key, event.ctrlKey || event.metaKey);
    if (next !== null) {
      event.preventDefault();
      void focusIndex(next).then(() => {
        onposition?.(next);
        if (next >= posts.length - columns && ['ArrowDown', 'PageDown', 'End'].includes(event.key)) onnearend?.();
        if (next === 0 && ['ArrowUp', 'PageUp', 'Home'].includes(event.key)) onnearstart?.();
      });
    }
  }

  function reportPosition() {
    const visible = gridWindow(posts.length, columns, height, viewport.scrollTop, geometry.height);
    onposition?.(visible.visibleStart, visible.visibleEnd, viewport.scrollHeight - viewport.scrollTop - viewport.clientHeight <= 1);
  }
  export async function scrollToPost(post: Post) {
    const index = posts.indexOf(post);
    if (disposed || !viewport || index < 0) return;
    stopMotion(); activeIndex = index;
    await tick();
    viewport.scrollTop = Math.floor(index / columns) * (geometry.height + GRID_GAP);
    scrollTop = viewport.scrollTop;
    viewport.scrollIntoView({block: 'nearest'});
    reportPosition();
  }
  function scrolled() {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      const movingDown = viewport.scrollTop > scrollTop, movingUp = viewport.scrollTop < scrollTop;
      scrollTop = viewport.scrollTop;
      reportPosition();
      if (movingDown && !loading && !document.querySelector('dialog[open]') && viewport.scrollHeight - scrollTop - height < geometry.height * 2) onnearend?.();
      if (movingUp && !loading && !document.querySelector('dialog[open]') && scrollTop < geometry.height) onnearstart?.();
    });
  }

  let previousPosts: Post[] = [];
  let previousReset: number | undefined;
  $effect.pre(() => {
    const next = posts, key = resetKey;
    untrack(() => {
      const reset = key === undefined || key !== previousReset || !previousPosts.length;
      const anchorIndex = Math.floor(scrollTop / (geometry.height + GRID_GAP)) * columns;
      const anchor = previousPosts[anchorIndex];
      const nextIndex = anchor ? next.findIndex(post => post.previewToken === anchor.previewToken) : -1;
      const removed = previousPosts[0] && next[0]?.previewToken !== previousPosts[0].previewToken;
      if (reset) {
        stopMotion();
        ++focusRevision; activeIndex = 0; scrollTop = 0;
        if (viewport) {
          const restore = viewport.contains(document.activeElement);
          viewport.scrollTop = 0;
          if (restore) void focusIndex(0);
        }
      } else if (removed && viewport && nextIndex >= 0) {
        stopMotion();
        const target = Math.floor(nextIndex / columns) * (geometry.height + GRID_GAP) + scrollTop % (geometry.height + GRID_GAP);
        const focusedPost = previousPosts[activeIndex];
        activeIndex = Math.max(0, next.indexOf(focusedPost));
        scrollTop = target;
        void tick().then(() => { if (!disposed && viewport) viewport.scrollTop = target; });
      }
      previousPosts = next; previousReset = key;
      void tick().then(() => { if (!disposed && viewport) reportPosition(); });
    });
  });

  function measure() {
      stopMotion();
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
        reportPosition();
        if (focused !== undefined && focusGeneration === focusRevision && (viewport.contains(document.activeElement) || document.activeElement === document.body)) void focusIndex(Number(focused));
      });
  }
  $effect.pre(() => { void density; untrack(() => { if (viewport) measure(); }); });
  onMount(() => {
    viewport.addEventListener('wheel', smoothWheel, { passive: false });
    viewport.addEventListener('pointerdown', stopMotion);
    const observer = new ResizeObserver(measure);
    observer.observe(viewport);
    measure();
    return () => {
      disposed = true; ++focusRevision;
      observer.disconnect();
      stopMotion();
      viewport.removeEventListener('wheel', smoothWheel);
      viewport.removeEventListener('pointerdown', stopMotion);
      if (frame) cancelAnimationFrame(frame);
    };
  });
</script>

<span id="grid-keyboard-hint" hidden>{text.gridKeyboardHint}</span>
<div bind:this={viewport} class="grid-viewport" role="grid" aria-label="图片列表" aria-busy={loading}
  aria-describedby="grid-keyboard-hint"
  aria-rowcount={Math.ceil(posts.length / columns)} aria-colcount={columns}
  tabindex={posts.length === 0 ? 0 : -1} onkeydown={navigate} onscroll={scrolled} onwheel={(event) => { if (event.deltaY < 0 && !loading && viewport.scrollTop === 0 && !document.querySelector('dialog[open]')) onnearstart?.(); if (event.deltaY > 0 && !loading && !document.querySelector('dialog[open]') && viewport.scrollHeight - viewport.scrollTop - height < geometry.height * 2) onnearend?.(); }} data-total={posts.length} data-start={window.start} data-columns={columns} data-stride={geometry.height + GRID_GAP}>
  <div class="grid-space" style:height={`${window.totalHeight}px`}>
    <div class="grid"
      role="rowgroup"
      style:grid-template-columns={`repeat(${columns}, minmax(0, 1fr))`}
      style:gap={`${GRID_GAP}px`} style:transform={`translateY(${window.offset}px)`}>
        <!-- 无障碍行只持有逻辑归属；图片按 token 平铺，换列不会重新挂载。 -->
        {#each rows as row, rowIndex (row[0].previewToken)}
          <div role="row" aria-rowindex={window.start / columns + rowIndex + 1} aria-owns={row.map(post => `grid-cell-${post.previewToken}`).join(' ')} style="display: contents"></div>
        {/each}
        {#each visible as post, localIndex (post.previewToken)}
        {@const index = window.start + localIndex}
        {@const column = index % columns}
        <div id={`grid-cell-${post.previewToken}`} class="post-card" role="gridcell" aria-colindex={column + 1} style:height={`${geometry.height}px`} data-post-id={post.postId} data-sample-download={post.imageVariants.some(variant=>variant.kind==='sample' && variant.downloadAvailable===true)} data-jpeg-download={post.imageVariants.some(variant=>variant.kind==='jpeg' && variant.downloadAvailable===true)} data-original-download={post.imageVariants.some(variant=>variant.kind==='original' && variant.downloadAvailable===true)} data-original-bytes={post.imageVariants.find(variant=>variant.kind==='original')?.sizeBytes ?? ''} data-original-format={post.imageVariants.find(variant=>variant.kind==='original')?.format ?? ''}>
          <button class="preview" disabled={loading} data-grid-index={index} tabindex={index === tabIndex ? 0 : -1} onfocus={() => { activeIndex = index; }} aria-label={`${text.imageView}：${post.site} #${post.postId}，${post.width} × ${post.height}`} onclick={() => onselect(post)}>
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
  </div>
</div>
