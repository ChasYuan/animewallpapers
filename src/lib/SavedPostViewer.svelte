<script lang="ts">
  import StatusTone from './StatusTone.svelte';
  import { onMount, onDestroy, tick } from 'svelte';
  import { invoke } from './desktop';
  import ImageViewer from './ImageViewer.svelte';
  import type { ConnectionPreference, Mode, ReopenedPost, Site, LocalInteger } from './contracts';
  import { sourcePostId } from './local-integer';
  import { siteCapability } from './capabilities.svelte.ts';
  import { text } from './text';
  import { nextSavedPostRequest } from './saved-post-request';
  import { revealPanelPage } from './panel-page';
  let { selected, mode, connection, onclose, onsearch, onuploader, onaccountchange }: { selected: { site: Site; postId: LocalInteger }; mode: Mode; connection: ConnectionPreference; onclose: (viewed: boolean) => void; onuploader?: (site: Site, name: string) => void; onsearch: (site: Site, tag: string) => void; onaccountchange?: () => void } = $props();
  let result = $state<ReopenedPost | null>(null);
  let busy = $state(false);
  let error = $state('');
  let revision = 0;
  let requestGeneration = 0;
  let requestPanel = $state<HTMLElement>();
  async function revealRequest(origin: Element | null, current: number, pending = false) {
    await tick();
    const panel = requestPanel?.closest('dialog');
    if (!panel) return;
    await revealPanelPage(panel, pending ? '[data-saved-post-request]' : '[data-status="saved-post-error"]', pending ? '[data-action="cancel-reopen"]' : 'button', origin,
      () => current === revision && !result && (pending ? busy : !busy && !!error));
  }
  async function open() {
    if (busy) return;
    const current = ++revision, origin = document.activeElement;
    busy = true; error = '';
    void revealRequest(origin, current, true);
    try {
      const postId = sourcePostId(selected.postId);
      if (postId === null) throw new Error(text.reopenIdInvalid);
      requestGeneration = nextSavedPostRequest();
      const loaded = await invoke<ReopenedPost>('reopen_saved_post', { key: { site: selected.site, postId }, mode, connection, generation:requestGeneration });
      if (current === revision) result = loaded;
      else void invoke('release_saved_post', {token:loaded.post.previewToken}).catch(() => {});
    } catch (cause) {
      if (current === revision) error = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.reopenFailed;
    } finally { if (current === revision) { busy = false; if (error) await revealRequest(origin, current); } }
  }
  onMount(() => { void open(); });
  onDestroy(() => {
    ++revision;
    if (result) void invoke('release_saved_post', {token:result.post.previewToken}).catch(() => {});
    else if (requestGeneration) void invoke('cancel_saved_post', {generation:requestGeneration}).catch(() => {});
  });
</script>

{#if result}<ImageViewer {onuploader} posts={[result.post]} initialIndex={0} canSearch={siteCapability(result.post.site).query.maxTags > 0} connection={result.connection} fallbackReason={result.fallbackReason} {onaccountchange} onsearch={(tag) => onsearch(selected.site, tag)} onclose={() => onclose(true)} />
{:else}<section bind:this={requestPanel} class="favorite-batch-review" aria-label={text.reopenPost} data-saved-post-request>
  <p>{selected.site} #{selected.postId}</p>
  {#if busy}<p role="status"><StatusTone label={text.reopeningPost} /></p>{/if}
  {#if error}<p role="alert" tabindex="-1" class="error" data-status="saved-post-error">{error}</p><button data-action="retry-reopen" disabled={busy} onclick={open}>{text.retryReopen}</button>{/if}
  <button data-action="cancel-reopen" onclick={() => onclose(false)}>{text.cancel}</button>
</section>{/if}
