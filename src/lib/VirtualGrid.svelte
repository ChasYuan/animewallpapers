<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import Preview from './Preview.svelte';
  import type { Density, Post } from './contracts';
  import { text } from './text';
  import { CARD_HEIGHT, GRID_GAP, columnsFor, densityGeometry, gridWindow, resizedScrollTop } from './grid';

  let { posts, loading, showInfo = true, density = 'standard', onselect }: { posts: Post[]; loading: boolean; showInfo?: boolean; density?: Density; onselect: (post: Post) => void } = $props();
  let viewport: HTMLElement;
  let columns = $state(1);
  let height = $state(0);
  let scrollTop = $state(0);
  let frame = 0;
  let measuredStride = CARD_HEIGHT + GRID_GAP;
  const geometry = $derived(densityGeometry[density]);
  const window = $derived(gridWindow(posts.length, columns, height, scrollTop, geometry.height));
  const visible = $derived(posts.slice(window.start, window.end));
  const rows = $derived(Array.from({ length: Math.ceil(visible.length / columns) }, (_, row) => visible.slice(row * columns, (row + 1) * columns)));

  function navigate(event: KeyboardEvent) {
    if (event.target !== viewport) return;
    const delta = event.key === 'ArrowDown' ? geometry.height + GRID_GAP
      : event.key === 'ArrowUp' ? -geometry.height - GRID_GAP
      : event.key === 'PageDown' ? height : event.key === 'PageUp' ? -height : null;
    if (delta !== null) { event.preventDefault(); viewport.scrollTop += delta; }
    else if (event.key === 'Home' || event.key === 'End') {
      event.preventDefault(); viewport.scrollTop = event.key === 'Home' ? 0 : viewport.scrollHeight;
    }
  }

  function scrolled() {
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      scrollTop = viewport.scrollTop;
    });
  }

  $effect(() => {
    // 每次换页／查询替换数据时重开窗口，不保留旧图片失败状态。
    void posts;
    scrollTop = 0;
    if (viewport) viewport.scrollTop = 0;
  });

  function measure() {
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
        viewport.scrollTop = anchor;
        scrollTop = viewport.scrollTop;
      });
  }
  $effect.pre(() => { void density; untrack(() => { if (viewport) measure(); }); });
  onMount(() => {
    const observer = new ResizeObserver(measure);
    observer.observe(viewport);
    measure();
    return () => {
      observer.disconnect();
      if (frame) cancelAnimationFrame(frame);
    };
  });
</script>

<div bind:this={viewport} class="grid-viewport" role="grid" aria-label="图片列表" aria-busy={loading}
  aria-rowcount={Math.ceil(posts.length / columns)} aria-colcount={columns}
  tabindex="0" onkeydown={navigate} onscroll={scrolled} data-total={posts.length} data-start={window.start} data-columns={columns} data-stride={geometry.height + GRID_GAP}>
  <div class="grid-space" style:height={`${window.totalHeight}px`}>
    <div class="grid"
      style:gap={`${GRID_GAP}px`} style:transform={`translateY(${window.offset}px)`}>
      {#each rows as row, rowIndex (row[0].previewToken)}
        <div role="row" aria-rowindex={window.start / columns + rowIndex + 1} class="grid-row" style:grid-template-columns={`repeat(${columns}, minmax(0, 1fr))`}>
        {#each row as post, column (post.previewToken)}
        {@const index = window.start + rowIndex * columns + column}
        <div class="post-card" role="gridcell" aria-colindex={column + 1} style:height={`${geometry.height}px`} data-post-id={post.postId}>
          <button class="preview" aria-label={`${text.imageView}：${post.site} #${post.postId}，${post.width} × ${post.height}`} onclick={() => onselect(post)}>
            <Preview token={post.previewToken} alt={`${post.site} #${post.postId}`}
              priority={index >= window.visibleStart && index < window.visibleEnd ? 'visible' : 'prefetch'} />
          </button>
          {#if showInfo}<div class="info"><strong>{post.width} × {post.height}</strong><span title={post.uploader}>{text.uploader}：{post.uploader || text.unknown}</span><span class="secondary-info">#{post.postId} · {text[post.contentRating]} · {text.score} {post.aggregateScore}</span></div>{/if}
        </div>
        {/each}
        </div>
      {/each}
    </div>
  </div>
</div>
