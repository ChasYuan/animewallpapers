<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import Preview from './Preview.svelte';
  import type { Density, Post } from './contracts';
  import { text } from './text';
  import { CARD_HEIGHT, GRID_GAP, columnsFor, densityGeometry, gridWindow, resizedScrollTop, keyboardIndex, scrollToIndex, wheelPosition } from './grid';

  let { posts, loading, appending = false, showInfo = true, density = 'standard', resetKey, onnearend, onnearstart, onposition, onselect, onpreviewready }: { posts: Post[]; loading: boolean; appending?: boolean; resetKey?: number; onnearend?: () => void; onnearstart?: () => void; onposition?: (index: number, end?: number, atEnd?: boolean) => void; showInfo?: boolean; density?: Density; onselect: (post: Post) => void; onpreviewready?: (post: Post, size: {width: number; height: number}, token: string) => void; } = $props();
  const gridBlocked = $derived(loading && !appending);
  let viewport: HTMLElement;
  let columns = $state(1);
  let height = $state(0);
  let scrollTop = $state(0);
  let scrollFrame = 0;
  let measureFrame = 0;
  let motionFrame = 0, wheelTarget = 0, motionTime = 0;
  let reducedMotionQuery: MediaQueryList | null = null;
  function stopMotion() {
    if (motionFrame) cancelAnimationFrame(motionFrame);
    motionFrame = 0;
  }
  function smoothWheel(event: WheelEvent) {
    if (event.ctrlKey || event.metaKey || event.shiftKey || Math.abs(event.deltaX) > Math.abs(event.deltaY)) return;
    if (document.querySelector('dialog[open]')) return;
    const atTop = viewport.scrollTop === 0;
    const nearBottom = viewport.scrollHeight - viewport.scrollTop - height < geometry.height * 2;
    if (!loading) {
      if (event.deltaY < 0 && atTop) onnearstart?.();
      else if (event.deltaY > 0 && nearBottom) onnearend?.();
    }
    if (reducedMotionQuery?.matches) return;
    // 小幅像素事件交给触控板的原生惯性；仅平滑离散滚轮。
    if (event.deltaMode === 0 && Math.abs(event.deltaY) < 50) { stopMotion(); return; }
    const delta = event.deltaY * (event.deltaMode === 1 ? 20 : event.deltaMode === 2 ? height : 1);
    if (!delta) return;
    event.preventDefault();
    wheelTarget = Math.max(0, Math.min(viewport.scrollHeight - viewport.clientHeight, (motionFrame ? wheelTarget : viewport.scrollTop) + delta));
    if (motionFrame) return;
    motionTime = performance.now();
    let position = viewport.scrollTop;
    const advance = (now: number) => {
      position = wheelPosition(position, wheelTarget, now - motionTime);
      motionTime = now;
      viewport.scrollTop = position;
      if (position === wheelTarget) motionFrame = 0;
      else motionFrame = requestAnimationFrame(advance);
    };
    motionFrame = requestAnimationFrame(advance);
  }
  let measuredStride = untrack(() => densityGeometry[density].height + GRID_GAP);
  let activeIndex = $state(0);
  let focusRevision = 0;
  let disposed = false;
  export function position() { return { scrollTop: viewport?.scrollTop ?? 0, activeIndex, containerScrollTop: viewport?.parentElement?.scrollTop ?? 0 }; }
  export async function restorePosition(position: { scrollTop: number; activeIndex: number; containerScrollTop?: number }) {
    ++focusRevision;
    if (measureFrame) { cancelAnimationFrame(measureFrame); measureFrame = 0; }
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

  export async function restorePostFocus(post: Post, origin: Element | null = null) {
    // 原生返回旧触发卡片时跟随详情当前图；其他主动移焦仍保持不抢焦点。
    if (disposed || !viewport || (document.activeElement !== document.body && document.activeElement !== viewport && document.activeElement !== origin)) return;
    const direct = posts.indexOf(post);
    const index = direct >= 0 ? direct : posts.findIndex(item => item.previewToken === post.previewToken);
    if (index >= 0) {
      const target = viewport.querySelector<HTMLButtonElement>(`[data-grid-index="${index}"]`);
      const bounds = target?.getBoundingClientRect(), visible = viewport.getBoundingClientRect();
      if (target && bounds && bounds.bottom > visible.top && bounds.top < visible.bottom) {
        activeIndex = index; target.focus({preventScroll: true});
      } else await focusIndex(index);
    }
  }

  function navigate(event: KeyboardEvent) {
    if (gridBlocked || event.isComposing || event.altKey || event.shiftKey || ((event.ctrlKey || event.metaKey) && event.key !== 'Home' && event.key !== 'End')) return;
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
    const direct = posts.indexOf(post);
    const index = direct >= 0 ? direct : posts.findIndex(item => item.previewToken === post.previewToken);
    if (disposed || !viewport || index < 0) return;
    ++focusRevision;
    if (measureFrame) { cancelAnimationFrame(measureFrame); measureFrame = 0; }
    stopMotion(); activeIndex = index;
    await tick();
    viewport.scrollTop = Math.floor(index / columns) * (geometry.height + GRID_GAP);
    scrollTop = viewport.scrollTop;
    viewport.scrollIntoView({block: 'nearest'});
    reportPosition();
  }
  function scrolled() {
    if (scrollFrame) return;
    scrollFrame = requestAnimationFrame(() => {
      scrollFrame = 0;
      const movingDown = viewport.scrollTop > scrollTop, movingUp = viewport.scrollTop < scrollTop;
      scrollTop = viewport.scrollTop;
      reportPosition();
      if (movingDown && !loading && viewport.scrollHeight - scrollTop - height < geometry.height * 2 && !document.querySelector('dialog[open]')) onnearend?.();
      if (movingUp && !loading && scrollTop < geometry.height && !document.querySelector('dialog[open]')) onnearstart?.();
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
        const nextFocused = focusedPost ? next.findIndex(post => post.previewToken === focusedPost.previewToken) : -1;
        activeIndex = Math.max(0, nextFocused);
        scrollTop = target;
        void tick().then(() => { if (!disposed && viewport) viewport.scrollTop = target; });
      }
      previousPosts = next; previousReset = key;
      void tick().then(() => { if (!disposed && viewport) reportPosition(); });
    });
  });

  let hasMeasured = false;
  function measure() {
      const nextColumns = columnsFor(viewport.clientWidth, geometry.width);
      const nextStride = geometry.height + GRID_GAP;
      const nextHeight = viewport.clientHeight;
      const geometryChanged = !hasMeasured || nextColumns !== columns || nextStride !== measuredStride;
      if (!geometryChanged) {
        if (nextHeight !== height) {
          stopMotion();
          height = nextHeight;
          reportPosition();
        }
        return;
      }
      hasMeasured = true;
      stopMotion();
      const focused = viewport.contains(document.activeElement) && document.activeElement instanceof HTMLElement
        ? document.activeElement.dataset.gridIndex : undefined;
      const focusGeneration = focusRevision;
      const anchor = resizedScrollTop(viewport.scrollTop, columns, nextColumns, measuredStride, nextStride);
      measuredStride = nextStride;
      columns = nextColumns;
      height = nextHeight;
      // DOM 高度更新后再设置锚点，避免旧高度将位置提前截断。
      if (measureFrame) cancelAnimationFrame(measureFrame);
      measureFrame = requestAnimationFrame(() => {
        measureFrame = 0;
        if (focusGeneration === focusRevision) viewport.scrollTop = anchor;
        scrollTop = viewport.scrollTop;
        reportPosition();
        if (focused !== undefined && focusGeneration === focusRevision && (viewport.contains(document.activeElement) || document.activeElement === document.body)) void focusIndex(Number(focused));
      });
  }
  $effect.pre(() => { void density; untrack(() => { if (viewport) measure(); }); });
  onMount(() => {
    reducedMotionQuery = typeof matchMedia === 'function' ? matchMedia('(prefers-reduced-motion: reduce)') : null;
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
      if (scrollFrame) cancelAnimationFrame(scrollFrame);
      if (measureFrame) cancelAnimationFrame(measureFrame);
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
          <button class="preview" disabled={gridBlocked} data-grid-index={index} tabindex={index === tabIndex ? 0 : -1} onfocus={() => { activeIndex = index; }} title={`${text.contentRating}：${text[post.contentRating]}`} aria-label={`${text.imageView}：${post.site} #${post.postId}，${post.width} × ${post.height}，${text.contentRating}：${text[post.contentRating]}，${text.score}：${post.aggregateScore}`} onclick={() => onselect(post)}>
            <span class="thumbnail-image">
              <Preview token={post.previewToken} alt=""
                onready={onpreviewready ? (size, token) => onpreviewready?.(post, size, token) : undefined}
                priority={index >= window.visibleStart && index < window.visibleEnd ? 'visible' : 'prefetch'} />
            </span>
            {#if showInfo}
              <span class="thumbnail-caption" title={`#${post.postId} · ${text.uploader}：${post.uploader || text.unknown}`}>
                <strong>{post.width} × {post.height}</strong>
                <span class="thumbnail-score" title={`${text.score}：${post.aggregateScore}`}>{text.score} {post.aggregateScore}</span>
                <span class="thumbnail-rating" data-rating={post.contentRating}>{text.thumbnailRating[post.contentRating]}</span>
              </span>
            {/if}
          </button>
        </div>
        {/each}
    </div>
  </div>
</div>

<style>
  .preview {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr) auto;
    border-radius: inherit;
    color: var(--ink);
  }
  .thumbnail-image {
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    contain: strict;
  }
  .thumbnail-caption {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 9px;
    min-width: 0;
    border-top: 1px solid var(--border);
    background: var(--surface);
    box-shadow: inset 0 1px 0 var(--shadow-high);
    color: var(--muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    line-height: 18px;
    white-space: nowrap;
    transition: background-color var(--motion-fast) var(--ease-out), box-shadow var(--motion-fast) var(--ease-out), color var(--motion-fast) var(--ease-out);
  }
  .thumbnail-caption strong { color: var(--ink); font-weight: 600; }
  .thumbnail-score { margin-inline-start: auto; overflow: hidden; text-overflow: ellipsis; }
  .preview:not(:disabled):is(:hover, :focus-visible) .thumbnail-caption {
    background: var(--hover);
  }
  .preview:not(:disabled):hover .thumbnail-image :global(img[data-decoded="true"]) {
    transform: scale(1.022);
  }
  .post-card:has(.preview:not(:disabled):is(:hover, :focus-visible)) { box-shadow: var(--raised-hover); }
  .preview:not(:disabled):active .thumbnail-caption { box-shadow: var(--inset); }
</style>
