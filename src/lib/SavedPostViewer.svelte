<script lang="ts">
  import StatusTone from './StatusTone.svelte';
  import { onMount, onDestroy, tick, untrack } from 'svelte';
  import { invoke } from './desktop';
  import ImageViewer from './ImageViewer.svelte';
  import type { ConnectionPath, ConnectionPreference, Mode, Post, ReopenedPost, Site, LocalInteger } from './contracts';
  import { sourcePostId } from './local-integer';
  import { siteCapability } from './capabilities.svelte.ts';
  import { text } from './text';
  import { nextSavedPostRequest } from './saved-post-request';
  import { revealPanelPage } from './panel-page';

  type SavedItemKey = { site: Site; postId: LocalInteger };
  let { selected, items, mode, connection, onclose, onsearch, onuploader, ondownloadqueued }: {
    selected: SavedItemKey;
    items?: readonly SavedItemKey[];
    mode: Mode;
    connection: ConnectionPreference;
    onclose: (viewed: boolean, lastKey?: SavedItemKey) => void;
    onuploader?: (site: Site, name: string) => void;
    onsearch: (site: Site, tag: string) => void;
    ondownloadqueued?: () => void;
  } = $props();

  const list = untrack<readonly SavedItemKey[]>(() => {
    if (!items?.length) return [selected];
    return items.some(item => item.site === selected.site && String(item.postId) === String(selected.postId))
      ? items : [selected];
  });
  const startIndex = untrack(() => Math.max(0, list.findIndex(item => item.site === selected.site && String(item.postId) === String(selected.postId))));
  let rangeStart = $state(startIndex);
  let rangeEnd = $state(startIndex);
  let loadedPosts = $state<Post[]>([]);
  let currentViewerIndex = $state(0);
  let activeConnection = $state<ConnectionPath | null>(null);
  let activeFallback = $state<string | null>(null);
  const connectionByToken = new Map<string, { connection: ConnectionPath; fallbackReason: string | null }>();
  let busy = $state(false);
  let error = $state('');
  let revision = 0;
  let boundaryRevision = 0;
  let requestGeneration = 0;
  let disposed = false;
  let requestPanel = $state<HTMLElement>();

  const positionText = $derived.by(() => {
    if (list.length <= 1 || !loadedPosts.length) return undefined;
    const current = loadedPosts[currentViewerIndex];
    if (!current) return undefined;
    const pos = list.findIndex(item => item.site === current.site && String(item.postId) === String(current.postId));
    return pos >= 0 ? `${pos + 1} / ${list.length}` : undefined;
  });

  async function revealRequest(origin: Element | null, current: number, pending = false) {
    await tick();
    const panel = requestPanel?.closest('dialog');
    if (!panel) return;
    await revealPanelPage(panel, pending ? '[data-saved-post-request]' : '[data-status="saved-post-error"]',
      pending ? '[data-action="cancel-reopen"]' : 'button', origin,
      () => current === revision && !loadedPosts.length && (pending ? busy : !busy && !!error));
  }

  async function fetchSavedItem(item: SavedItemKey): Promise<ReopenedPost> {
    const postId = sourcePostId(item.postId);
    if (postId === null) throw new Error(text.reopenIdInvalid);
    const generation = nextSavedPostRequest();
    requestGeneration = generation;
    try {
      return await invoke<ReopenedPost>('reopen_saved_post', { key: { site: item.site, postId }, mode, connection, generation });
    } finally {
      if (requestGeneration === generation) requestGeneration = 0;
    }
  }

  async function open() {
    if (busy) return;
    const current = ++revision, origin = document.activeElement;
    busy = true; error = '';
    void revealRequest(origin, current, true);
    try {
      const loaded = await fetchSavedItem(selected);
      if (!disposed && current === revision) {
        connectionByToken.set(loaded.post.previewToken, { connection: loaded.connection, fallbackReason: loaded.fallbackReason });
        loadedPosts = [loaded.post];
        currentViewerIndex = 0;
        activeConnection = loaded.connection;
        activeFallback = loaded.fallbackReason;
      } else {
        void invoke('release_saved_post', { token: loaded.post.previewToken }).catch(() => {});
      }
    } catch (cause) {
      if (!disposed && current === revision) {
        error = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.reopenFailed;
      }
    } finally {
      if (!disposed && current === revision) {
        busy = false;
        if (error) await revealRequest(origin, current);
      }
    }
  }

  async function stepBoundary(delta: number): Promise<Post | null> {
    const targetListIndex = delta < 0 ? rangeStart - 1 : rangeEnd + 1;
    if (targetListIndex < 0 || targetListIndex >= list.length) return null;
    const current = revision;
    const step = ++boundaryRevision;
    if (requestGeneration) {
      const previous = requestGeneration;
      requestGeneration = 0;
      await invoke('cancel_saved_post', { generation: previous }).catch(() => {});
      if (disposed || current !== revision || step !== boundaryRevision) return null;
    }
    const item = list[targetListIndex];
    const loaded = await fetchSavedItem(item);
    if (disposed || current !== revision || step !== boundaryRevision) {
      void invoke('release_saved_post', { token: loaded.post.previewToken }).catch(() => {});
      return null;
    }
    const existing = loadedPosts.find(post => post.site === loaded.post.site && post.postId === loaded.post.postId);
    if (existing) {
      void invoke('release_saved_post', { token: loaded.post.previewToken }).catch(() => {});
      if (delta < 0) rangeStart = targetListIndex;
      else rangeEnd = targetListIndex;
      return existing;
    }
    connectionByToken.set(loaded.post.previewToken, { connection: loaded.connection, fallbackReason: loaded.fallbackReason });
    // 与后端有界 lookup 窗口对齐（最多保留 24 张），超限时从远端释放旧 token，既支持回翻又防内存膨胀。
    const MAX_LOADED_POSTS = 24;
    if (delta < 0) {
      let next = [loaded.post, ...loadedPosts];
      rangeStart = targetListIndex;
      if (next.length > MAX_LOADED_POSTS) {
        const evicted = next.pop()!;
        rangeEnd -= 1;
        connectionByToken.delete(evicted.previewToken);
        void invoke('release_saved_post', { token: evicted.previewToken }).catch(() => {});
      }
      loadedPosts = next;
    } else {
      let next = [...loadedPosts, loaded.post];
      rangeEnd = targetListIndex;
      if (next.length > MAX_LOADED_POSTS) {
        const evicted = next.shift()!;
        rangeStart += 1;
        connectionByToken.delete(evicted.previewToken);
        void invoke('release_saved_post', { token: evicted.previewToken }).catch(() => {});
      }
      loadedPosts = next;
    }
    return loaded.post;
  }

  function indexChanged(nextIndex: number) {
    currentViewerIndex = nextIndex;
    const current = loadedPosts[nextIndex];
    if (!current) return;
    const meta = connectionByToken.get(current.previewToken);
    if (meta) {
      activeConnection = meta.connection;
      activeFallback = meta.fallbackReason;
    }
  }

  function closeViewer() {
    const current = loadedPosts[currentViewerIndex];
    const lastKey = current
      ? (list.find(item => item.site === current.site && String(item.postId) === String(current.postId))
        ?? { site: current.site, postId: current.postId })
      : selected;
    onclose(true, lastKey);
  }

  function releaseSavedTokens(tokens: string[]) {
    if (!tokens.length) return;
    let cursor = 0;
    // 分批小并发释放，避免关闭时瞬间发出 20+ 条 release_saved_post 挤占 worker 槽位导致父列表刷新报 busy。
    const drain = async () => {
      while (cursor < tokens.length) {
        const token = tokens[cursor++];
        await invoke('release_saved_post', { token }).catch(() => {});
      }
    };
    void Promise.all([drain(), drain()]);
  }

  onMount(() => { void open(); });
  onDestroy(() => {
    disposed = true;
    ++revision;
    ++boundaryRevision;
    if (requestGeneration) void invoke('cancel_saved_post', { generation: requestGeneration }).catch(() => {});
    releaseSavedTokens(loadedPosts.map(post => post.previewToken));
  });
</script>

{#if loadedPosts.length}
  <ImageViewer {onuploader} posts={loadedPosts} initialIndex={0} {positionText}
    canSearch={siteCapability(loadedPosts[currentViewerIndex]?.site ?? selected.site).query.maxTags > 0}
    connection={activeConnection}
    {ondownloadqueued}
    onindexchange={indexChanged}
    onboundary={list.length > 1 ? stepBoundary : undefined}
    hasPreviousPage={rangeStart > 0}
    hasNextPage={rangeEnd < list.length - 1}
    onsearch={(tag) => onsearch(loadedPosts[currentViewerIndex]?.site ?? selected.site, tag)}
    onclose={closeViewer} />
{:else}
  <section bind:this={requestPanel} class="favorite-batch-review" aria-label={text.reopenPost} data-saved-post-request>
    <p>{selected.site} #{selected.postId}</p>
    {#if busy}<p role="status"><StatusTone label={text.reopeningPost} /></p>{/if}
    {#if error}<p role="alert" tabindex="-1" class="error" data-status="saved-post-error">{error}</p><button data-action="retry-reopen" disabled={busy} onclick={open}>{text.retryReopen}</button>{/if}
    <button data-action="cancel-reopen" onclick={() => onclose(false)}>{text.cancel}</button>
  </section>
{/if}
