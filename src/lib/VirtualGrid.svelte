<script lang="ts">
  import { onMount } from 'svelte';
  import { convertFileSrc } from '@tauri-apps/api/core';
  import type { Post } from './contracts';
  import { text } from './text';
  import { CARD_HEIGHT, GRID_GAP, columnsFor, gridWindow, resizedScrollTop } from './grid';

  let { posts, loading }: { posts: Post[]; loading: boolean } = $props();
  let viewport: HTMLElement;
  let columns = $state(1);
  let height = $state(0);
  let scrollTop = $state(0);
  let failed = $state<Set<string>>(new Set());
  let frame = 0;
  const window = $derived(gridWindow(posts.length, columns, height, scrollTop));
  const visible = $derived(posts.slice(window.start, window.end));
  const rows = $derived(Array.from({ length: Math.ceil(visible.length / columns) }, (_, row) => visible.slice(row * columns, (row + 1) * columns)));

  function navigate(event: KeyboardEvent) {
    const delta = event.key === 'ArrowDown' ? CARD_HEIGHT + GRID_GAP
      : event.key === 'ArrowUp' ? -CARD_HEIGHT - GRID_GAP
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
    failed = new Set();
    scrollTop = 0;
    if (viewport) viewport.scrollTop = 0;
  });

  onMount(() => {
    const measure = () => {
      const nextColumns = columnsFor(viewport.clientWidth);
      const anchor = resizedScrollTop(viewport.scrollTop, columns, nextColumns);
      columns = nextColumns;
      height = viewport.clientHeight;
      // DOM 高度更新后再设置锚点，避免旧高度将位置提前截断。
      if (frame) cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        frame = 0;
        viewport.scrollTop = anchor;
        scrollTop = viewport.scrollTop;
      });
    };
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
  tabindex="0" onkeydown={navigate} onscroll={scrolled} data-total={posts.length} data-start={window.start} data-columns={columns}>
  <div class="grid-space" style:height={`${window.totalHeight}px`}>
    <div class="grid"
      style:gap={`${GRID_GAP}px`} style:transform={`translateY(${window.offset}px)`}>
      {#each rows as row, rowIndex (row[0].previewToken)}
        <div role="row" aria-rowindex={window.start / columns + rowIndex + 1} class="grid-row" style:grid-template-columns={`repeat(${columns}, minmax(0, 1fr))`}>
        {#each row as post, column (post.previewToken)}
        <div class="post-card" role="gridcell" aria-colindex={column + 1} style:height={`${CARD_HEIGHT}px`} data-post-id={post.postId}>
          <div class="preview">
            {#if failed.has(post.previewToken)}<span class="failure">{text.previewFailed}</span>
            {:else}<img src={convertFileSrc(post.previewToken, 'preview')} alt={`${post.site} #${post.postId}`}
              loading="lazy" decoding="async" onerror={() => { failed = new Set([...failed, post.previewToken]); }} />{/if}
          </div>
          <div class="info"><strong>{post.width} × {post.height}</strong><span>#{post.postId} · {post.contentRating}</span><span title={post.uploader}>{text.uploader}：{post.uploader || text.unknown}</span><span>{text.score} {post.aggregateScore}</span></div>
        </div>
        {/each}
        </div>
      {/each}
    </div>
  </div>
</div>
