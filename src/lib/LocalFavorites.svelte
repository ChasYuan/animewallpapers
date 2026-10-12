<script lang="ts">
  import { onMount, onDestroy, untrack, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import type { ImportReview, ExportReceipt, FavoritePage, Rating, Site, LocalFavorite } from './contracts';
  import { text } from './text';
  import SavedPostViewer from './SavedPostViewer.svelte';
  import type { ConnectionPreference, Mode } from './contracts';
  let { initialSite, rating, mode, connection, onclose, onsearch }: { initialSite: Site; rating: Rating; mode: Mode; connection: ConnectionPreference; onclose: () => void; onsearch: (site: Site, tag: string) => void } = $props();
  let opened = $state<{site: Site; postId: number} | null>(null);
  let site = $state<Site>(untrack(() => initialSite));
  let dialog: HTMLDialogElement;
  let items = $state<LocalFavorite[]>([]);
  let tagInput = $state('');
  let tag = '';
  let cursors = $state<(number | null)[]>([null]);
  let nextBefore = $state<number | null>(null);
  let busy = $state(false);
  let error = $state('');
  let selected = $state<number[]>([]);
  let confirming = $state(false);
  let resultNotice = $state('');
  let exported = $state<ExportReceipt | null>(null);
  let exportBusy = $state(false);
  let exportError = $state('');
  let exportRevision = 0;
  let importReview = $state<ImportReview | null>(null);
  let importBusy = $state(false);
  let importError = $state('');
  let importNotice = $state('');
  let importJson = '';
  let importRevision = 0;
  let revision = 0;
  function message(cause: unknown) { return typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.favoriteReadFailed; }
  async function load(reset = false, retain = false) {
    if (reset) cursors = [null];
    const current = ++revision;
    opened = null;
    selected = []; confirming = false; resultNotice = '';
    busy = true; error = ''; nextBefore = null; if (!retain) items = [];
    try {
      const result = await invoke<FavoritePage>('get_local_favorites', { query: { site, rating, tag: tag || null, before: cursors.at(-1), limit: 24 } });
      if (current === revision) { items = result.items; nextBefore = result.nextBefore; }
    } catch (cause) { if (current === revision) error = message(cause); }
    finally { if (current === revision) busy = false; }
  }
  async function finishViewer(viewed: boolean) {
    const key = opened;
    opened = null;
    if (!viewed || !key) return;
    const current = revision + 1;
    await load(false, true);
    await tick();
    if (current !== revision) return;
    const button = dialog.querySelector<HTMLButtonElement>(`[data-favorite-id="${key.postId}"] [data-action="reopen-favorite"]`)
      ?? dialog.querySelector<HTMLButtonElement>('[data-action="refresh-favorites"]');
    button?.focus();
  }
  function filter(event: SubmitEvent) { event.preventDefault(); tag = tagInput.trim(); void load(true); }
  async function exportFavorites() {
    if (busy || exportBusy) return;
    const current = ++exportRevision;
    exportBusy = true; exportError = '';
    try {
      const receipt = await invoke<ExportReceipt>('export_local_favorites');
      if (current === exportRevision) exported = receipt;
    } catch (cause) {
      if (current === exportRevision) exportError = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.favoriteExportFailed;
    } finally { if (current === exportRevision) exportBusy = false; }
  }
  function select(id: number) {
    if (busy || !items.some((item) => item.postId === id)) return;
    selected = selected.includes(id) ? selected.filter((value) => value !== id) : [...selected, id];
    confirming = false; resultNotice = '';
  }
  async function chooseImport(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    const current = ++importRevision;
    importReview = null; importJson = ''; importError = ''; importNotice = '';
    if (!file) return;
    importBusy = true;
    try {
      if (file.size > 16 * 1024 * 1024) throw new Error(text.favoriteImportLimit);
      const json = new TextDecoder('utf-8', { fatal: true }).decode(await file.arrayBuffer());
      if (current !== importRevision) return;
      const review = await invoke<ImportReview>('preview_favorite_import', { json });
      if (current === importRevision) { importJson = json; importReview = review; }
    } catch (cause) { if (current === importRevision) importError = message(cause); }
    finally { if (current === importRevision) importBusy = false; }
  }
  async function confirmImport() {
    if (!importReview || importBusy || busy) return;
    const current = ++importRevision;
    const json = importJson;
    const expected = importReview;
    importBusy = true; importError = '';
    try {
      const result = await invoke<ImportReview>('import_local_favorites', { json, expected });
      if (current === importRevision) {
        importReview = null; importJson = '';
        importNotice = `${text.favoriteImported}：${result.added} · ${text.favoriteImportExisting}：${result.existing}`;
        await load(true);
      }
    } catch (cause) {
      if (current === importRevision) { importError = message(cause); importReview = null; importJson = ''; }
    } finally { if (current === importRevision) importBusy = false; }
  }
  async function removeSelected() {
    if (busy || !confirming || selected.length === 0) return;
    const current = revision;
    const batch = { site, postIds: [...selected] };
    busy = true; error = ''; resultNotice = '';
    try {
      const count = await invoke<number>('remove_local_favorites', { batch });
      if (current === revision) {
        await load(true);
        if (current + 1 === revision) resultNotice = `${text.removedFavorites}：${count}`;
      }
    } catch (cause) { if (current === revision) error = message(cause); }
    finally { if (current === revision) busy = false; }
  }
  async function remove(item: LocalFavorite) {
    if (busy) return;
    busy = true; error = '';
    const current = revision;
    try {
      await invoke('remove_local_favorite', { key: { site: item.site, postId: item.postId } });
      if (current === revision) await load(true);
    } catch (cause) { if (current === revision) error = message(cause); }
    finally { if (current === revision) busy = false; }
  }
  onMount(() => { dialog.showModal(); void load(); });
  onDestroy(() => { ++revision; ++exportRevision; ++importRevision; importJson = ''; });
</script>

<dialog bind:this={dialog} class="favorites-panel" aria-labelledby="favorites-title" onclose={onclose}>
  <div class="panel-heading"><h2 id="favorites-title">{text.localFavorite}</h2><button class="circle-button" data-action="close-favorites" aria-label={text.close} onclick={() => dialog.close()}>×</button></div>
  <p class="notice">{text.localFavoritesHint}</p>
  <section class="favorite-export" aria-label={text.exportFavorites}>
    <p class="notice">{text.favoriteExportHint}</p>
    <button data-action="export-favorites" disabled={busy || exportBusy} onclick={exportFavorites}>{exportBusy ? text.exportingFavorites : text.exportFavorites}</button>
    {#if exportError}<p role="alert" class="error">{exportError}</p>{/if}
    {#if exported}<p role="status" data-status="favorite-export-result">{text.exportedFavorites}：{exported.count} · {exported.bytes} B</p>
      <label>{text.exportedFile}<input data-setting="favorite-export-path" readonly value={exported.path} onclick={(event) => event.currentTarget.select()} /></label>
      {#if exported.temporaryCleanupFailed}<p class="notice">{text.exportCleanupFailed}</p>{/if}
    {/if}
  </section>
  <section class="favorite-export" aria-label={text.importFavorites}>
    <p class="notice">{text.favoriteImportHint}</p>
    <label>{text.importFavorites}<input data-setting="favorite-import-file" type="file" accept=".json,application/json" disabled={importBusy} onchange={chooseImport} /></label>
    {#if importBusy}<p role="status">{text.loading}</p>{/if}
    {#if importError}<p role="alert" class="error">{importError}</p>{/if}
    {#if importReview}<p data-status="favorite-import-review">{text.favoriteImportTotal}：{importReview.total} · {text.favoriteImportAdded}：{importReview.added} · {text.favoriteImportExisting}：{importReview.existing}</p>
      <button data-action="confirm-favorite-import" disabled={busy || importBusy} onclick={confirmImport}>{text.confirmFavoriteImport}</button>
      <button data-action="cancel-favorite-import" disabled={importBusy} onclick={() => { ++importRevision; importReview = null; importJson = ''; }}>{text.cancel}</button>
    {/if}
    {#if importNotice}<p role="status" data-status="favorite-import-result">{importNotice}</p>{/if}
  </section>
  <form class="favorite-filters" onsubmit={filter}>
    <label>{text.site}<select data-setting="favorite-site" bind:value={site} disabled={busy} onchange={() => load(true)}><option value="yandere">yande.re</option><option value="konachan">Konachan</option></select></label>
    <span>{text.contentRating}：{text[rating]}</span>
    <label>{text.favoriteTag}<input data-setting="favorite-tag" bind:value={tagInput} maxlength="256" disabled={busy} /></label>
    <button data-action="filter-favorites" disabled={busy}>{text.search}</button>
    <button data-action="refresh-favorites" type="button" disabled={busy} onclick={() => load(true)}>{text.refresh}</button>
  </form>
  <div class="favorite-batch-actions">
    <button data-action="select-favorite-page" disabled={busy || items.length === 0} onclick={() => { selected = items.map((item) => item.postId); confirming = false; resultNotice = ''; }}>{text.selectFavoritePage}</button>
    <button data-action="clear-favorite-selection" disabled={busy || selected.length === 0} onclick={() => { selected = []; confirming = false; }}>{text.clearSelection}</button>
    <span data-status="favorite-selection">{text.selectedFavorites}：{selected.length}</span>
    <button data-action="review-favorite-batch" disabled={busy || selected.length === 0} onclick={() => { confirming = true; }}>{text.removeSelectedFavorites}</button>
  </div>
  {#if confirming}<section class="favorite-batch-review" aria-label={text.confirmFavoriteBatch}>
    <p>{text.favoriteBatchHint}</p><p data-status="favorite-batch-review">{site} · {selected.length} {text.count} · #{selected.join('、#')}</p>
    <button data-action="confirm-favorite-batch" disabled={busy} onclick={removeSelected}>{text.confirmFavoriteBatch}</button>
    <button data-action="cancel-favorite-batch" disabled={busy} onclick={() => { confirming = false; }}>{text.cancel}</button>
  </section>{/if}
  {#if resultNotice}<p role="status" data-status="favorite-batch-result">{resultNotice}</p>{/if}
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if opened}{#key `${opened.site}-${opened.postId}`}<SavedPostViewer selected={opened} {mode} {connection} {onsearch} onclose={finishViewer} />{/key}{/if}
  {#if busy}<p role="status">{text.loading}</p>{:else if !error && items.length === 0}<p>{text.noLocalFavorites}</p>{/if}
  <ol class="favorites-list" aria-busy={busy}>
    {#each items as item (`${item.site}-${item.postId}`)}<li data-favorite-id={item.postId}>
      <input type="checkbox" data-action="select-favorite" aria-label={`${text.selectFavorite}：${item.site} #${item.postId}`} checked={selected.includes(item.postId)} disabled={busy} onchange={() => select(item.postId)} />
      <div><strong>{item.site} #{item.postId}</strong><p>{item.width} × {item.height} · {text[item.contentRating]} · {text.score} {item.aggregateScore}</p>
        <p>{text.uploader}：{item.uploader || text.unknown}</p><p class="favorite-tags">{item.tags.join(' ') || text.noTags}</p></div>
      <button data-action="remove-favorite" disabled={busy} onclick={() => remove(item)}>{text.removeLocalFavorite}</button>
      <button data-action="reopen-favorite" disabled={busy || (opened !== null && opened.postId !== item.postId)} onclick={() => { if (!opened) opened = {site: item.site, postId: item.postId}; }}>{text.reopenPost}</button>
    </li>{/each}
  </ol>
  <footer><span>第 {cursors.length} 页 · {items.length} {text.count}</span><div>
    <button data-action="favorites-previous" disabled={busy || cursors.length === 1} onclick={() => { cursors.pop(); void load(); }}>{text.previous}</button>
    <button data-action="favorites-next" disabled={busy || !!error || nextBefore === null || cursors.length >= 1000} onclick={() => { cursors.push(nextBefore); void load(); }}>{text.next}</button>
  </div></footer>
</dialog>
