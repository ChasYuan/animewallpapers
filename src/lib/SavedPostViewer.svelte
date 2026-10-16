<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import ImageViewer from './ImageViewer.svelte';
  import type { ConnectionPreference, Mode, ReopenedPost, Site } from './contracts';
  import { text } from './text';
  let { selected, mode, connection, onclose, onsearch }: { selected: { site: Site; postId: number }; mode: Mode; connection: ConnectionPreference; onclose: (viewed: boolean) => void; onsearch: (site: Site, tag: string) => void } = $props();
  let result = $state<ReopenedPost | null>(null);
  let busy = $state(false);
  let error = $state('');
  let revision = 0;
  async function open() {
    const current = ++revision;
    busy = true; error = '';
    try {
      if (!Number.isSafeInteger(selected.postId) || selected.postId <= 0) throw new Error(text.reopenIdInvalid);
      const loaded = await invoke<ReopenedPost>('reopen_saved_post', { key: selected, mode, connection });
      if (current === revision) result = loaded;
    } catch (cause) {
      if (current === revision) error = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.reopenFailed;
    } finally { if (current === revision) busy = false; }
  }
  onMount(() => { void open(); });
  onDestroy(() => { ++revision; void invoke('cancel_saved_post').catch(() => {}); });
</script>

{#if result}<ImageViewer posts={[result.post]} initialIndex={0} canSearch={result.post.site === 'yandere'} connection={result.connection} fallbackReason={result.fallbackReason} onsearch={(tag) => onsearch(selected.site, tag)} onclose={() => onclose(true)} />
{:else}<section class="favorite-batch-review" aria-label={text.reopenPost}>
  <p>{selected.site} #{selected.postId}</p>
  {#if busy}<p role="status">{text.reopeningPost}</p>{/if}
  {#if error}<p role="alert" class="error">{error}</p><button data-action="retry-reopen" disabled={busy} onclick={open}>{text.retryReopen}</button>{/if}
  <button data-action="cancel-reopen" onclick={() => onclose(false)}>{text.cancel}</button>
</section>{/if}
