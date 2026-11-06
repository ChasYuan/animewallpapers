<script lang="ts">
  import Icon from './Icon.svelte';
  import { onMount, untrack } from 'svelte';
  import { invoke, supportsDesktopAction } from './desktop';
  import Preview from './Preview.svelte';
  import ViewerAccountScore from './ViewerAccountScore.svelte';
  import Downloads from './Downloads.svelte';
  import type { Site, ConnectionPath, DownloadPreference, DownloadTask, ImageVariant, Post, ViewerVariant } from './contracts';
  import { downloadPreferenceLabel, preferredDownloadAvailable, validDownloadPreference } from './download-preference';
  import { siteCapability } from './capabilities.svelte.ts';
  import { submitDownload } from './download-actions';
  import { text } from './text';
  import { tagKindLabel as tagLabel } from './tag-style';
  import { imageTagQuery } from './search';
  import { revealPanelPage } from './panel-page';
  import { downloadSubmissionError } from './download-state';
  import { canViewImage, canViewSample, imageViewIssue, clampView, fittedSize, fitView, MAX_ZOOM, panBy, wheelZoom, zoomAt, type Size } from './viewer';

  let { posts, initialIndex, onclose, onsearch, canSearch, connection = null, fallbackReason = null, onaccountchange, onuploader, onindexchange, onboundary, hasNextPage = false, hasPreviousPage = false }: { posts: Post[]; initialIndex: number; onclose: () => void; onsearch: (tag: string) => void; canSearch: boolean; connection?: ConnectionPath | null; fallbackReason?: string | null; onaccountchange?: () => void; onuploader?: (site: Site, name: string) => void; onindexchange?: (index: number) => void; onboundary?: (delta: number) => Promise<number | null>; hasNextPage?: boolean; hasPreviousPage?: boolean } = $props();
  let index = $state(untrack(() => initialIndex));
  let pendingIndex = $state<number | null>(null);
  let selectedToken = untrack(() => posts[initialIndex].previewToken);
  let boundaryBusy = $state(false), boundaryError = $state('');
  let accountScore = $state<ViewerAccountScore>();
  // 先按图片许可校正窗口索引，再更新当前图片的画质状态。
  $effect.pre(() => {
    const current = untrack(() => selectedToken);
    const next = posts.findIndex(item => item.previewToken === current);
    if (next >= 0) untrack(() => remapIndex(next));
  });
  let dialog: HTMLDialogElement;
  let surface: HTMLDivElement;
  let viewport = $state<Size>({ width: 0, height: 0 });
  let imageSize = $state<Size>({ width: 0, height: 0 });
  let view = $state(fitView());
  let dragging = $state(false);
  let pointer: { id: number; x: number; y: number } | null = null;
  const fitted = $derived(fittedSize(imageSize, viewport));
  const ready = $derived(fitted.width > 0 && fitted.height > 0);
  const post = $derived(posts[index]);
  function defaultVariant(selected: Post, path: ConnectionPath | null): ViewerVariant | null {
    return path !== null && path !== 'offline' && supportsDesktopAction('acquire_viewer_sample') && canViewSample(selected.imageVariants) ? 'sample' : null;
  }
  let requestedVariant = $state<ViewerVariant | null>(untrack(() => defaultVariant(post, connection)));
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
  const sampleViewAvailable = $derived(supportsDesktopAction('acquire_viewer_sample') && canViewSample(post.imageVariants));
  const jpegViewAvailable = $derived(supportsDesktopAction('acquire_viewer_image') && canViewImage(post.imageVariants, 'jpeg'));
  const originalViewAvailable = $derived(supportsDesktopAction('acquire_viewer_image') && canViewImage(post.imageVariants, 'original'));
  function viewHint(variants: ImageVariant[], kind: ViewerVariant) {
    if (!supportsDesktopAction(kind === 'sample' ? 'acquire_viewer_sample' : 'acquire_viewer_image')) return text.desktopActionPending;
    if (connection === null) return text.variantPathUnknown;
    if (connection === 'offline') return text.variantOffline;
    const issue = imageViewIssue(variants, kind);
    return issue === null ? text.variantViewReady : ({missing:text.variantMissing,metadata:text.variantMetadata,format:text.variantUnsupported,budget:text.variantViewBudget,unavailable:text.variantUnavailable})[issue];
  }
  function requestImage(kind: ViewerVariant) { highReady = false; highError = ''; requestedVariant = kind; imageSize = previewSize; reset(); }
  $effect.pre(() => {
    const token = post.previewToken, path = connection;
    untrack(() => {
      if (imageIdentity.token === token && imageIdentity.connection === path) return;
      imageIdentity = {token, connection: path};
      requestedVariant = defaultVariant(post, path);
      highReady = false; highError = ''; previewSize = {width:0,height:0}; previewPhase = 'idle'; previewOrigin = null;
    });
  });
  let linkBusy = $state(false);
  let saveBusy = $state(false);
  let saveMessage = $state('');
  let saveState = $state<'idle' | 'queued' | 'unknown' | 'rejected'>('idle');
  let saveRevision = 0;
  let downloadsOpen = $state(false);
  let saveTask = $state<DownloadTask | null>(null);
  let preference = $state<DownloadPreference | null>(null);
  let preferenceError = $state('');
  let preferenceReading = $state(false);
  let preferenceClosed = false;
  let preferenceRevision = 0;
  const preferredAvailable = $derived(preference !== null && preferredDownloadAvailable(preference, post.imageVariants, connection));
  async function loadPreference(focusOrigin?: Element | null) {
    const current = ++preferenceRevision;
    preference = null; preferenceError = ''; preferenceReading = true;
    try {
      const value = await invoke<unknown>('get_download_preference');
      if (!validDownloadPreference(value)) throw new Error('invalid_download_preference');
      if (!preferenceClosed && current === preferenceRevision) { preference = value; preferenceError = ''; }
    } catch { if (!preferenceClosed && current === preferenceRevision) { preference = null; preferenceError = text.downloadPreferenceReadFailed; } }
    finally { if (!preferenceClosed && current === preferenceRevision) {
      preferenceReading = false;
      if (focusOrigin !== undefined) await revealPanelPage(dialog, preferenceError ? '[data-status="viewer-preference-error"]' : preferredAvailable ? '[data-action="save-preferred"]' : connection === null || connection === 'offline' ? '[data-action="close-viewer"]' : '[data-preferred-unavailable]', 'button', focusOrigin, () => !preferenceClosed && current === preferenceRevision && !closeRequested);
    } }
  }
  async function saveImage(kind:'preview'|'sample'|'jpeg'|'original') {
    if (saveBusy || closeRequested) return;
    const selected = post, token = selected.previewToken, current = saveRevision, origin = document.activeElement;
    saveBusy = true; saveMessage = '';
    saveState = 'idle'; saveTask = null;
    try {
      const result = await submitDownload(invoke, {site:selected.site,postId:selected.postId,variant:kind,token});
      if (!previewClosed && current === saveRevision && post.previewToken === token) {
        saveState = 'queued'; saveTask = result; saveMessage = `${kind==='original'?text.saveOriginalQueued:kind==='jpeg'?text.saveJpegQueued:kind==='sample'?text.saveSampleQueued:text.savePreviewQueued} #${result.taskId}`;
      }
    }
    catch (cause) { if (!previewClosed && current === saveRevision && post.previewToken === token) {
      const failure = downloadSubmissionError(cause); saveState = failure.unknown ? 'unknown' : 'rejected'; saveMessage = failure.message;
    } }
    finally {
      saveBusy = false;
      await revealPanelPage(dialog,'[data-save-status]','button',origin,
        ()=>!previewClosed && current === saveRevision && post?.previewToken === token && !closeRequested && !!saveMessage);
    }
  }
  function savePreview() {return saveImage('preview');}
  function saveSample() {return saveImage('sample');}
  function saveJpeg() {return saveImage('jpeg');}
  function saveOriginal() {return saveImage('original');}
  function savePreferred() { if (preference !== null && preferredAvailable && !closeRequested) return saveImage(preference); }
  const sampleAvailable=$derived(post.imageVariants.some(variant=>variant.kind==='sample' && variant.downloadAvailable===true));
  $effect(() => { void post.previewToken; ++saveRevision; saveMessage = ''; saveState = 'idle'; saveTask = null; });
  let linkMessage = $state('');
  async function openLink(target: 'post' | 'source') {
    if (linkBusy) return;
    const token = post.previewToken;
    linkBusy = true; linkMessage = '';
    try { await invoke('open_post_link', { token, target }); if (post.previewToken === token) linkMessage = text.linkHandedOver; }
    catch (cause) { if (post.previewToken === token) linkMessage = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.linkOpenFailed; }
    finally { linkBusy = false; }
  }
  $effect(() => { void post.previewToken; linkMessage = ''; });
  let favorite = $state<boolean | null>(null);
  let favoriteBusy = $state(false);
  let favoriteReading = $state(false);
  let favoriteError = $state('');
  let favoriteRevision = 0;
  let favoriteReadRevision = 0;
  let viewBusy = $state(false);
  let closeRequested = $state(false);
  let pendingWrites = $state(0);
  let closeError = $state('');
  let pendingTag = $state<string | null>(null);
  let pendingUploader: {site: Site; name: string} | null = null;
  $effect(() => { const current = index; untrack(() => onindexchange?.(current)); });
  function writeFailed() {
    pendingIndex = null;
    if (closeRequested) { closeRequested = false; pendingTag = null; pendingUploader = null; closeError = text.closeWriteFailed; }
  }
  let viewError = $state('');
  let recordedToken = '';
  function requestClose(tag: string | null = null, uploader: string | null = null) {
    pendingIndex = null;
    pendingTag = tag;
    pendingUploader = uploader === null ? null : {site:post.site,name:uploader};
    if (pendingWrites > 0) closeRequested = true;
    else dialog.close();
  }
  function fileSize(bytes: number | null | undefined) {
    if (bytes == null) return text.variantUnknown;
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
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
  $effect(() => { if (closeRequested && pendingWrites === 0) dialog.close(); });
  $effect(() => {
    if (!closeRequested && pendingWrites === 0 && pendingIndex !== null) {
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
    const revision = favoriteRevision;
    viewBusy = true; viewError = ''; ++pendingWrites;
    try {
      await invoke('record_view', { token });
      if (revision === favoriteRevision) recordedToken = token;
    } catch (cause) {
      writeFailed();
      if (revision === favoriteRevision) viewError = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.viewRecordFailed;
    } finally { --pendingWrites; if (revision === favoriteRevision) viewBusy = false; }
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
  function stopDrag() {
    if (pointer && surface.hasPointerCapture(pointer.id)) surface.releasePointerCapture(pointer.id);
    pointer = null; dragging = false;
  }
  function reset() { stopDrag(); view = fitView(); }
  function zoom(value: number) { stopDrag(); view = zoomAt(view, value, { x: 0, y: 0 }, fitted, viewport); }
  function remapIndex(next: number) {
    if (pendingIndex !== null) pendingIndex += next - index;
    index = next;
  }
  function showIndex(next: number) {
    if (next === index) return;
    reset(); imageSize = { width: 0, height: 0 }; selectedToken = posts[next].previewToken; index = next;
  }
  async function navigateIndex(next: number) {
    boundaryError = '';
    if (next >= 0 && next < posts.length) { showIndex(next); return; }
    const delta = next < 0 ? -1 : 1;
    if (!onboundary || !(delta < 0 ? hasPreviousPage : hasNextPage)) return;
    boundaryBusy = true;
    try {
      const target = await onboundary(delta);
      if (!previewClosed && !closeRequested) {
        if (target !== null) showIndex(target);
        else boundaryError = text.viewerNoNewImages;
      }
    } catch (cause) {
      if (!previewClosed && !closeRequested) boundaryError = cause instanceof Error ? cause.message : String(cause);
    } finally { boundaryBusy = false; }
  }
  function move(delta: number) {
    if (closeRequested || boundaryBusy) return;
    const next = Math.max(hasPreviousPage ? -1 : 0, Math.min(posts.length - (hasNextPage ? 0 : 1), (pendingIndex ?? index) + delta));
    if (pendingWrites > 0) pendingIndex = next === index ? null : next;
    else void navigateIndex(next);
  }
  function navigate(event: KeyboardEvent) {
    if (event.defaultPrevented || event.isComposing || event.keyCode === 229) return;
    const target = event.target;
    if (target instanceof Element && (target.closest('dialog') !== dialog
      || target.closest('input, textarea, select, [role="textbox"], [role="combobox"], [role="slider"], [role="spinbutton"]')
      || target instanceof HTMLElement && target.isContentEditable)) return;
    if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 's') {
      event.preventDefault();
      if (!event.repeat) void savePreferred();
      return;
    }
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    if (event.shiftKey && ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(event.key)) {
      event.preventDefault(); stopDrag();
      view = panBy(view, { x: event.key === 'ArrowLeft' ? 40 : event.key === 'ArrowRight' ? -40 : 0,
        y: event.key === 'ArrowUp' ? 40 : event.key === 'ArrowDown' ? -40 : 0 }, fitted, viewport);
    } else if (event.key === 'ArrowLeft' || event.key === 'ArrowRight' || ['a', 'd'].includes(event.key.toLowerCase())) {
      event.preventDefault(); move(event.key === 'ArrowLeft' || event.key.toLowerCase() === 'a' ? -1 : 1);
    } else if (event.key.toLowerCase() === 's' && !event.shiftKey) {
      event.preventDefault();
      if (!event.repeat && !closeRequested && !boundaryBusy) void accountScore?.rate(3);
    } else if (event.key === '+' || event.key === '=' || event.key === '-') {
      event.preventDefault(); zoom(view.zoom * (event.key === '-' ? 1 / 1.25 : 1.25));
    } else if (event.key === '0') {
      event.preventDefault(); reset();
    }
  }
  onMount(() => {
    dialog.showModal();
    void loadPreference();
    const resize = new ResizeObserver(() => {
      viewport = { width: surface.clientWidth, height: surface.clientHeight };
      stopDrag(); view = clampView(view, fittedSize(imageSize, viewport), viewport);
    });
    resize.observe(surface);
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      if (!ready) return;
      stopDrag();
      const bounds = surface.getBoundingClientRect();
      view = zoomAt(view, wheelZoom(view.zoom, event.deltaY, event.deltaMode, viewport.height),
        { x: event.clientX - bounds.left - bounds.width / 2, y: event.clientY - bounds.top - bounds.height / 2 }, fitted, viewport);
    };
    const down = (event: PointerEvent) => {
      if (!ready || view.zoom <= 1 || event.button !== 0 || !event.isPrimary || pointer) return;
      event.preventDefault();
      surface.setPointerCapture(event.pointerId);
      pointer = { id: event.pointerId, x: event.clientX, y: event.clientY }; dragging = true;
    };
    const drag = (event: PointerEvent) => {
      if (!pointer || event.pointerId !== pointer.id) return;
      view = panBy(view, { x: event.clientX - pointer.x, y: event.clientY - pointer.y }, fitted, viewport);
      pointer.x = event.clientX; pointer.y = event.clientY;
    };
    const end = (event: PointerEvent) => { if (pointer?.id === event.pointerId) stopDrag(); };
    surface.addEventListener('wheel', wheel, { passive: false });
    surface.addEventListener('pointerdown', down);
    surface.addEventListener('pointermove', drag);
    surface.addEventListener('pointerup', end);
    surface.addEventListener('pointercancel', end);
    surface.addEventListener('lostpointercapture', end);
    return () => {
      previewClosed = true;
      preferenceClosed = true;
      ++preferenceRevision;
      stopDrag(); resize.disconnect();
      surface.removeEventListener('wheel', wheel);
      surface.removeEventListener('pointerdown', down);
      surface.removeEventListener('pointermove', drag);
      surface.removeEventListener('pointerup', end);
      surface.removeEventListener('pointercancel', end);
      surface.removeEventListener('lostpointercapture', end);
    };
  });
</script>

<dialog bind:this={dialog} class="image-viewer" aria-label={text.imageView} onclose={finishClose} onkeydown={navigate} oncancel={(event) => { event.preventDefault(); requestClose(); }}>
  <div class="viewer-top">
    <div class="metadata-chip user"><button class="uploader-link" disabled={!onuploader || !siteCapability(post.site).uploader || !post.uploader || closeRequested || connection === 'offline'} onclick={() => requestClose(null, post.uploader)}><strong>{post.uploader || text.unknown}</strong></button><small>{text.uploader}</small></div>
    <div class="metadata-chip size"><strong>{post.width} × {post.height}</strong><small>{text.size}</small></div>
    <div class="metadata-chip rating"><strong>{text[post.contentRating]}</strong><small>{text.contentRating}</small></div>
    <div class="metadata-chip score"><strong>{post.aggregateScore}</strong><small>{text.score}</small></div>
    <button class="circle-button viewer-close" data-action="close-viewer" aria-label={text.back} title={text.back} onclick={() => requestClose()}><Icon name="back" /></button>
  </div>
  <div class="viewer-stage" data-viewer-quality={highReady ? requestedVariant : 'preview'}>
    <div bind:this={surface} class="viewer-surface" class:zoomed={view.zoom > 1} class:dragging
      data-zoom={view.zoom} data-pan-x={view.x} data-pan-y={view.y}>
      <div class="viewer-image" style:transform={`translate(${view.x}px, ${view.y}px) scale(${view.zoom})`}>
        {#key post.previewToken}
        <div class="viewer-layer" style:visibility={highReady ? 'hidden' : 'visible'}>{#key previewAttempt}
          {@const attempt = previewAttempt}
          <Preview token={post.previewToken} alt={`${post.site} #${post.postId}`} priority="visible"
            onready={(size, token) => previewReady(size, token, attempt)} onfailure={(_, token) => previewFailed(token, attempt)} />
        {/key}</div>
        {#if requestedVariant !== null}
          {@const quality = requestedVariant}
          {#key quality}
          <div class="viewer-layer" style:visibility={highReady ? 'visible' : 'hidden'}><Preview viewerVariant={quality} token={post.previewToken} alt={`${post.site} #${post.postId} ${quality}`} priority="visible" onready={(size, token) => { if (token === post.previewToken && requestedVariant === quality) { imageSize = size; highReady = true; void recordView(token); reset(); } }} onfailure={(_, token) => { if (token === post.previewToken && requestedVariant === quality) { requestedVariant = null; highReady = false; highError = quality === 'sample' ? text.sampleViewFailed : text.viewerImageFailed; } }} /></div>
          {/key}
        {/if}
        {/key}
      </div>
    </div>
    <button class="circle-button image-previous" aria-label={text.previousImage} disabled={closeRequested || boundaryBusy || (pendingIndex ?? index) <= 0 && !hasPreviousPage} onclick={() => move(-1)}><Icon name="back" /></button>
    <button class="circle-button image-next" aria-label={text.nextImage} disabled={closeRequested || boundaryBusy || (pendingIndex ?? index) >= posts.length - 1 && !hasNextPage} onclick={() => move(1)}><Icon name="forward" /></button>
  </div>
  <section class="viewer-details" aria-label={text.imageDetails}>
  <div class="viewer-controls" aria-label={text.viewControls}>
    <button class:quality-active={requestedVariant === 'sample'} data-action="view-sample" title={closeRequested ? text.saving : viewHint(post.imageVariants, 'sample')} disabled={!sampleViewAvailable || requestedVariant === 'sample' || closeRequested || connection === null || connection === 'offline'} onclick={() => requestImage('sample')}>{requestedVariant === 'sample' && !highReady ? text.sampleViewLoading : text.sampleView}</button>
    <button class:quality-active={requestedVariant === 'jpeg'} data-action="view-jpeg" title={closeRequested ? text.saving : viewHint(post.imageVariants, 'jpeg')} disabled={!jpegViewAvailable || requestedVariant === 'jpeg' || closeRequested || connection === null || connection === 'offline'} onclick={() => requestImage('jpeg')}>{requestedVariant === 'jpeg' && !highReady ? text.viewerImageLoading : text.jpegView}</button>
    <button class:quality-active={requestedVariant === 'original'} data-action="view-original" title={closeRequested ? text.saving : viewHint(post.imageVariants, 'original')} disabled={!originalViewAvailable || requestedVariant === 'original' || closeRequested || connection === null || connection === 'offline'} onclick={() => requestImage('original')}>{requestedVariant === 'original' && !highReady ? text.viewerImageLoading : text.originalView}</button>
    <button data-action="zoom-out" disabled={!ready || view.zoom === 1} onclick={() => zoom(view.zoom / 1.25)}>{text.zoomOut}</button>
    <button data-action="fit-image" disabled={!ready} onclick={reset}>{text.fitImage}</button>
    <button data-action="zoom-in" disabled={!ready || view.zoom === MAX_ZOOM} onclick={() => zoom(view.zoom * 1.25)}>{text.zoomIn}</button>
    <span title={text.relativeFit}>{Math.round(view.zoom * 100)}%</span>
  </div>
  {#if highError}<p class="notice" role="status" data-sample-error>{highError}</p>{/if}
  {#if boundaryBusy}<p role="status">{text.viewerLoadingPage}</p>{/if}
  {#if boundaryError}<p class="error" role="alert">{boundaryError}</p>{/if}
  {#key `${post.site}:${post.postId}`}<ViewerAccountScore bind:this={accountScore} site={post.site} postId={post.postId} disabled={closeRequested || boundaryBusy} {onaccountchange} />{/key}
  {#if artists.length}<p class="viewer-artists notice" data-artist-tags>{text.artistTags} · {artists.map(tag => tag.replaceAll('_', ' ')).join('、')}</p>{/if}
  <div class="viewer-links" aria-label={text.webLinks}>
    <button data-action="open-post-link" disabled={linkBusy || closeRequested || !supportsDesktopAction('open_post_link') || connection === null || connection === 'offline'} onclick={() => openLink('post')}>{text.postLink}</button>
    <button data-action="open-source-link" disabled={linkBusy || closeRequested || !supportsDesktopAction('open_post_link') || !post.sourceUrl || connection === null || connection === 'offline'} onclick={() => openLink('source')}>{text.sourceLink}</button>

    <span role="status">{linkMessage}</span>
  </div>
  {#key post.previewToken}<section class="viewer-variants" data-file-variants>
    <h3>{text.viewerDownloadMenu}</h3>
    <div class="output-actions">
      <button class="primary-button" data-action="save-preferred" disabled={saveBusy || closeRequested || !preferredAvailable} onclick={() => { void savePreferred(); }} title={text.savePreferredShortcut}>{text.savePreferred}{preference !== null ? `（${downloadPreferenceLabel(preference)}）` : ''}</button>
      <button data-action="toggle-favorite" aria-pressed={favorite === null ? undefined : favorite} disabled={favorite === null || favoriteBusy || closeRequested} onclick={toggleFavorite}>{favoriteBusy ? text.saving : favoriteReading ? text.loading : favorite ? text.removeLocalFavorite : text.localFavorite}</button>
    </div>
    <div class="manual-save-actions" role="group" aria-label={text.chooseSaveVersion}>
      <button data-action="save-preview" disabled={saveBusy || closeRequested || connection === null || connection === 'offline'} onclick={savePreview}>{saveBusy ? text.savePreviewBusy : text.savePreview}</button>
      <button data-action="save-sample" disabled={saveBusy || closeRequested || connection === null || connection === 'offline' || !sampleAvailable} onclick={saveSample}>{text.saveSample}</button>
      <button data-action="save-jpeg" disabled={saveBusy || closeRequested || connection === null || connection === 'offline' || !post.imageVariants.some(variant=>variant.kind==='jpeg' && variant.downloadAvailable===true)} onclick={saveJpeg}>{text.saveJpeg}</button>
      <button data-action="save-original" disabled={saveBusy || closeRequested || connection === null || connection === 'offline' || !post.imageVariants.some(variant=>variant.kind==='original' && variant.downloadAvailable===true)} onclick={saveOriginal}>{text.saveOriginal}</button>
    </div>
    <div class="variant-table"><table>
      <thead><tr><th>{text.variantKind}</th><th>{text.variantDimensions}</th><th>{text.variantFormat}</th><th>{text.variantBytes}</th></tr></thead>
      <tbody>{#each post.imageVariants as variant}<tr data-variant-kind={variant.kind}>
        <th scope="row">{variant.kind === 'preview' ? text.variantPreview : variant.kind === 'sample' ? text.variantSample : variant.kind === 'jpeg' ? text.variantJpeg : text.variantOriginal}</th>
        <td>{variant.width ?? text.variantUnknown} × {variant.height ?? text.variantUnknown}</td>
        <td>{variant.format?.toUpperCase() ?? text.variantUnknown}</td><td>{fileSize(variant.sizeBytes)}</td>
      </tr>{/each}</tbody>
    </table></div>

  </section>{/key}
  </section>
  <div class="viewer-footer">
  <div class="viewer-tags" aria-label={text.tags}>
    {#each post.tags as tag}<button class="viewer-tag-tile tag-colored" data-tag-type={post.tagTypes[tag] ?? 'unknown'} disabled={closeRequested || !tagAllowed(tag)} onclick={() => searchImageTag(tag)} aria-label={`${text.searchTag}：${tag}（${tagLabel(post.tagTypes[tag])}）`}><span class="viewer-tag-name">{tag.replaceAll('_', ' ')}</span><span class="viewer-tag-kind">{tagLabel(post.tagTypes[tag])}</span></button>{:else}<span>{text.noTags}</span>{/each}
  </div>
  <div class="viewer-bottom">
    <div><strong>{post.site} #{post.postId} · {index + 1} / {posts.length}</strong><p class="notice" data-viewer-resolution>{highReady ? requestedVariant === 'original' ? text.originalViewShown : requestedVariant === 'jpeg' ? text.jpegViewShown : text.sampleViewShown : text.previewOnly}</p><span role="status" tabindex="-1" data-save-status data-save-result={saveState}>{saveMessage}</span>{#if saveState === 'queued' || saveState === 'unknown'}<button data-action="viewer-downloads" aria-haspopup="dialog" disabled={saveBusy || closeRequested} onclick={() => { downloadsOpen = true; }}>{text.viewerDownloads}</button>{/if}</div>

  </div>
  </div>
  {#if previewPhase !== 'idle'}<div class="viewer-feedback" tabindex="-1" data-status="viewer-preview-feedback">
    {#if previewPhase === 'failed'}<p class="error" role="alert">{text.previewRetryFailed}</p><button data-action="retry-viewer-preview" disabled={closeRequested} onclick={retryPreview}>{text.retryPreview}</button>
    {:else if previewPhase === 'retrying'}<p role="status" data-status="viewer-preview-loading">{text.previewRetrying}</p>
    {:else}<p role="status" data-status="viewer-preview-restored">{text.previewRestored}</p>{/if}
  </div>{/if}
  {#if preferenceReading}<p class="viewer-feedback notice" role="status" data-status="viewer-preference-loading">{text.downloadPreferenceLoading}</p>
  {:else if preferenceError}<div class="viewer-feedback" data-status="viewer-preference-error"><span role="status">{preferenceError}</span><button data-action="reload-viewer-download-preference" disabled={closeRequested} onclick={() => { void loadPreference(document.activeElement); }}>{text.downloadPreferenceReload}</button></div>
  {:else if preference !== null && !preferredAvailable && connection !== null && connection !== 'offline'}<p class="viewer-feedback notice" tabindex="-1" data-preferred-unavailable>{text.downloadPreferredUnavailable}</p>{/if}
  {#if favoriteError}<div class="viewer-feedback"><p role="alert" class="error">{favoriteError}</p><button data-action="retry-favorite-state" disabled={favoriteReading || favoriteBusy || closeRequested} onclick={retryFavorite}>{text.retryFavoriteRead}</button></div>{/if}
  {#if closeRequested}<p role="status">{text.saving}</p>{/if}
  {#if pendingIndex !== null}<p role="status" data-status="viewer-navigation-wait">{text.viewerNavigationWaiting} {pendingIndex + 1} / {posts.length}</p>{/if}
  {#if closeError}<p role="alert" class="error">{closeError}</p>{/if}
  {#if viewError}<p role="alert" class="error">{viewError}<button data-action="retry-view-history" disabled={viewBusy} onclick={() => recordView(post.previewToken)}>{text.retryViewRecord}</button></p>{/if}
</dialog>
{#if downloadsOpen}<Downloads initialTask={saveTask} mode={connection === 'offline' ? 'offline' : 'live'} connection={connection === 'offline' ? 'auto' : connection ?? 'auto'} onclose={() => { downloadsOpen = false; void loadPreference(); }} />{/if}
