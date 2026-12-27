<script lang="ts">
  import Icon from './Icon.svelte';
  import BusyLabel from './BusyLabel.svelte';
  import StatusTone from './StatusTone.svelte';
  import { onMount, onDestroy, untrack, tick } from 'svelte';
  import { invoke, supportsDesktopAction } from './desktop';
  import { mutationCount } from './mutation-receipt';
  import type { ImportReview, ExportReceipt, FavoriteExportDirectory, Rating, Site, LocalFavorite, LocalInteger } from './contracts';
  import { validateFavoritePage } from './local-integer';
  import { validImportReview, favoriteImportError } from './favorite-import';
  import { text } from './text';
  import SavedPostViewer from './SavedPostViewer.svelte';
  import Preview from './Preview.svelte';
  import { revealPanelPage } from './panel-page';
  import { guardFormComposition } from './form-composition';
  import { FavoritePreviewLoader, type FavoriteThumbnail } from './favorite-previews';
  import type { ConnectionPreference, Mode } from './contracts';
  let { initialSite, rating, mode, connection, onclose, onsearch, onuploader, ondownloadqueued }: { initialSite: Site; rating: Rating; mode: Mode; connection: ConnectionPreference; onclose: () => void; onuploader?: (site: Site, name: string) => void; onsearch: (site: Site, tag: string) => void; ondownloadqueued?: () => void } = $props();
  let opened = $state<{site: Site; postId: LocalInteger} | null>(null);
  let site = $state<Site>(untrack(() => initialSite));
  let dialog: HTMLDialogElement;
  let items = $state<LocalFavorite[]>([]);
  let tagInput = $state('');
  let tag = $state('');
  const filterDirty = $derived(tagInput.trim() !== tag);
  let cursors = $state<(LocalInteger | null)[]>([null]);
  let nextBefore = $state<LocalInteger | null>(null);
  let busy = $state(false);
  let error = $state('');
  let readError = $state('');
  let ready = $state(false);
  let needsMutationReadback = $state(false);
  let importBusy = $state(false);
  const listBlocked = $derived(busy || importBusy || !ready || readError !== '');
  const mutationBlocked = $derived(listBlocked || needsMutationReadback);
  let pageKey = '';
  const stale = $derived(readError !== '' && ready);
  let selected = $state<LocalInteger[]>([]);
  let confirming = $state(false);
  let resultNotice = $state('');
  let exported = $state<ExportReceipt | null>(null);
  let exportBusy = $state(false);
  let exportError = $state('');
  let exportRevision = 0;
  let exportDirectory = $state<FavoriteExportDirectory | null>(null);
  async function revealTransfer(kind:'import'|'export',current:number,origin:Element|null,selector:string) {
    await revealPanelPage(dialog,selector,'button',origin,()=>!busy&&!exportBusy&&!importBusy
      && current===(kind==='import'?importRevision:exportRevision));
  }
  function validExportDirectory(value: FavoriteExportDirectory) {
    if (typeof value?.directory !== 'string' || !value.directory || value.directory.includes('\0') || typeof value.external !== 'boolean' || typeof value.canChoose !== 'boolean') throw new Error(text.favoriteExportFailed);
    return value;
  }
  async function readExportDirectory(current: number) {
    try {
      const result = validExportDirectory(await invoke<FavoriteExportDirectory>('get_favorite_export_directory'));
      if (current === exportRevision) {
        if (result.directory !== exportDirectory?.directory || result.external !== exportDirectory?.external) exported = null;
        exportDirectory = result;
      }
    } catch {
      if (current === exportRevision) { exportDirectory = null; exportError = text.favoriteExportDirectoryReadFailed; }
    }
  }
  async function reloadExportDirectory() {
    if (busy || exportBusy) return;
    const current = ++exportRevision,origin=document.activeElement;
    exportBusy = true; exportDirectory = null; exportError = '';
    try { await readExportDirectory(current); }
    finally { if (current === exportRevision) { exportBusy = false; await revealTransfer('export',current,origin,exportError?'[data-status="favorite-export-directory-error"]':'[data-setting="favorite-export-directory"]'); } }
  }
  async function changeExportDirectory(useDefault = false) {
    if (busy || exportBusy) return;
    const current = ++exportRevision,origin=document.activeElement;
    exportBusy = true; exportError = ''; exportDirectory = null; exported = null;
    try {
      await invoke(useDefault ? 'use_default_favorite_export_directory' : 'choose_favorite_export_directory');
    } catch { if (current === exportRevision) exportError = text.favoriteExportDirectoryWriteUnknown; }
    finally {
      if (current === exportRevision) {
        await readExportDirectory(current);
        if (current === exportRevision) { exportBusy = false; await revealTransfer('export',current,origin,exportError?'[data-status="favorite-export-directory-error"]':'[data-setting="favorite-export-directory"]'); }
      }
    }
  }
  let importReview = $state<ImportReview | null>(null);
  let importError = $state('');
  let importNotice = $state('');
  let importJson = '';
  let importContext: Pick<ImportReview,'digest'|'total'> | undefined;
  let importRetry = $state(false);
  let importRevision = 0;
  let revision = 0;
  let thumbnails = $state<Record<string, FavoriteThumbnail>>({});
  let thumbnailBusy = $state(false);
  let thumbnailEnabled = $state(false);
  let thumbnailError = $state('');
  const thumbnailLoader = new FavoritePreviewLoader({
    load: (session, item) => invoke<string>('load_favorite_preview', { session, key: {site: item.site, postId: item.postId}, mode, connection }),
    cancel: session => invoke('cancel_favorite_previews', {session}),
    item: (id, value) => { thumbnails[id] = value; },
    busy: value => { thumbnailBusy = value; },
    error: message,
    failed: value => { thumbnailError = value; },
    clear: () => { thumbnails = {}; thumbnailEnabled = false; thumbnailError = ''; },
  });
  function loadThumbnails() {
    if (listBlocked || thumbnailBusy || items.length === 0) return;
    const page = [...items];
    const query = { site, rating, tag: tag || null, before: cursors.at(-1), limit: 24 };
    void thumbnailLoader.start(page, () => invoke<string>('begin_favorite_previews', {query}));
    thumbnailEnabled = true;
  }
  function message(cause: unknown, fallback: string = text.favoriteReadFailed) { return typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : fallback; }
  async function load(reset = false, revealFirst = false) {
    const origin = document.activeElement;
    thumbnailLoader.stop();
    if (reset) cursors = [null];
    const current = ++revision;
    opened = null;
    selected = []; confirming = false; resultNotice = '';
    const key = JSON.stringify([site, rating, tag, cursors.at(-1)]);
    if (key !== pageKey) { ready = false; items = []; pageKey = key; }
    busy = true; error = ''; readError = ''; nextBefore = null;
    try {
      const query = { site, rating, tag: tag || null, before: cursors.at(-1) ?? null, limit: 24 };
      const result = validateFavoritePage(await invoke<unknown>('get_local_favorites', { query }), query);
      if (current === revision) { items = result.items; nextBefore = result.nextBefore; ready = true; needsMutationReadback = false; }
    } catch (cause) { if (current === revision) readError = message(cause, text.favoriteListReadFailed); }
    finally {
      if (current === revision) {
        busy = false;
        if (revealFirst) await revealPanelPage(dialog, '[data-status="favorite-list-error"], [data-status="favorite-list-empty"], .favorites-list > li', '[data-action="reopen-favorite"]', origin, () => current === revision);
      }
    }
  }
  async function finishViewer(viewed: boolean, lastKey?: { site: Site; postId: LocalInteger }) {
    const key = lastKey ?? opened;
    const origin = document.activeElement;
    opened = null;
    if (!key) return;
    const current = revision + (viewed ? 1 : 0);
    if (viewed) await load();
    await tick();
    if (current !== revision || !dialog.open || (document.activeElement !== origin && document.activeElement !== document.body)) return;
    const button = dialog.querySelector<HTMLButtonElement>(`[data-favorite-id="${key.postId}"] [data-action="reopen-favorite"]`)
      ?? dialog.querySelector<HTMLButtonElement>('[data-action="refresh-favorites"]');
    button?.focus();
  }
  function filter(event: SubmitEvent) { event.preventDefault(); tag = tagInput.trim(); void load(true); }
  async function restoreFilter() {
    const origin = document.activeElement;
    tagInput = tag;
    await tick();
    if (dialog.open && (document.activeElement === origin || document.activeElement === document.body)) {
      dialog.querySelector<HTMLInputElement>('[data-setting="favorite-tag"]')?.focus();
    }
  }
  async function revealMutationResult(current: number, origin: Element | null, nextId: LocalInteger | null, summary = false) {
    const exportedAt = exportRevision, importedAt = importRevision;
    const id = items.some(item => item.postId === nextId) ? nextId : items[0]?.postId;
    const selector = error ? '[data-status="favorite-write-error"]'
      : readError ? '[data-status="favorite-list-error"]'
      : summary && resultNotice ? '[data-status="favorite-batch-result"]'
      : id !== undefined && id !== null ? `[data-favorite-id="${id}"]`
      : '[data-status="favorite-list-empty"]';
    await revealPanelPage(dialog, selector, '[data-action="reopen-favorite"]', origin,
      () => current === revision && !busy && !exportBusy && !importBusy && exportedAt === exportRevision && importedAt === importRevision);
  }
  async function exportFavorites() {
    if (busy || exportBusy || exportDirectory === null) return;
    const current = ++exportRevision,origin=document.activeElement;
    exportBusy = true; exportError = ''; exported = null;
    try {
      const receipt = await invoke<ExportReceipt>('export_local_favorites');
      if (current === exportRevision) exported = receipt;
    } catch (cause) {
      if (current === exportRevision) exportError = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.favoriteExportUnknown;
    } finally { if (current === exportRevision) { exportBusy = false; await revealTransfer('export',current,origin,exportError?'[data-status="favorite-export-directory-error"]':'[data-status="favorite-export-result"]'); } }
  }
  function select(id: LocalInteger) {
    if (mutationBlocked || !items.some((item) => item.postId === id)) return;
    selected = selected.includes(id) ? selected.filter((value) => value !== id) : [...selected, id];
    confirming = false; resultNotice = '';
  }
  async function chooseImport(event: Event) {
    const origin=document.activeElement;
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    const current = ++importRevision;
    importReview = null; importJson = ''; importContext = undefined; importRetry = false; importError = ''; importNotice = '';
    if (!file) { importBusy = false; return; }
    importBusy = true;
    try {
      if (file.size > 16 * 1024 * 1024) throw new Error(text.favoriteImportLimit);
      const bytes = await file.arrayBuffer();
      if (bytes.byteLength > 16 * 1024 * 1024) throw new Error(text.favoriteImportLimit);
      const json = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
      if (current !== importRevision) return;
      importJson = json; importRetry = true;
      const review = await invoke<unknown>('preview_favorite_import', { json });
      if (!validImportReview(review)) throw new Error('invalid_import_review');
      if (current === importRevision) { importReview = review; importContext = {digest:review.digest,total:review.total}; importRetry = false; }
    } catch (cause) {
      if (current === importRevision) {
        importError = cause instanceof Error && cause.message === text.favoriteImportLimit ? text.favoriteImportLimit : favoriteImportError(cause);
        if (typeof cause === 'object' && cause !== null && 'code' in cause && cause.code === 'import_format') { importJson = ''; importRetry = false; }
      }
    }
    finally { if (current === importRevision) { importBusy = false; await revealTransfer('import',current,origin,importError?'[data-status="favorite-import-error"]':'[data-status="favorite-import-review"]'); } }
  }
  async function reviewImportAgain() {
    if (!importRetry || !importJson || importBusy || busy) return;
    const current = ++importRevision, json = importJson,origin=document.activeElement;
    importBusy = true; importReview = null; importError = ''; importNotice = '';
    try {
      const result = await invoke<unknown>('preview_favorite_import',{json});
      if (!validImportReview(result,importContext)) throw new Error('invalid_import_review');
      if (current === importRevision) {
        importReview = result; importContext = {digest:result.digest,total:result.total}; importRetry = false;
        importNotice = text.favoriteImportReviewedAgain;
      }
    } catch (cause) {
      if (current === importRevision) {
        importError = favoriteImportError(cause);
        if (typeof cause === 'object' && cause !== null && 'code' in cause && cause.code === 'import_format') { importJson = ''; importContext = undefined; importRetry = false; }
      }
    }
    finally { if (current === importRevision) { importBusy = false; await revealTransfer('import',current,origin,importError?'[data-status="favorite-import-error"]':'[data-status="favorite-import-review"]'); } }
  }
  async function cancelImport() {
    if (importBusy) return;
    const current=++importRevision,origin=document.activeElement;
    importReview = null; importJson = ''; importContext = undefined; importRetry = false; importError = ''; importNotice = '';
    await revealTransfer('import',current,origin,'[data-setting="favorite-import-file"]');
  }
  async function confirmImport() {
    if (!importReview || importBusy || busy) return;
    const current = ++importRevision,origin=document.activeElement;
    const json = importJson;
    const expected = importReview;
    importBusy = true; importError = ''; importNotice = ''; importReview = null;
    try {
      const result = await invoke<unknown>('import_local_favorites', { json, expected });
      if (!validImportReview(result,expected) || result.added !== expected.added || result.existing !== expected.existing) throw new Error('invalid_import_receipt');
      if (current === importRevision) {
        importJson = ''; importContext = undefined; importRetry = false;
        importNotice = `${text.favoriteImported}：${result.added} · ${text.favoriteImportExisting}：${result.existing}`;
      }
    } catch (cause) {
      if (current === importRevision) { importError = favoriteImportError(cause,true); importRetry = true; }
    } finally {
      // 回执丢失不代表事务未提交；只读刷新当前收藏，不自动再次合并。
      if (current === importRevision) {
        await load(true);
        if (current === importRevision) {
          importBusy = false;
          await revealTransfer('import',current,origin,importError?'[data-status="favorite-import-error"]':readError?'[data-status="favorite-list-error"]':'[data-status="favorite-import-result"]');
        }
      }
    }
  }
  async function removeSelected() {
    if (mutationBlocked || !confirming || selected.length === 0) return;
    const current = revision;
    const origin = document.activeElement;
    const batch = { site, postIds: [...selected] };
    busy = true; error = ''; resultNotice = '';
    try {
      const count = mutationCount(await invoke<unknown>('remove_local_favorites', { batch }), batch.postIds.length);
      if (count === null) throw new Error('favorite_mutation_receipt_invalid');
      if (current === revision) {
        items = items.filter(item => item.site !== batch.site || !batch.postIds.includes(item.postId));
        await load(true);
        if (current + 1 === revision) {
          resultNotice = `${text.removedFavorites}：${count}`;
          await revealMutationResult(current + 1, origin, null, true);
        }
      }
    } catch {
      if (current === revision) {
        needsMutationReadback = true;
        await load(true);
        if (current + 1 === revision) {
          error = text.favoriteMutationUnknown;
          await revealMutationResult(current + 1, origin, null);
        }
      }
    }
    finally { if (current === revision) busy = false; }
  }
  async function remove(item: LocalFavorite) {
    if (mutationBlocked) return;
    const index = items.findIndex(candidate => candidate.site === item.site && candidate.postId === item.postId);
    if (index < 0) return;
    const nextId = items[index + 1]?.postId ?? items[index - 1]?.postId ?? null;
    const origin = document.activeElement;
    busy = true; error = ''; resultNotice = '';
    const current = revision;
    try {
      await invoke('remove_local_favorite', { key: { site: item.site, postId: item.postId } });
      if (current === revision) {
        const remaining = items.filter(candidate => candidate.site !== item.site || candidate.postId !== item.postId);
        items = remaining;
        if (remaining.length === 0 && cursors.length > 1) cursors.pop();
        await load(false);
        if (current + 1 === revision) {
          resultNotice = `${text.removedFavorites} · ${item.site} #${item.postId}`;
          await revealMutationResult(current + 1, origin, nextId);
        }
      }
    } catch {
      if (current === revision) {
        needsMutationReadback = true;
        await load(false);
        if (current + 1 === revision) {
          error = text.favoriteMutationUnknown;
          await revealMutationResult(current + 1, origin, nextId);
        }
      }
    }
    finally { if (current === revision) busy = false; }
  }
  onMount(() => {
    dialog.showModal(); void load();
    const current = ++exportRevision;
    void readExportDirectory(current);
  });
  onDestroy(() => { ++revision; ++exportRevision; ++importRevision; importJson = ''; importContext = undefined; thumbnailLoader.stop(); });
</script>

<dialog bind:this={dialog} class="favorites-panel" aria-labelledby="favorites-title" onclose={onclose}>
  <div class="panel-heading"><h2 id="favorites-title" title={text.localFavoritesHint}>{text.localFavorite}</h2><button class="circle-button" data-action="close-favorites" aria-label={text.close} title={text.close} onclick={() => dialog.close()}><Icon name="close" size={18} /></button></div>
  <details class="favorite-transfers">
    <summary>{text.favoriteTransfer}</summary>
  <section class="favorite-export" aria-label={text.exportFavorites}>
    <label title={text.favoriteExportDirectoryHint}>{text.favoriteExportDirectory}<input data-setting="favorite-export-directory" readonly value={exportDirectory?.directory ?? text.favoriteExportDirectoryUnknown} /></label>
    <button data-action="choose-favorite-export-directory" disabled={busy || exportBusy || !exportDirectory?.canChoose} onclick={() => changeExportDirectory()}>{text.favoriteExportChooseDirectory}</button>
    <button data-action="default-favorite-export-directory" disabled={busy || exportBusy || (exportDirectory !== null && !exportDirectory.external)} onclick={() => changeExportDirectory(true)}>{text.favoriteExportDefaultDirectory}</button>
    <button title={text.favoriteExportHint} data-action="export-favorites" disabled={busy || exportBusy || exportDirectory === null} onclick={exportFavorites}><BusyLabel label={text.exportFavorites} busy={exportBusy} message={text.exportingFavorites} /></button>
    {#if exportDirectory === null}<button data-action="reload-favorite-export-directory" disabled={busy || exportBusy} onclick={() => { void reloadExportDirectory(); }}>{text.favoriteExportDirectoryReload}</button>{/if}
    {#if exportError}<p role="alert" tabindex="-1" class="error" data-status="favorite-export-directory-error">{exportError}</p>{/if}
    {#if exported}<p role="status" tabindex="-1" data-status="favorite-export-result"><StatusTone kind="success" label={text.exportedFavorites} showLabel /> {exported.count} · {exported.bytes} B</p>
      <label>{text.exportedFile}<input data-setting="favorite-export-path" readonly value={exported.path} onclick={(event) => event.currentTarget.select()} /></label>
      {#if exported.temporaryCleanupFailed}<p class="notice">{text.exportCleanupFailed}</p>{/if}
    {/if}
  </section>
  <section class="favorite-export" aria-label={text.importFavorites}>
    <label title={supportsDesktopAction('preview_favorite_import') ? text.favoriteImportHint : text.desktopActionPending}>{text.importFavorites}<input data-setting="favorite-import-file" type="file" accept=".json,application/json" disabled={busy || importBusy || !supportsDesktopAction('preview_favorite_import')} onchange={chooseImport} /></label>
    {#if importBusy}<p role="status"><StatusTone label={text.loading} /></p>{/if}
    {#if importError}<p role="alert" tabindex="-1" class="error" data-status="favorite-import-error">{importError}</p>{/if}
    {#if importRetry}
      <p class="notice">{text.favoriteImportRetryHint}</p>
      <button data-action="review-import-again" disabled={busy || importBusy} onclick={()=>{void reviewImportAgain();}}>{text.favoriteImportReviewAgain}</button>
      <button data-action="cancel-import-file" disabled={importBusy} onclick={cancelImport}>{text.cancelFavoriteImport}</button>
    {/if}
    {#if importReview}<p tabindex="-1" data-status="favorite-import-review">{text.favoriteImportTotal}：{importReview.total} · {text.favoriteImportAdded}：{importReview.added} · {text.favoriteImportExisting}：{importReview.existing}</p>
      <button data-action="confirm-favorite-import" disabled={busy || importBusy} onclick={confirmImport}>{text.confirmFavoriteImport}</button>
      <button data-action="cancel-favorite-import" disabled={importBusy} onclick={cancelImport}>{text.cancel}</button>
    {/if}
    {#if importNotice}<p role="status" tabindex="-1" data-status="favorite-import-result"><StatusTone kind="info" label={importNotice} showLabel /></p>{/if}
  </section>
  </details>
  <form use:guardFormComposition class="favorite-filters" onsubmit={filter}>
    <label>{text.site}<select data-setting="favorite-site" bind:value={site} disabled={busy || importBusy} onchange={() => load(true)}><option value="yandere">Yande.re</option><option value="konachan">Konachan</option></select></label>
    <span>{text.contentRating}：{text[rating]}</span>
    <label>{text.favoriteTag}<input data-setting="favorite-tag" bind:value={tagInput} maxlength="256" disabled={busy || importBusy} /></label>
    <button data-action="filter-favorites" disabled={busy || importBusy}>{text.search}</button>
    <button data-action="refresh-favorites" type="button" disabled={busy || importBusy} onclick={() => load(true)}>{text.refresh}</button>
  </form>
  <p class="notice" data-status="favorite-applied-filter">{text.favoriteAppliedTag}：{tag || text.favoriteAllTags}</p>
  {#if filterDirty}<div class="favorite-filter-draft" data-status="favorite-filter-draft">
    <p class="notice">{text.favoriteFilterDraft}</p>
    <button data-action="restore-favorite-filter" disabled={busy} onclick={restoreFilter}>{text.restoreSearchDraft}</button>
  </div>{/if}
  <div class="favorite-batch-actions">
    <button data-action="select-favorite-page" disabled={mutationBlocked || items.length === 0} onclick={() => { selected = items.map((item) => item.postId); confirming = false; resultNotice = ''; }}>{text.selectFavoritePage}</button>
    <button data-action="clear-favorite-selection" disabled={busy || selected.length === 0} onclick={() => { selected = []; confirming = false; }}>{text.clearSelection}</button>
    <span data-status="favorite-selection">{text.selectedFavorites}：{selected.length}</span>
    <button data-action="review-favorite-batch" disabled={mutationBlocked || selected.length === 0} onclick={() => { confirming = true; }}>{text.removeSelectedFavorites}</button>
  </div>
  {#if confirming}<section class="favorite-batch-review" aria-label={text.confirmFavoriteBatch}>
    <p>{text.favoriteBatchHint}</p><p data-status="favorite-batch-review">{site} · {selected.length} {text.count} · #{selected.join('、#')}</p>
    <button class="danger-button" data-action="confirm-favorite-batch" disabled={mutationBlocked} onclick={removeSelected}>{text.confirmFavoriteBatch}</button>
    <button data-action="cancel-favorite-batch" disabled={busy} onclick={() => { confirming = false; }}>{text.cancel}</button>
  </section>{/if}
  {#if resultNotice}<p role="status" tabindex="-1" data-status="favorite-batch-result"><StatusTone kind="info" label={resultNotice} showLabel /></p>{/if}
  {#if error}<p role="alert" tabindex="-1" class="error" data-status="favorite-write-error">{error}</p>{/if}
  {#if needsMutationReadback}<p role="status" class="notice" data-status="favorite-mutation-unknown"><StatusTone kind="warning" label={text.favoriteMutationNeedsReadback} /></p>{/if}
  {#if readError}<p role="alert" tabindex="-1" class="error" data-status="favorite-list-error">{readError}</p>{/if}
  {#if stale}<p class="notice" data-status="favorite-list-stale">{text.favoriteListStale}</p>{/if}
  <div class="favorite-thumbnail-controls">
    <button title={text.favoriteThumbnailsHint} data-action="load-favorite-thumbnails" disabled={listBlocked || thumbnailBusy || items.length === 0} onclick={loadThumbnails}><BusyLabel label={text.favoriteThumbnailsLoad} busy={thumbnailBusy} message={text.favoriteThumbnailsLoading} /></button>
    {#if thumbnailEnabled}<button data-action="cancel-favorite-thumbnails" onclick={() => thumbnailLoader.stop()}>{text.favoriteThumbnailsHide}</button>{/if}
    {#if thumbnailError}<p role="alert" class="error">{thumbnailError}</p>{/if}
  </div>
  {#if opened}{#key `${opened.site}-${opened.postId}`}<SavedPostViewer onuploader={onuploader ? (targetSite, name) => { opened = null; onuploader(targetSite, name); } : undefined} {ondownloadqueued} selected={opened} items={items.map(item => ({ site: item.site, postId: item.postId }))} {mode} {connection} onsearch={(targetSite, tag) => { opened = null; onsearch(targetSite, tag); }} onclose={finishViewer} />{/key}{/if}
  {#if busy}<p role="status" data-status="favorite-list-loading"><StatusTone label={text.loading} /></p>{:else if ready && !readError && items.length === 0}<p class="panel-empty" tabindex="-1" data-status="favorite-list-empty">{text.noLocalFavorites}</p>{/if}
  <ol class="favorites-list" aria-busy={busy}>
    {#each items as item (`${item.site}-${item.postId}`)}<li data-favorite-id={item.postId}>
      <input type="checkbox" data-action="select-favorite" aria-label={`${text.selectFavorite}：${item.site} #${item.postId}`} checked={selected.includes(item.postId)} disabled={mutationBlocked} onchange={() => select(item.postId)} />
      {#if thumbnailEnabled}{@const thumbnail = thumbnails[String(item.postId)]}
        <div class="favorite-thumbnail" data-favorite-thumbnail={item.postId}>
          {#if thumbnail?.token}{#key thumbnail.token}<Preview token={thumbnail.token} alt={`${item.site} #${item.postId}`} priority="visible"
            onfailure={() => { if (thumbnails[String(item.postId)]?.token === thumbnail.token) thumbnails[String(item.postId)] = {token:null,error:text.favoriteThumbnailFailed}; }} />{/key}
          {:else if thumbnail?.error}<span class="failure" data-thumbnail-error>{thumbnail.error}</span>
          {:else}<StatusTone kind="info" label={text.loading} />{/if}
        </div>
      {/if}
      <div><strong>{item.site === 'yandere' ? 'Yande.re' : 'Konachan'} · #{item.postId}</strong><p>{item.width} × {item.height} · {text[item.contentRating]} · {text.score} {item.aggregateScore}</p>
        <p>{text.uploader}：{item.uploader || text.unknown}</p><p class="favorite-tags">{item.tags.join(' ') || text.noTags}</p></div>
      <button data-action="remove-favorite" disabled={mutationBlocked} onclick={() => remove(item)}>{text.removeLocalFavorite}</button>
      <button data-action="reopen-favorite" disabled={listBlocked || (opened !== null && opened.postId !== item.postId)} onclick={() => { if (!listBlocked && !opened) opened = {site: item.site, postId: item.postId}; }}>{text.reopenPost}</button>
    </li>{/each}
  </ol>
  <footer><span>第 {cursors.length} 页 · {items.length} {text.count}</span><div>
    <button data-action="favorites-previous" disabled={busy || importBusy || cursors.length === 1} onclick={() => { cursors.pop(); void load(false, true); }}>{text.previous}</button>
    <button data-action="favorites-next" disabled={busy || importBusy || !!error || nextBefore === null || cursors.length >= 1000} onclick={() => { cursors.push(nextBefore); void load(false, true); }}>{text.next}</button>
  </div></footer>
</dialog>

<style>
  .favorite-transfers { margin-bottom: 16px; }
  .favorite-transfers > summary { width: fit-content; }
  .favorite-transfers[open] > summary { margin-bottom: 12px; }
  .favorites-list li:has(input:checked) { background: var(--selected); }
  .favorites-list li { padding-inline: 8px; }
</style>
