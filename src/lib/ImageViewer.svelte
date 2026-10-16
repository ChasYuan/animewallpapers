<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Preview from './Preview.svelte';
  import type { ConnectionPath, Post, ViewerVariant } from './contracts';
  import { text } from './text';
  import { imageTagQuery } from './search';
  import { canViewImage, canViewSample, clampView, fittedSize, fitView, MAX_ZOOM, panBy, wheelZoom, zoomAt, type Size } from './viewer';

  let { posts, initialIndex, onclose, onsearch, canSearch, connection = null, fallbackReason = null }: { posts: Post[]; initialIndex: number; onclose: () => void; onsearch: (tag: string) => void; canSearch: boolean; connection?: ConnectionPath | null; fallbackReason?: string | null } = $props();
  let index = $state(untrack(() => initialIndex));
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
  let requestedVariant = $state<ViewerVariant | null>(null);
  let highReady = $state(false);
  let highError = $state('');
  let previewSize = $state<Size>({width:0,height:0});
  const sampleViewAvailable = $derived(canViewSample(post.imageVariants));
  const jpegViewAvailable = $derived(canViewImage(post.imageVariants, 'jpeg'));
  const originalViewAvailable = $derived(canViewImage(post.imageVariants, 'original'));
  function requestImage(kind: ViewerVariant) { if (requestedVariant !== null) return; highError = ''; requestedVariant = kind; }
  $effect.pre(() => { void post.previewToken; requestedVariant = null; highReady = false; highError = ''; previewSize = {width:0,height:0}; });
  function returnPreview() { requestedVariant = null; highReady = false; highError = ''; imageSize = previewSize; reset(); }
  let linkBusy = $state(false);
  let saveBusy = $state(false);
  let saveMessage = $state('');
  async function saveImage(kind:'preview'|'sample'|'jpeg'|'original') {
    if (saveBusy) return;
    const token = post.previewToken;
    saveBusy = true; saveMessage = '';
    try { await invoke(kind==='original'?'save_post_original':kind==='jpeg'?'save_post_jpeg':kind==='sample'?'save_post_sample':'save_post_preview', { token }); if (post.previewToken === token) saveMessage = kind==='original'?text.saveOriginalQueued:kind==='jpeg'?text.saveJpegQueued:kind==='sample'?text.saveSampleQueued:text.savePreviewQueued; }
    catch (cause) { if (post.previewToken === token) saveMessage = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.downloadFailed; }
    finally { saveBusy = false; }
  }
  function savePreview() {return saveImage('preview');}
  function saveSample() {return saveImage('sample');}
  function saveJpeg() {return saveImage('jpeg');}
  function saveOriginal() {return saveImage('original');}
  const sampleAvailable=$derived(post.imageVariants.some(variant=>variant.kind==='sample' && variant.downloadAvailable===true));
  $effect(() => { void post.previewToken; saveMessage = ''; });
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
  let favoriteError = $state('');
  let favoriteRevision = 0;
  let viewBusy = $state(false);
  let closeRequested = $state(false);
  let pendingWrites = $state(0);
  let closeError = $state('');
  let pendingTag = $state<string | null>(null);
  function writeFailed() {
    if (closeRequested) { closeRequested = false; pendingTag = null; closeError = text.closeWriteFailed; }
  }
  let viewError = $state('');
  let recordedToken = '';
  function requestClose(tag: string | null = null) {
    pendingTag = tag;
    if (pendingWrites > 0) closeRequested = true;
    else dialog.close();
  }
  function tagLabel(kind: string | undefined) {
    return kind === 'general' ? text.tagGeneral : kind === 'artist' ? text.tagArtist : kind === 'copyright' ? text.tagCopyright : kind === 'character' ? text.tagCharacter : text.tagTypeUnknown;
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
    if (pendingTag !== null) onsearch(pendingTag);
    else onclose();
  }
  $effect(() => { if (closeRequested && pendingWrites === 0) dialog.close(); });
  $effect(() => {
    const key = { site: post.site, postId: post.postId };
    const revision = ++favoriteRevision;
    favorite = null; favoriteBusy = false; favoriteError = '';
    viewBusy = false; viewError = ''; recordedToken = '';
    void invoke<boolean>('is_local_favorite', { key }).then((value) => {
      if (revision === favoriteRevision) favorite = value;
    }).catch(() => { if (revision === favoriteRevision) favoriteError = text.favoriteReadFailed; });
    return () => { ++favoriteRevision; };
  });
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
      if (revision === favoriteRevision) favoriteError = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.favoriteWriteFailed;
    } finally { --pendingWrites; if (revision === favoriteRevision) favoriteBusy = false; }
  }
  function stopDrag() {
    if (pointer && surface.hasPointerCapture(pointer.id)) surface.releasePointerCapture(pointer.id);
    pointer = null; dragging = false;
  }
  function reset() { stopDrag(); view = fitView(); }
  function zoom(value: number) { stopDrag(); view = zoomAt(view, value, { x: 0, y: 0 }, fitted, viewport); }
  function move(delta: number) {
    if (closeRequested) return;
    const next = Math.max(0, Math.min(posts.length - 1, index + delta));
    if (next === index) return;
    reset(); imageSize = { width: 0, height: 0 }; index = next;
  }
  function navigate(event: KeyboardEvent) {
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    if (event.shiftKey && ['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(event.key)) {
      event.preventDefault(); stopDrag();
      view = panBy(view, { x: event.key === 'ArrowLeft' ? 40 : event.key === 'ArrowRight' ? -40 : 0,
        y: event.key === 'ArrowUp' ? 40 : event.key === 'ArrowDown' ? -40 : 0 }, fitted, viewport);
    } else if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      event.preventDefault(); move(event.key === 'ArrowLeft' ? -1 : 1);
    } else if (event.key === '+' || event.key === '=' || event.key === '-') {
      event.preventDefault(); zoom(view.zoom * (event.key === '-' ? 1 / 1.25 : 1.25));
    } else if (event.key === '0') {
      event.preventDefault(); reset();
    }
  }
  onMount(() => {
    dialog.showModal();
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
    <div class="metadata-chip user"><strong>{post.uploader || text.unknown}</strong><small>{text.uploader}</small></div>
    <div class="metadata-chip size"><strong>{post.width} × {post.height}</strong><small>{text.size}</small></div>
    <div class="metadata-chip rating"><strong>{text[post.contentRating]}</strong><small>{text.contentRating}</small></div>
    <div class="metadata-chip score"><strong>{post.aggregateScore}</strong><small>{text.score}</small></div>
    <button class="circle-button viewer-close" data-action="close-viewer" aria-label={text.close} onclick={() => requestClose()}>×</button>
  </div>
  <div class="viewer-stage" data-viewer-quality={highReady ? requestedVariant : 'preview'}>
    <div bind:this={surface} class="viewer-surface" class:zoomed={view.zoom > 1} class:dragging
      data-zoom={view.zoom} data-pan-x={view.x} data-pan-y={view.y}>
      <div class="viewer-image" style:transform={`translate(${view.x}px, ${view.y}px) scale(${view.zoom})`}>
        {#key post.previewToken}
        <div class="viewer-layer" style:visibility={highReady ? 'hidden' : 'visible'}><Preview token={post.previewToken} alt={`${post.site} #${post.postId}`} priority="visible" onready={(size, token) => { if (token === post.previewToken) { previewSize = size; if (!highReady) imageSize = size; void recordView(token); } }} /></div>
        {#if requestedVariant !== null}
          {@const quality = requestedVariant}
          <div class="viewer-layer" style:visibility={highReady ? 'visible' : 'hidden'}><Preview viewerVariant={quality} token={post.previewToken} alt={`${post.site} #${post.postId} ${quality}`} priority="visible" onready={(size, token) => { if (token === post.previewToken && requestedVariant === quality) { imageSize = size; highReady = true; reset(); } }} onfailure={(_, token) => { if (token === post.previewToken && requestedVariant === quality) { requestedVariant = null; highReady = false; highError = quality === 'sample' ? text.sampleViewFailed : text.viewerImageFailed; } }} /></div>
        {/if}
        {/key}
      </div>
    </div>
    <button class="circle-button image-previous" aria-label={text.previousImage} disabled={index === 0} onclick={() => move(-1)}>‹</button>
    <button class="circle-button image-next" aria-label={text.nextImage} disabled={index === posts.length - 1} onclick={() => move(1)}>›</button>
  </div>
  <div class="viewer-controls" aria-label={text.viewControls}>
    <button data-action="view-sample" disabled={!sampleViewAvailable || requestedVariant !== null || closeRequested || connection === null || connection === 'offline'} onclick={() => requestImage('sample')}>{requestedVariant === 'sample' && !highReady ? text.sampleViewLoading : text.sampleView}</button>
    <button data-action="view-jpeg" disabled={!jpegViewAvailable || requestedVariant !== null || closeRequested || connection === null || connection === 'offline'} onclick={() => requestImage('jpeg')}>{requestedVariant === 'jpeg' && !highReady ? text.viewerImageLoading : text.jpegView}</button>
    <button data-action="view-original" disabled={!originalViewAvailable || requestedVariant !== null || closeRequested || connection === null || connection === 'offline'} onclick={() => requestImage('original')}>{requestedVariant === 'original' && !highReady ? text.viewerImageLoading : text.originalView}</button>
    <button data-action="view-preview" disabled={requestedVariant === null} onclick={returnPreview}>{text.sampleViewPreview}</button>
    <button data-action="zoom-out" disabled={!ready || view.zoom === 1} onclick={() => zoom(view.zoom / 1.25)}>{text.zoomOut}</button>
    <button data-action="fit-image" disabled={!ready} onclick={reset}>{text.fitImage}</button>
    <button data-action="zoom-in" disabled={!ready || view.zoom === MAX_ZOOM} onclick={() => zoom(view.zoom * 1.25)}>{text.zoomIn}</button>
    <span>{Math.round(view.zoom * 100)}% · {text.relativeFit}</span>
    <span class="notice">{text.zoomHint}</span>
  </div>
  <p class="notice">{text.viewerImageBudgetHint}</p>
  {#if highError}<p class="notice" role="status" data-sample-error>{highError}</p>{/if}
  <p class="viewer-artists notice" data-artist-tags>{text.artistTags}：{artists.length ? artists.join('、') : text.artistUnconfirmed}</p>
  <div class="viewer-tags" aria-label={text.tags}>
    {#each post.tags as tag}<button class="tag-chip" disabled={closeRequested || !tagAllowed(tag)} onclick={() => searchImageTag(tag)} aria-label={`${text.searchTag}：${tag}`}>{tag}<small>{tagLabel(post.tagTypes[tag])}</small></button>{:else}<span>{text.noTags}</span>{/each}
  </div>
  <div class="viewer-links" aria-label={text.webLinks}>
    <button data-action="save-preview" disabled={saveBusy || closeRequested || connection === null || connection === 'offline'} onclick={savePreview}>{saveBusy ? text.savePreviewBusy : text.savePreview}</button>
    <button data-action="save-sample" disabled={saveBusy || closeRequested || connection === null || connection === 'offline' || !sampleAvailable} onclick={saveSample}>{text.saveSample}</button>
    <button data-action="save-jpeg" disabled={saveBusy || closeRequested || connection === null || connection === 'offline' || !post.imageVariants.some(variant=>variant.kind==='jpeg' && variant.downloadAvailable===true)} onclick={saveJpeg}>{text.saveJpeg}</button>
    <button data-action="save-original" disabled={saveBusy || closeRequested || connection === null || connection === 'offline' || !post.imageVariants.some(variant=>variant.kind==='original' && variant.downloadAvailable===true)} onclick={saveOriginal}>{text.saveOriginal}</button>
    <span role="status" data-save-status>{saveMessage}</span>
    <button data-action="open-post-link" disabled={linkBusy || closeRequested || connection === null || connection === 'offline'} onclick={() => openLink('post')}>{text.postLink}</button>
    <button data-action="open-source-link" disabled={linkBusy || closeRequested || !post.sourceUrl || connection === null || connection === 'offline'} onclick={() => openLink('source')}>{text.sourceLink}</button>
    <span class="notice" data-source-url>{post.sourceUrl ?? text.sourceUnavailable}</span>
    <span role="status">{linkMessage}</span>
  </div>
  {#key post.previewToken}<details class="viewer-variants" data-file-variants>
    <summary>{text.fileVariants}</summary>
    <p class="notice">{text.variantHint}</p>
    <p class="notice">{text.previewSaveHint}</p>
    <div class="variant-table"><table>
      <thead><tr><th>{text.variantKind}</th><th>{text.variantDimensions}</th><th>{text.variantFormat}</th><th>{text.variantBytes}</th></tr></thead>
      <tbody>{#each post.imageVariants as variant}<tr data-variant-kind={variant.kind}>
        <th scope="row">{variant.kind === 'preview' ? text.variantPreview : variant.kind === 'sample' ? text.variantSample : variant.kind === 'jpeg' ? text.variantJpeg : text.variantOriginal}</th>
        <td>{variant.width ?? text.variantUnknown} × {variant.height ?? text.variantUnknown}</td>
        <td>{variant.format?.toUpperCase() ?? text.variantUnknown}</td><td>{variant.sizeBytes ?? text.variantUnknown}</td>
      </tr>{/each}</tbody>
    </table></div>
  </details>{/key}
  <div class="viewer-bottom">
    <div><strong>{post.site} #{post.postId} · {index + 1} / {posts.length}</strong><p class="notice" data-viewer-resolution>{highReady ? requestedVariant === 'original' ? text.originalViewShown : requestedVariant === 'jpeg' ? text.jpegViewShown : text.sampleViewShown : text.previewOnly}</p>{#if connection}<p class="notice" data-reopen-connection={connection}>{text.activeConnection}：{connection === 'offline' ? text.offline : text[connection]}{fallbackReason ? ` · ${text.fallback}` : ''}</p>{/if}</div>
    <div class="output-actions">
      <button data-action="toggle-favorite" aria-pressed={favorite === true} disabled={favorite === null || favoriteBusy || closeRequested} onclick={toggleFavorite}>{favoriteBusy ? text.saving : favorite ? text.removeLocalFavorite : text.localFavorite}</button>
    </div>
  </div>
  {#if favoriteError}<p role="alert" class="error">{favoriteError}</p>{/if}
  {#if closeRequested}<p role="status">{text.saving}</p>{/if}
  {#if closeError}<p role="alert" class="error">{closeError}</p>{/if}
  {#if viewError}<p role="alert" class="error">{viewError}<button data-action="retry-view-history" disabled={viewBusy} onclick={() => recordView(post.previewToken)}>{text.retryViewRecord}</button></p>{/if}
</dialog>
