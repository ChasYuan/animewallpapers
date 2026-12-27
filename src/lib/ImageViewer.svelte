<script lang="ts">
  import Icon from './Icon.svelte';
  import StatusTone from './StatusTone.svelte';
  import BusyLabel from './BusyLabel.svelte';
  import { onMount, untrack, type ComponentProps } from 'svelte';
  import { invoke, supportsDesktopAction } from './desktop';
  import Preview from './Preview.svelte';
  import ViewerAccountScore from './ViewerAccountScore.svelte';
  import Downloads from './Downloads.svelte';
  import type { Site, ConnectionPath, DownloadPreference, DownloadTask, ImageVariant, Post, ViewerVariant } from './contracts';
  import { downloadPreferenceLabel, preferredDownloadAvailable } from './download-preference';
  import { siteCapability } from './capabilities.svelte.ts';
  import { submitDownload } from './download-actions';
  import { text } from './text';
  import { tagKind, tagKindLabel as tagLabel } from './tag-style';

  import { imageTagQuery } from './search';
  import { revealPanelPage } from './panel-page';
  import { downloadSubmissionError, formatDownloadBytes } from './download-state';
  import type { WindowPage } from './pagination';
  import { canViewImage, canViewSample, imageViewIssue, clampView, fittedSize, fitView, maxZoomFor, panBy, wheelZoom, zoomAt, type Size } from './viewer';

  const tagIcons = new Map<string, ComponentProps<typeof Icon>['name']>([
    ['artist', 'palette'], ['character', 'account'], ['copyright', 'library'],
    ['circle', 'group'], ['style', 'latest'], ['faults', 'flag'],
  ]);

  let { posts, pageWindow, positionText, initialIndex, onclose, onsearch, canSearch, connection = null, ondownloadqueued, onuploader, onindexchange, onprefetchpage, onboundary, hasNextPage = false, hasPreviousPage = false }: { posts: Post[]; pageWindow?: readonly WindowPage[]; positionText?: string; initialIndex: number; onclose: () => void; onsearch: (tag: string) => void; canSearch: boolean; connection?: ConnectionPath | null; ondownloadqueued?: () => void; onuploader?: (site: Site, name: string) => void; onindexchange?: (index: number) => void; onprefetchpage?: (post: Post) => void; onboundary?: (delta: number) => Promise<Post | null>; hasNextPage?: boolean; hasPreviousPage?: boolean } = $props();
  let index = $state(untrack(() => initialIndex));
  let pendingIndex = $state<number | null>(null);
  let selected = untrack(() => posts[initialIndex]);
  let boundaryDirection = $state(0);
  const waitingDirection = $derived(boundaryDirection || (pendingIndex === null ? 0 : Math.sign(pendingIndex - index)));
  const boundaryBusy = $derived(boundaryDirection !== 0);
  let boundaryRevision = 0;
  let boundaryError = $state('');
  let accountScore = $state<ViewerAccountScore>();
  // 先按图片许可校正窗口索引，再更新当前图片的画质状态。
  $effect.pre(() => {
    const current = untrack(() => selected);
    const next = posts.findIndex(item => item.site === current.site && item.postId === current.postId);
    if (next >= 0) untrack(() => remapIndex(next));
  });
  let dialog: HTMLDialogElement;
  let surface: HTMLDivElement;
  let viewerDetails: HTMLElement;
  let viewport = $state<Size>({ width: 0, height: 0 });
  let imageSize = $state<Size>({ width: 0, height: 0 });
  let view = $state(fitView());
  let dragging = $state(false);
  let zoomAnimating = $state(false);
  let zoomAnimationTimer: ReturnType<typeof setTimeout> | undefined;
  let pointer: { id: number; x: number; y: number } | null = null;
  let dragFrame = 0;
  let pendingDragDelta = { x: 0, y: 0 };
  function animateZoom() {
    clearTimeout(zoomAnimationTimer);
    zoomAnimating = true;
    zoomAnimationTimer = setTimeout(() => { zoomAnimating = false; }, 190);
  }
  function stopZoomAnimation() {
    clearTimeout(zoomAnimationTimer);
    zoomAnimating = false;
  }
  const fitted = $derived(fittedSize(imageSize, viewport));
  const maxZoom = $derived(maxZoomFor(imageSize, fitted));
  const ready = $derived(fitted.width > 0 && fitted.height > 0);
  const post = $derived(posts[index]);
  const positionLabel = $derived.by(() => {
    if (positionText) return positionText;
    if (!pageWindow) return `${index + 1} / ${posts.length}`;
    let offset = index;
    for (const item of pageWindow) {
      const count = item.posts.length;
      if (offset < count) return text.viewerPagePosition(item.page, offset + 1, count);
      offset -= count;
    }
    return '';
  });
  function defaultVariant(selected: Post, path: ConnectionPath | null): ViewerVariant | null {
    if (path === null || path === 'offline') return null;
    if (supportsDesktopAction('acquire_viewer_sample') && canViewSample(selected.imageVariants)) return 'sample';
    return supportsDesktopAction('acquire_viewer_image') && canViewImage(selected.imageVariants, 'jpeg') ? 'jpeg' : null;
  }
  let requestedVariant = $state<ViewerVariant | null>(untrack(() => defaultVariant(post, connection)));
  let previousReadyVariant: ViewerVariant | null = null;
  let imageIdentity = untrack(() => ({token: post.previewToken, connection}));
  let highReady = $state(false);
  let highError = $state('');
  let previewSize = $state<Size>({width:0,height:0});
  let previewAttempt = $state(0);
  let previewPhase = $state<'idle' | 'retrying' | 'failed' | 'restored'>('idle');
  let previewOrigin: Element | null = null;
  let previewClosed = false;
  function currentPreview(token: string, attempt: number) {
    return !previewClosed && token === post?.previewToken && attempt === previewAttempt;
  }
  async function revealPreviewFeedback(origin: Element | null, token: string, attempt: number) {
    await revealPanelPage(dialog, '[data-status="viewer-preview-feedback"]', 'button:not(:disabled)', origin,
      () => currentPreview(token, attempt) && !closeRequested && previewPhase !== 'retrying');
  }
  function previewReady(size: Size, token: string, attempt: number) {
    if (!currentPreview(token, attempt)) return;
    previewSize = size; if (!highReady) imageSize = size;
    const retried = previewPhase === 'retrying', origin = previewOrigin;
    previewOrigin = null; previewPhase = retried ? 'restored' : 'idle';
    void recordView(token);
    if (retried) void revealPreviewFeedback(origin, token, attempt);
  }
  function previewFailed(token: string, attempt: number) {
    if (!currentPreview(token, attempt)) return;
    const retried = previewPhase === 'retrying', origin = previewOrigin;
    previewOrigin = null; previewPhase = 'failed';
    if (retried) void revealPreviewFeedback(origin, token, attempt);
  }
  function retryPreview() {
    if (closeRequested || previewPhase !== 'failed') return;
    previewOrigin = document.activeElement; previewPhase = 'retrying'; ++previewAttempt;
  }
  const viewOptions = [
    { kind: 'sample', label: text.sampleView, loading: text.sampleViewLoading },
    { kind: 'jpeg', label: text.jpegView, loading: text.viewerImageLoading },
    { kind: 'original', label: text.originalView, loading: text.viewerImageLoading },
  ] as const;
  function viewUnavailableReason(variants: ImageVariant[], kind: ViewerVariant) {
    if (!supportsDesktopAction(kind === 'sample' ? 'acquire_viewer_sample' : 'acquire_viewer_image')) return text.desktopActionPending;
    if (connection === null) return text.variantPathUnknown;
    if (connection === 'offline') return text.variantOffline;
    const issue = imageViewIssue(variants, kind);
    return issue === null ? null : ({missing:text.variantMissing,metadata:text.variantMetadata,format:text.variantUnsupported,budget:text.variantViewBudget,unavailable:text.variantUnavailable})[issue];
  }
  function preserveZoom(nextSize: Size) {
    stopDrag();
    imageSize = nextSize;
    if (nextSize.width > 0 && nextSize.height > 0 && viewport.width > 0 && viewport.height > 0) {
      const nextFitted = fittedSize(nextSize, viewport);
      view = clampView(view, nextFitted, viewport, maxZoomFor(nextSize, nextFitted));
    }
  }
  function requestImage(kind: ViewerVariant) {
    if (requestedVariant === kind) return;
    previousReadyVariant = highReady ? requestedVariant : previousReadyVariant;
    highReady = false; highError = ''; requestedVariant = kind; preserveZoom(previewSize);
  }
  $effect.pre(() => {
    const token = post.previewToken, path = connection;
    untrack(() => {
      if (imageIdentity.token === token && imageIdentity.connection === path) return;
      imageIdentity = {token, connection: path};
      previousReadyVariant = null;
      requestedVariant = defaultVariant(post, path);
      imageSize = {width:0,height:0};
      highReady = false; highError = ''; previewSize = {width:0,height:0}; previewPhase = 'idle'; previewOrigin = null;
    });
  });
  let linkBusy = $state<'post' | 'source' | null>(null);
  let saveBusy = $state(false);
  let saveMessage = $state('');
  let saveState = $state<'idle' | 'queued' | 'unknown' | 'rejected'>('idle');
  let saveRevision = 0;
  let downloadsOpen = $state(false);
  let saveTask = $state<DownloadTask | null>(null);
  const downloadVersions: readonly DownloadPreference[] = ['preview', 'sample', 'jpeg', 'original'];
  async function saveImage(kind: DownloadPreference) {
    if (saveBusy || closeRequested || !preferredDownloadAvailable(kind, post.imageVariants, connection)) return;
    const selected = post, token = selected.previewToken, current = saveRevision, origin = document.activeElement;
    saveBusy = true; saveMessage = '';
    saveState = 'idle'; saveTask = null;
    try {
      const result = await submitDownload(invoke, {site:selected.site,postId:selected.postId,variant:kind,token});
      ondownloadqueued?.();
      if (!previewClosed && current === saveRevision && post?.previewToken === token) {
        saveState = 'queued'; saveTask = result;
        saveMessage = text.viewerDownloadQueued(downloadPreferenceLabel(kind), result.taskId);
      }
    }
    catch (cause) { if (!previewClosed && current === saveRevision && post.previewToken === token) {
      const failure = downloadSubmissionError(cause); saveState = failure.unknown ? 'unknown' : 'rejected'; saveMessage = failure.message;
    } }
    finally {
      saveBusy = false;
      await revealPanelPage(dialog,'[data-save-status]','button',origin,
        ()=>!previewClosed && current === saveRevision && post?.previewToken === token && !closeRequested && !!saveMessage, viewerDetails);
    }
  }
  $effect(() => { if (!post) return; void post.previewToken; ++saveRevision; saveMessage = ''; saveState = 'idle'; saveTask = null; });
  let linkMessage = $state('');
  async function openLink(target: 'post' | 'source') {
    if (linkBusy) return;
    const token = post.previewToken;
    linkBusy = target; linkMessage = '';
    try { await invoke('open_post_link', { token, target }); if (!previewClosed && post?.previewToken === token) linkMessage = text.linkHandedOver; }
    catch (cause) { if (!previewClosed && post?.previewToken === token) linkMessage = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.linkOpenFailed; }
    finally { if (!previewClosed) linkBusy = null; }
  }
  $effect(() => { if (!post) return; void post.previewToken; linkMessage = ''; });
  let favorite = $state<boolean | null>(null);
  let favoriteBusy = $state(false);
  let favoriteReading = $state(false);
  let favoriteError = $state('');
  let favoriteRevision = 0;
  let favoriteReadRevision = 0;
  let viewBusy = $state(false);
  let closeRequested = $state(false);
  let prefetched = $state<string[]>([]);
  let prefetchPausedFor = $state<string | null>(null);
  const canPrefetch = $derived(!closeRequested && !downloadsOpen && !boundaryBusy
    && (highReady || requestedVariant === null && previewSize.width > 0));
  $effect(() => {
    const current = post;
    if (canPrefetch) untrack(() => onprefetchpage?.(current));
  });
  const nextPrefetch = $derived.by(() => {
    if (!canPrefetch || prefetchPausedFor === post.previewToken) return null;
    for (const candidate of posts.slice(index + 1, index + 4)) {
      if (prefetched.includes(candidate.previewToken)) continue;
      const kind = defaultVariant(candidate, connection);
      const image = candidate.imageVariants.find(item => item.kind === kind);
      if (!kind || !image?.sizeBytes || !image.width || !image.height
        || image.sizeBytes > 8 * 1024 * 1024 || image.width * image.height > 8 * 1024 * 1024) continue;
      return { token: candidate.previewToken, kind };
    }
    return null;
  });
  function finishPrefetch(token: string, busy = false) {
    if (nextPrefetch?.token !== token) return;
    if (busy) prefetchPausedFor = post.previewToken;
    else prefetched = [...prefetched.slice(-7), token];
  }
  let pendingWrites = $state(0);
  let scoreSubmitting = $state(false);
  let historyWrites = 0;
  let lastNavigationAt = -Infinity;
  let closeError = $state('');
  let pendingTag = $state<string | null>(null);
  let pendingUploader: {site: Site; name: string} | null = null;
  function writeFailed() {
    pendingIndex = null;
    if (closeRequested) { closeRequested = false; pendingTag = null; pendingUploader = null; closeError = text.closeWriteFailed; }
  }
  let viewError = $state('');
  let previousViewError = $state('');
  let recordedToken = '';
  function requestClose(tag: string | null = null, uploader: string | null = null) {
    pendingIndex = null;
    pendingTag = tag;
    pendingUploader = uploader === null ? null : {site:post.site,name:uploader};
    if (pendingWrites > 0 || scoreSubmitting) closeRequested = true;
    else dialog.close();
  }
  const artists = $derived(post.tags.filter(tag => post.tagTypes[tag] === 'artist'));
  function tagAllowed(tag: string) {
    if (!canSearch) return false;
    try { imageTagQuery(post.site, tag); return true; } catch { return false; }
  }
  function searchImageTag(tag: string) {
    if (closeRequested || !tagAllowed(tag)) return;
    requestClose(tag);
  }
  function finishClose() {
    if (pendingUploader !== null) onuploader?.(pendingUploader.site, pendingUploader.name);
    else if (pendingTag !== null) onsearch(pendingTag);
    else onclose();
  }
  $effect(() => { if (closeRequested && pendingWrites === 0 && !scoreSubmitting) dialog.close(); });
  $effect(() => {
    if (!closeRequested && !favoriteBusy && !scoreSubmitting && pendingIndex !== null) {
      const next = pendingIndex;
      pendingIndex = null;
      untrack(() => { void navigateIndex(next); });
    }
  });
  $effect(() => {
    const key = { site: post.site, postId: post.postId };
    const revision = ++favoriteRevision;
    favorite = null; favoriteBusy = false; favoriteError = '';
    viewBusy = false; viewError = ''; recordedToken = '';
    void readFavorite(key, revision);
    return () => { ++favoriteRevision; };
  });
  async function readFavorite(key: {site: Post['site']; postId: number}, revision: number) {
    const request = ++favoriteReadRevision;
    favorite = null; favoriteReading = true; favoriteError = '';
    try {
      const value = await invoke<unknown>('is_local_favorite', { key });
      if (typeof value !== 'boolean') throw new Error('favorite_contract');
      if (revision === favoriteRevision && request === favoriteReadRevision) favorite = value;
    } catch {
      if (revision === favoriteRevision && request === favoriteReadRevision) favoriteError = text.favoriteReadFailed;
    } finally {
      if (revision === favoriteRevision && request === favoriteReadRevision) favoriteReading = false;
    }
  }
  function retryFavorite() {
    if (favoriteBusy || favoriteReading || closeRequested) return;
    void readFavorite({site:post.site, postId:post.postId}, favoriteRevision);
  }
  async function recordView(token: string) {
    if (token !== post.previewToken || viewBusy || recordedToken === token) return;
    // 历史慢写入不阻塞切图；达到并发边界时明确保留当前图的重试入口。
    if (historyWrites >= 4) { viewError = text.viewRecordFailed; return; }
    const revision = favoriteRevision;
    const identity = `${post.site} #${post.postId}`;
    viewBusy = true; viewError = ''; ++pendingWrites; ++historyWrites;
    try {
      await invoke('record_view', { token });
      if (revision === favoriteRevision) recordedToken = token;
    } catch (cause) {
      if (closeRequested) writeFailed();
      if (revision === favoriteRevision) viewError = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.viewRecordFailed;
      else previousViewError = `${identity} · ${text.viewRecordFailed}`;
    } finally { --pendingWrites; --historyWrites; if (revision === favoriteRevision) viewBusy = false; }
  }
  async function toggleFavorite() {
    if (favorite === null || favoriteBusy) return;
    const revision = favoriteRevision;
    const selected = post;
    favoriteBusy = true; favoriteError = ''; ++pendingWrites;
    try {
      const value = await invoke<boolean>(favorite ? 'remove_local_favorite' : 'add_local_favorite',
        favorite ? { key: { site: selected.site, postId: selected.postId } } : { token: selected.previewToken });
      if (revision === favoriteRevision) favorite = value;
    } catch (cause) {
      writeFailed();
      if (revision === favoriteRevision) { favorite = null; favoriteError = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.favoriteWriteFailed; }
    } finally { --pendingWrites; if (revision === favoriteRevision) favoriteBusy = false; }
  }
  function flushDrag() {
    if (dragFrame) { cancelAnimationFrame(dragFrame); dragFrame = 0; }
    if (pendingDragDelta.x || pendingDragDelta.y) {
      view = panBy(view, pendingDragDelta, fitted, viewport, maxZoom);
      pendingDragDelta = { x: 0, y: 0 };
    }
  }
  function stopDrag() {
    stopZoomAnimation();
    if (dragFrame) { cancelAnimationFrame(dragFrame); dragFrame = 0; }
    pendingDragDelta = { x: 0, y: 0 };
    if (pointer && surface.hasPointerCapture(pointer.id)) surface.releasePointerCapture(pointer.id);
    pointer = null; dragging = false;
  }
  function reset(animate = false) { stopDrag(); if (animate) animateZoom(); view = fitView(); }
  function zoom(value: number) { stopDrag(); animateZoom(); view = zoomAt(view, value, { x: 0, y: 0 }, fitted, viewport, maxZoom); }
  function remapIndex(next: number) {
    if (pendingIndex !== null) pendingIndex += next - index;
    index = next;
  }
  function showIndex(next: number) {
    if (next === index) return;
    reset(); imageSize = { width: 0, height: 0 }; selected = posts[next]; index = next;
    onindexchange?.(next);
  }
  async function navigateIndex(next: number) {
    boundaryError = '';
    if (next >= 0 && next < posts.length) { showIndex(next); return; }
    const delta = next < 0 ? -1 : 1;
    if (!onboundary || !(delta < 0 ? hasPreviousPage : hasNextPage)) return;
    boundaryDirection = delta;
    const revision = ++boundaryRevision;
    try {
      const target = await onboundary(delta);
      if (revision === boundaryRevision && !previewClosed && !closeRequested) {
        const position = target ? posts.findIndex(item => item.site === target.site && item.postId === target.postId) : -1;
        if (position >= 0) showIndex(position);
        else boundaryError = text.viewerNoNewImages;
      }
    } catch (cause) {
      if (revision === boundaryRevision && !previewClosed && !closeRequested) {
        boundaryError = cause instanceof Error ? cause.message
          : typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message)
          : text.reopenFailed;
      }
    } finally { if (revision === boundaryRevision) boundaryDirection = 0; }
  }
  function move(delta: number) {
    if (closeRequested || boundaryDirection === delta) return;
    if (boundaryDirection !== 0) { ++boundaryRevision; boundaryDirection = 0; }
    const next = Math.max(hasPreviousPage ? -1 : 0, Math.min(posts.length - (hasNextPage ? 0 : 1), index + delta));
    if (favoriteBusy || scoreSubmitting) pendingIndex = next === index ? null : next;
    else void navigateIndex(next);
  }
  function navigate(event: KeyboardEvent) {
    if (event.defaultPrevented || event.isComposing || event.keyCode === 229) return;
    if (!dialog?.open) return;
    const modalDialogs = Array.from(document.querySelectorAll('dialog:modal'));
    if (modalDialogs.length > 0 && modalDialogs.at(-1) !== dialog) return;
    if (document.querySelector(':popover-open')) return;
    const target = event.target;
    if (target instanceof Element) {
      const targetDialog = target.closest('dialog');
      if ((targetDialog && targetDialog !== dialog)
        || target.closest('input, textarea, select, [role="textbox"], [role="combobox"], [role="slider"], [role="spinbutton"]')
        || target instanceof HTMLElement && target.isContentEditable) return;
    }
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    if (event.key === 'Escape') { event.preventDefault(); requestClose(); return; }
    if (event.shiftKey && ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(event.key)) {
      event.preventDefault(); stopDrag();
      view = panBy(view, { x: event.key === 'ArrowLeft' ? 40 : event.key === 'ArrowRight' ? -40 : 0,
        y: event.key === 'ArrowUp' ? 40 : event.key === 'ArrowDown' ? -40 : 0 }, fitted, viewport, maxZoom);
    } else if (event.key === 'ArrowLeft' || event.key === 'ArrowRight' || ['a', 'd'].includes(event.key.toLowerCase())) {
      event.preventDefault();
      const now = performance.now();
      // 主线程恢复后不重放积压输入；长按限速，独立新按键仍即时响应。
      if (now - event.timeStamp > 250 || event.repeat && now - lastNavigationAt < 120) return;
      lastNavigationAt = now;
      move(event.key === 'ArrowLeft' || event.key.toLowerCase() === 'a' ? -1 : 1);
    } else if ((event.key.toLowerCase() === 's' || event.key === 'ArrowDown') && !event.shiftKey) {
      event.preventDefault();
      if (!event.repeat && !closeRequested && !boundaryBusy) void accountScore?.rate(3);
    } else if (event.key.toLowerCase() === 'f' && !event.shiftKey) {
      event.preventDefault();
      if (!event.repeat && !closeRequested && !boundaryBusy && typeof toggleFavorite === 'function') void toggleFavorite();
    } else if (event.key === '+' || event.key === '=' || event.key === '-') {
      event.preventDefault(); zoom(view.zoom * (event.key === '-' ? 1 / 1.25 : 1.25));
    } else if (event.key === '0') {
      event.preventDefault(); reset(true);
    }
  }
  onMount(() => {
    // 从收藏或历史弹窗重开时进入同一浏览器顶层，避免被父面板的磨砂和滚动边界裁切。
    if (dialog.parentElement?.closest('dialog:modal')) dialog.showModal();
    else dialog.show();
    dialog.querySelector<HTMLButtonElement>('[data-action="close-viewer"]')?.focus();
    onindexchange?.(index);
    const resize = new ResizeObserver(() => {
      viewport = { width: surface.clientWidth, height: surface.clientHeight };
      const nextFitted = fittedSize(imageSize, viewport);
      stopDrag(); view = clampView(view, nextFitted, viewport, maxZoomFor(imageSize, nextFitted));
    });
    resize.observe(surface);
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      if (!ready) return;
      stopDrag();
      const bounds = surface.getBoundingClientRect();
      view = zoomAt(view, wheelZoom(view.zoom, event.deltaY, event.deltaMode, viewport.height, maxZoom),
        { x: event.clientX - bounds.left - bounds.width / 2, y: event.clientY - bounds.top - bounds.height / 2 }, fitted, viewport, maxZoom);
    };
    const down = (event: PointerEvent) => {
      if (!ready || view.zoom <= 1 || event.button !== 0 || !event.isPrimary || pointer) return;
      event.preventDefault(); stopZoomAnimation();
      surface.setPointerCapture(event.pointerId);
      pointer = { id: event.pointerId, x: event.clientX, y: event.clientY }; dragging = true;
    };
    const drag = (event: PointerEvent) => {
      if (!pointer || event.pointerId !== pointer.id) return;
      pendingDragDelta.x += event.clientX - pointer.x;
      pendingDragDelta.y += event.clientY - pointer.y;
      pointer.x = event.clientX; pointer.y = event.clientY;
      // 按显示刷新帧合批高回报率鼠标的平移增量，避免每毫秒触发 Svelte 响应式重排。
      if (!dragFrame) dragFrame = requestAnimationFrame(flushDrag);
    };
    const end = (event: PointerEvent) => { if (pointer?.id === event.pointerId) stopDrag(); };
    const doubleClick = (event: MouseEvent) => {
      if (!ready || event.button !== 0) return;
      event.preventDefault();
      if (view.zoom > 1.05) { reset(true); return; }
      stopDrag(); animateZoom();
      const bounds = surface.getBoundingClientRect();
      view = zoomAt(view, 2, { x: event.clientX - bounds.left - bounds.width / 2, y: event.clientY - bounds.top - bounds.height / 2 }, fitted, viewport, maxZoom);
    };
    surface.addEventListener('wheel', wheel, { passive: false });
    surface.addEventListener('dblclick', doubleClick);
    surface.addEventListener('pointerdown', down);
    surface.addEventListener('pointermove', drag);
    surface.addEventListener('pointerup', end);
    surface.addEventListener('pointercancel', end);
    surface.addEventListener('lostpointercapture', end);
    return () => {
      previewClosed = true;
      stopDrag(); resize.disconnect();
      surface.removeEventListener('wheel', wheel);
      surface.removeEventListener('dblclick', doubleClick);
      surface.removeEventListener('pointerdown', down);
      surface.removeEventListener('pointermove', drag);
      surface.removeEventListener('pointerup', end);
      surface.removeEventListener('pointercancel', end);
      surface.removeEventListener('lostpointercapture', end);
    };
  });
</script>

<svelte:window onkeydown={navigate} />

<dialog bind:this={dialog} class="image-viewer" aria-label={text.imageView} onclose={finishClose} oncancel={(event) => { event.preventDefault(); requestClose(); }}>
  <div class="viewer-top">
    <button class="viewer-close circle-button" data-action="close-viewer" data-ui-status={closeRequested ? 'busy' : undefined} aria-label={text.back} title={closeRequested ? text.saving : text.back} onclick={() => requestClose()}><Icon name="back" /></button>
    <span class="visually-hidden" role="status">{closeRequested ? text.saving : ''}</span>
    <div class="viewer-identity">
      <div><strong>{post.site === 'yandere' ? 'Yande.re' : 'Konachan'} · #{post.postId}</strong>{#if positionLabel}<span class="viewer-position">{positionLabel}</span>{/if}
        <span class="visually-hidden" data-viewer-resolution>{highReady ? requestedVariant === 'original' ? text.originalViewShown : requestedVariant === 'jpeg' ? text.jpegViewShown : text.sampleViewShown : text.previewOnly}</span></div>
    </div>
    <div class="viewer-controls" role="group" aria-label={text.viewControls}>
      <div class="viewer-quality-group" role="group" aria-label={text.viewQuality}>
        <span>{text.viewQuality}</span>
        <div class="viewer-quality-options">
          {#each viewOptions as option (option.kind)}
            {@const selected = requestedVariant === option.kind}
            {@const loading = selected && !highReady}
            {@const unavailable = viewUnavailableReason(post.imageVariants, option.kind)}
            <button data-action={`view-${option.kind}`} aria-pressed={selected}
              title={loading ? option.loading : unavailable ?? text.variantViewReady}
              disabled={closeRequested || unavailable !== null} onclick={() => requestImage(option.kind)}>
              <BusyLabel label={option.label} busy={loading} message={option.loading} />
            </button>
          {/each}
        </div>
      </div>
      <div class="viewer-zoom-group" role="group" aria-label={text.relativeFit}>
        <span>{text.relativeFit}</span>
        <button data-action="zoom-out" disabled={!ready || view.zoom === 1} onclick={() => zoom(view.zoom / 1.25)} aria-label={text.zoomOut} title={text.zoomOut}>−</button>
        <button data-action="fit-image" disabled={!ready} onclick={() => reset(true)}>{text.fitImage}</button>
        <button data-action="zoom-in" disabled={!ready || view.zoom >= maxZoom} onclick={() => zoom(view.zoom * 1.25)} aria-label={text.zoomIn} title={text.zoomIn}>+</button>
        <span class="zoom-value" title={text.relativeFit}>{Math.round(view.zoom * 100)}%</span>
      </div>
      {#if highError}<span data-sample-error><StatusTone kind="warning" label={highError} announce /></span>{/if}
    </div>
  </div>
  <div class="viewer-main">
  <div class="viewer-stage" data-viewer-quality={highReady ? requestedVariant : 'preview'}>
    {#if !ready && previewPhase !== 'failed'}
      <span class="viewer-loading" aria-hidden="true">{text.loading}</span>
    {/if}
    <div bind:this={surface} class="viewer-surface" class:zoomed={view.zoom > 1} class:dragging
      data-zoom={view.zoom} data-pan-x={view.x} data-pan-y={view.y}>
      <div class="viewer-image" class:zoom-animating={zoomAnimating} style:transform={`translate(${view.x}px, ${view.y}px) scale(${view.zoom})`}>
        {#key post.previewToken}
        <div class="viewer-layer" style:visibility={highReady ? 'hidden' : 'visible'}>{#key previewAttempt}
          {@const attempt = previewAttempt}
          <Preview urgent token={post.previewToken} alt={`${post.site} #${post.postId}`} priority="visible"
            onready={(size, token) => previewReady(size, token, attempt)} onfailure={(_, token) => previewFailed(token, attempt)} />
        {/key}</div>
        {#if requestedVariant !== null}
          {@const quality = requestedVariant}
          {#key quality}
          <div class="viewer-layer" style:visibility={highReady ? 'visible' : 'hidden'}><Preview urgent viewerVariant={quality} token={post.previewToken} alt={`${post.site} #${post.postId} ${quality}`} priority="visible" onready={(size, token) => { if (token === post.previewToken && requestedVariant === quality) { previousReadyVariant = null; highReady = true; void recordView(token); preserveZoom(size); } }} onfailure={(_, token) => { if (token === post.previewToken && requestedVariant === quality) { const fallback = previousReadyVariant !== null && previousReadyVariant !== quality ? previousReadyVariant : null; previousReadyVariant = null; requestedVariant = fallback; highReady = false; highError = quality === 'sample' ? text.sampleViewFailed : text.viewerImageFailed; } }} /></div>
          {/key}
        {/if}
        {/key}
      </div>
    </div>
    {#if nextPrefetch}
      {#key nextPrefetch.token}
        <div hidden aria-hidden="true"><Preview token={nextPrefetch.token} viewerVariant={nextPrefetch.kind} alt="" priority="prefetch"
          onready={(_, token) => finishPrefetch(token)} onfailure={(cause, token) => finishPrefetch(token, cause === 'busy')} /></div>
      {/key}
    {/if}
    <button class="circle-button image-previous" data-ui-status={waitingDirection < 0 ? 'busy' : undefined} aria-label={text.previousImage} title={waitingDirection < 0 ? boundaryBusy ? text.viewerLoadingPage : text.viewerNavigationWaiting : text.previousImage} disabled={closeRequested || boundaryDirection < 0 || (pendingIndex ?? index) <= 0 && !hasPreviousPage} onclick={() => move(-1)}><Icon name="back" /></button>
    <button class="circle-button image-next" data-ui-status={waitingDirection > 0 ? 'busy' : undefined} aria-label={text.nextImage} title={waitingDirection > 0 ? boundaryBusy ? text.viewerLoadingPage : text.viewerNavigationWaiting : text.nextImage} disabled={closeRequested || boundaryDirection > 0 || (pendingIndex ?? index) >= posts.length - 1 && !hasNextPage} onclick={() => move(1)}><Icon name="forward" /></button>
    <span class="visually-hidden" role="status" data-status="viewer-navigation-wait">{boundaryBusy ? text.viewerLoadingPage : pendingIndex !== null ? `${text.viewerNavigationWaiting} ${pendingIndex + 1} / ${posts.length}` : ''}</span>
  </div>
  <section bind:this={viewerDetails} class="viewer-details" aria-label={text.imageDetails}>
  <div class="viewer-metadata">
    <div class="metadata-chip user"><button class="uploader-link" disabled={!onuploader || !siteCapability(post.site).uploader || !post.uploader || closeRequested || connection === 'offline'} onclick={() => requestClose(null, post.uploader)}><strong>{post.uploader || text.unknown}</strong></button><small>{text.uploader}</small></div>
    <div class="metadata-chip size"><strong>{post.width} × {post.height}</strong><small>{text.size}</small></div>
    <div class="metadata-chip rating"><strong class="thumbnail-rating" data-rating={post.contentRating} title={text[post.contentRating]}><span aria-hidden="true">{text.thumbnailRating[post.contentRating]}</span><span class="visually-hidden">{text[post.contentRating]}</span></strong><small>{text.contentRating}</small></div>
    <div class="metadata-chip score"><strong>{post.aggregateScore}</strong><small>{text.score}</small></div>
  </div>
  <div class="viewer-links" role="group" aria-label={text.viewerPostActions}>
    <button data-action="toggle-favorite" aria-pressed={favorite === null ? undefined : favorite} aria-keyshortcuts="f" title={`${favorite ? text.removeLocalFavorite : text.localFavorite} (F)`} disabled={favorite === null || favoriteBusy || closeRequested} onclick={toggleFavorite}><BusyLabel label={favorite ? text.removeLocalFavorite : text.localFavorite} busy={favoriteBusy || favoriteReading} message={favoriteBusy ? text.saving : text.loading} /></button>
    <button data-action="open-post-link" disabled={linkBusy !== null || closeRequested || !supportsDesktopAction('open_post_link') || connection === null || connection === 'offline'} onclick={() => openLink('post')}><BusyLabel label={text.postLink} busy={linkBusy === 'post'} message={text.loading} /></button>
    <button data-action="open-source-link" disabled={linkBusy !== null || closeRequested || !supportsDesktopAction('open_post_link') || !post.sourceUrl || connection === null || connection === 'offline'} onclick={() => openLink('source')}><BusyLabel label={text.sourceLink} busy={linkBusy === 'source'} message={text.loading} /></button>

    {#if linkMessage}<StatusTone kind={linkMessage === text.linkHandedOver ? 'success' : 'warning'} label={linkMessage} announce showLabel />{/if}
  </div>
  {#key `${post.site}:${post.postId}`}<ViewerAccountScore bind:this={accountScore} site={post.site} postId={post.postId} disabled={closeRequested || boundaryBusy} onsubmittingchange={(active) => { scoreSubmitting = active; }} />{/key}
  <section class="viewer-variants" aria-label={text.viewerDownloadMenu} data-file-variants>
    <div class="viewer-download-heading">
      <h3>{text.viewerDownloadMenu}</h3>
      <div class="viewer-download-feedback" tabindex="-1" data-save-status data-save-result={saveState}>
        {#if saveBusy || saveMessage}<StatusTone kind={saveBusy ? 'busy' : saveState === 'queued' ? 'success' : 'warning'} label={saveBusy ? text.viewerDownloadSubmitting : saveMessage} announce showLabel />
        {:else if connection === 'offline'}<StatusTone kind="info" label={text.variantOffline} />{/if}
        {#if saveState === 'queued' || saveState === 'unknown'}<button data-action="viewer-downloads" aria-label={text.viewerDownloads} title={text.viewerDownloads} aria-haspopup="dialog" disabled={saveBusy || closeRequested} onclick={() => { downloadsOpen = true; }}><Icon name="download" size={16} /></button>{/if}
      </div>
    </div>
    <div class="viewer-download-options">
      {#each downloadVersions as kind (kind)}
        {@const variant = post.imageVariants.find(item => item.kind === kind)}
        {@const available = preferredDownloadAvailable(kind, post.imageVariants, connection)}
        <div class="viewer-download-row" data-variant-kind={kind}>
          <div class="viewer-download-info">
            <strong>{downloadPreferenceLabel(kind)}</strong>
            <small class="notice" title={variant ? `${variant.width ?? '?'} × ${variant.height ?? '?'} · ${variant.format?.toUpperCase() ?? text.variantUnknown} · ${formatDownloadBytes(variant.sizeBytes ?? -1)}` : text.variantUnknown}>
              {#if variant}{variant.width && variant.height ? `${variant.width} × ${variant.height}` : text.variantUnknown} · {variant.format?.toUpperCase() ?? text.variantUnknown} · {formatDownloadBytes(variant.sizeBytes ?? -1)}
              {:else}{text.variantUnknown}{/if}
            </small>
            <small class="variant-reason">{!available ? connection === 'offline' ? text.variantOffline : connection === null ? text.variantPathUnknown : text.variantUnavailable : ''}</small>
          </div>
          <button class="download-version" data-action={`save-${kind}`} aria-label={text.viewerDownloadVersion(downloadPreferenceLabel(kind))} disabled={saveBusy || closeRequested || !available} onclick={() => { void saveImage(kind); }}><Icon name="download" size={16} />{text.viewerDownloadMenu}</button>
        </div>
      {/each}
    </div>
  </section>
  {#if boundaryError}<p class="error" role="alert">{boundaryError}</p>{/if}
  {#if artists.length}<p class="viewer-artists notice" data-artist-tags>{text.artistTags} · {artists.map(tag => tag.replaceAll('_', ' ')).join('、')}</p>{/if}
  {#if previewPhase !== 'idle'}<div class="viewer-feedback" tabindex="-1" data-status="viewer-preview-feedback">
    {#if previewPhase === 'failed'}<p class="error" role="alert">{text.previewRetryFailed}</p><button data-action="retry-viewer-preview" disabled={closeRequested} onclick={retryPreview}>{text.retryPreview}</button>
    {:else if previewPhase === 'retrying'}<span data-status="viewer-preview-loading"><StatusTone label={text.previewRetrying} announce /></span>
    {:else}<span data-status="viewer-preview-restored"><StatusTone kind="success" label={text.previewRestored} announce /></span>{/if}
  </div>{/if}
  {#if favoriteError}<div class="viewer-feedback"><p role="alert" class="error">{favoriteError}</p><button data-action="retry-favorite-state" disabled={favoriteReading || favoriteBusy || closeRequested} onclick={retryFavorite}>{text.retryFavoriteRead}</button></div>{/if}
  {#if closeError}<p role="alert" class="error">{closeError}</p>{/if}
  {#if viewError}<p role="alert" class="error">{viewError}<button data-action="retry-view-history" disabled={viewBusy} onclick={() => recordView(post.previewToken)}>{text.retryViewRecord}</button></p>{/if}
  {#if previousViewError}<p role="alert" class="error">{previousViewError}</p>{/if}
  </section>
  </div>
  <div class="viewer-footer">
  <strong class="viewer-tags-heading">{text.tags} · {post.tags.length}</strong>
  {#key `${post.site}:${post.postId}`}
  <div class="viewer-tags" aria-label={text.tags}>
    {#each post.tags as tag}
      {@const kind = tagKind(post.tagTypes[tag])}
      {@const label = tagLabel(kind)}
      {@const icon = tagIcons.get(kind)}
      {@const name = tag.replaceAll('_', ' ')}
      <button class="viewer-tag-tile tag-colored" data-tag-type={kind} disabled={closeRequested || !tagAllowed(tag)}
        onclick={() => searchImageTag(tag)} title={name} aria-label={`${text.searchTag}：${tag}（${label}）`}>
        <span class="viewer-tag-name">{name}</span>
        <span class="viewer-tag-kind">{#if icon}<Icon name={icon} size={12} />{/if}{label}</span>
      </button>
    {:else}
      <span>{text.noTags}</span>
    {/each}
  </div>
  {/key}
  </div>
</dialog>
{#if downloadsOpen}<Downloads initialTask={saveTask} mode={connection === 'offline' ? 'offline' : 'live'} connection={connection === 'offline' ? 'auto' : connection ?? 'auto'} onactivitychange={(active) => { if (active) ondownloadqueued?.(); }} onclose={() => { downloadsOpen = false; }} />{/if}

<style>
  .viewer-top { grid-template-columns: 40px minmax(0, 1fr) auto; }
  .viewer-identity > div { justify-content: start; }
  .viewer-position, .viewer-quality-group > span, .viewer-zoom-group > span { color: var(--muted); }
  .zoom-value { min-width: 4ch; text-align: end; font-variant-numeric: tabular-nums; }
  .viewer-quality-options { padding: 4px; border-radius: 999px; background-color: var(--canvas); }
  .viewer-quality-options button[aria-pressed="true"] {
    --control-shadow: var(--inset);
    color: var(--accent); background-color: var(--selected); font-weight: 650;
  }
  .viewer-stage { background: var(--card); }
  .viewer-image.zoom-animating { transition: transform 180ms var(--ease-out); }
  .viewer-layer { display: grid; place-items: center; }
  .viewer-loading { color: var(--muted); font-size: 13px; }
  .viewer-links, .viewer-download-heading, .viewer-download-row { height: auto; }
  .viewer-links { overflow: visible; padding-block: 10px; }
  .viewer-download-heading { min-height: 36px; gap: 8px; }
  .viewer-download-feedback { flex-wrap: wrap; max-height: none; overflow: visible; }
  .viewer-download-row { min-height: 56px; }
  .viewer-download-info { grid-template-columns: minmax(0, 1fr); }
  .viewer-download-info .variant-reason { grid-column: 1; }
  .download-version:not(:disabled) { color: var(--accent); }
  @media (max-width: 899px) {
    .viewer-top { grid-template-columns: 40px minmax(0, 1fr); }
  }
  @media (prefers-reduced-motion: no-preference) {
    .viewer-loading { animation: reveal-loading var(--motion-fast) var(--ease-out) 180ms backwards; }
    @keyframes reveal-loading { from { opacity: 0; } to { opacity: 1; } }
  }
  @media (forced-colors: active) {
    .viewer-quality-options button[aria-pressed="true"] { border-color: Highlight; }
  }
</style>
