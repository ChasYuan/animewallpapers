<script lang="ts">
  import { onMount, onDestroy, untrack, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import type { ViewEntry, ViewPage, Rating, Site } from './contracts';
  import { text } from './text';
  import SavedPostViewer from './SavedPostViewer.svelte';
  import type { ConnectionPreference, Mode } from './contracts';
  let { initialSite, rating, mode, connection, onclose, onsearch }: { initialSite: Site; rating: Rating; mode: Mode; connection: ConnectionPreference; onclose: () => void; onsearch: (site: Site, tag: string) => void } = $props();
  let opened = $state<{site: Site; postId: number} | null>(null);
  let site = $state<Site>(untrack(() => initialSite));
  let dialog: HTMLDialogElement;
  let items = $state<ViewEntry[]>([]);
  let cursors = $state<(number | null)[]>([null]);
  let nextBefore = $state<number | null>(null);
  let busy = $state(false);
  let ready = $state(false);
  let confirming = $state(false);
  let error = $state('');
  let revision = 0;
  function message(cause: unknown) { return typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.viewHistoryFailed; }
  async function load(reset = false, retain = false) {
    if (reset) cursors = [null];
    const current = ++revision;
    opened = null;
    busy = true; ready = false; confirming = false; error = ''; if (!retain) items = []; nextBefore = null;
    try {
      const result = await invoke<ViewPage>('get_view_history', { query: { site, rating, before: cursors.at(-1), limit: 20 } });
      if (current === revision) { items = result.items; nextBefore = result.nextBefore; ready = true; }
    } catch (cause) { if (current === revision) error = message(cause); }
    finally { if (current === revision) busy = false; }
  }
  async function finishViewer(viewed: boolean) {
    const key = opened;
    opened = null;
    if (!viewed || !key) return;
    const current = revision + 1;
    await load(true, true);
    await tick();
    if (current !== revision) return;
    const button = dialog.querySelector<HTMLButtonElement>(`[data-view-post-id="${key.postId}"] [data-action="reopen-history-post"]`)
      ?? dialog.querySelector<HTMLButtonElement>('[data-action="refresh-view-history"]');
    button?.focus();
  }
  async function clear() {
    if (busy || !confirming) return;
    const current = revision;
    busy = true; error = '';
    try {
      await invoke('clear_view_history');
      if (current === revision) await load(true);
    } catch (cause) { if (current === revision) error = message(cause); }
    finally { if (current === revision) busy = false; }
  }
  onMount(() => { dialog.showModal(); void load(); });
  onDestroy(() => { ++revision; });
</script>

<dialog bind:this={dialog} class="favorites-panel" aria-labelledby="view-history-title" onclose={onclose}>
  <div class="panel-heading"><h2 id="view-history-title">{text.viewHistory}</h2><button class="circle-button" data-action="close-view-history" aria-label={text.close} onclick={() => dialog.close()}>×</button></div>
  <p class="notice">{text.viewHistoryHint}</p>
  <label>{text.site}<select data-setting="view-history-site" bind:value={site} disabled={busy} onchange={() => load(true)}><option value="yandere">yande.re</option><option value="konachan">Konachan</option></select></label>
  <span>{text.contentRating}：{text[rating]}</span>
  <button data-action="refresh-view-history" disabled={busy} onclick={() => load(true)}>{text.refresh}</button>
  <button data-action="review-clear-view-history" disabled={busy || !ready} onclick={() => { confirming = true; }}>{text.clearViewHistory}</button>
  {#if confirming}<section class="favorite-batch-review">
    <p>{text.clearViewHistoryHint}</p>
    <button data-action="confirm-clear-view-history" disabled={busy} onclick={clear}>{text.clearViewHistory}</button>
    <button data-action="cancel-clear-view-history" disabled={busy} onclick={() => { confirming = false; }}>{text.cancel}</button>
  </section>{/if}
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if opened}{#key `${opened.site}-${opened.postId}`}<SavedPostViewer selected={opened} {mode} {connection} {onsearch} onclose={finishViewer} />{/key}{/if}
  {#if busy}<p role="status">{text.loading}</p>{:else if ready && items.length === 0}<p>{text.noViewHistory}</p>{/if}
  <ol class="favorites-list" aria-busy={busy}>
    {#each items as item (item.id)}<li data-view-history-id={item.id} data-view-post-id={item.post.postId}>
      <div><strong>{item.post.site} #{item.post.postId}</strong><p>{item.post.width} × {item.post.height} · {text[item.post.contentRating]} · {text.score} {item.post.aggregateScore}</p><p>{text.uploader}：{item.post.uploader}</p><p>{text.tags}：{item.post.tags.join(' · ') || text.noTags}</p></div>
      <button data-action="reopen-history-post" disabled={busy || (opened !== null && opened.postId !== item.post.postId)} onclick={() => { if (!opened) opened = {site: item.post.site, postId: item.post.postId}; }}>{text.reopenPost}</button>
    </li>{/each}
  </ol>
  <nav aria-label={text.viewHistory}>
    <button data-action="previous-view-history" disabled={busy || cursors.length === 1} onclick={() => { cursors = cursors.slice(0, -1); void load(); }}>{text.previous}</button>
    <span>{cursors.length}</span>
    <button data-action="next-view-history" disabled={busy || nextBefore === null || cursors.length >= 10} onclick={() => { if (nextBefore !== null) { cursors = [...cursors, nextBefore]; void load(); } }}>{text.next}</button>
  </nav>
</dialog>
