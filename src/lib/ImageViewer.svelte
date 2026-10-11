<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import Preview from './Preview.svelte';
  import type { Post } from './contracts';
  import { text } from './text';

  let { posts, initialIndex, onclose, onsearch, canSearch }: { posts: Post[]; initialIndex: number; onclose: () => void; onsearch: (tag: string) => void; canSearch: boolean } = $props();
  let index = $state(untrack(() => initialIndex));
  let dialog: HTMLDialogElement;
  const post = $derived(posts[index]);
  function move(delta: number) { index = Math.max(0, Math.min(posts.length - 1, index + delta)); }
  function navigate(event: KeyboardEvent) {
    if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      event.preventDefault(); move(event.key === 'ArrowLeft' ? -1 : 1);
    }
  }
  onMount(() => { dialog.showModal(); });
</script>

<dialog bind:this={dialog} class="image-viewer" aria-label={text.imageView} onclose={onclose} onkeydown={navigate}>
  <div class="viewer-top">
    <div class="metadata-chip user"><strong>{post.uploader || text.unknown}</strong><small>{text.uploader}</small></div>
    <div class="metadata-chip size"><strong>{post.width} × {post.height}</strong><small>{text.size}</small></div>
    <div class="metadata-chip rating"><strong>{text[post.contentRating]}</strong><small>{text.contentRating}</small></div>
    <div class="metadata-chip score"><strong>{post.aggregateScore}</strong><small>{text.score}</small></div>
    <button class="circle-button viewer-close" data-action="close-viewer" aria-label={text.close} onclick={() => dialog.close()}>×</button>
  </div>
  <div class="viewer-stage">
    {#key post.previewToken}<Preview token={post.previewToken} alt={`${post.site} #${post.postId}`} priority="visible" />{/key}
    <button class="circle-button image-previous" aria-label={text.previousImage} disabled={index === 0} onclick={() => move(-1)}>‹</button>
    <button class="circle-button image-next" aria-label={text.nextImage} disabled={index === posts.length - 1} onclick={() => move(1)}>›</button>
  </div>
  <div class="viewer-tags" aria-label={text.tags}>
    {#each post.tags as tag}<button class="tag-chip" disabled={!canSearch} onclick={() => onsearch(tag)} aria-label={`${text.searchTag}：${tag}`}>{tag}<small>{text.tagTypeUnknown}</small></button>{:else}<span>{text.noTags}</span>{/each}
  </div>
  <div class="viewer-bottom">
    <div><strong>{post.site} #{post.postId} · {index + 1} / {posts.length}</strong><p class="notice">{text.previewOnly}</p></div>
    <div class="output-actions">
      <span title={text.favoritePending}><button disabled>{text.localFavorite}</button></span>
      <span title={text.wallpaperPending}><button disabled>{text.wallpaper}</button></span>
      <span title={text.downloadPending}><button disabled>{text.download}</button></span>
    </div>
  </div>
</dialog>
