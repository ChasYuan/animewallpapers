<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { invoke, isTauri } from '@tauri-apps/api/core';
  import VirtualGrid from './lib/VirtualGrid.svelte';
  import ImageViewer from './lib/ImageViewer.svelte';
  import LocalFavorites from './lib/LocalFavorites.svelte';
  import SearchHistory from './lib/SearchHistory.svelte';
  import ViewHistory from './lib/ViewHistory.svelte';
  import TagSearch from './lib/TagSearch.svelte';
  import AccountCheck from './lib/AccountCheck.svelte';
  import AccountRead from './lib/AccountRead.svelte';
  import Downloads from './lib/Downloads.svelte';
  import DatabaseSnapshots from './lib/DatabaseSnapshots.svelte';
  import { startupRecoveryError } from './lib/snapshots';
  import { siteProfiles } from './lib/site-profiles';
  import type { PreviewFailure } from './lib/preview';
  import type { ConnectionPath, ConnectionPreference, DisplayPreferences, Mode, Page, Post, Rating, SavedSearch, SavedSearchAction, SearchSpec, Settings, Site } from './lib/contracts';
  import { text } from './lib/text';
  import { parseTagSearch, formatTagSearch, imageTagQuery, type TagQuery } from './lib/search';
  import { MAX_PAGE, Pagination } from './lib/pagination';
  import { restoredSearch, startupSearch } from './lib/saved-search';
  import { orderLabel } from './lib/query-order';
  import { parseScoreRange, scoreRangeLabel } from './lib/score-range';
  import { parseDimensionRange, dimensionsLabel } from './lib/dimensions';
  import { parseAspectRange, aspectRangeLabel } from './lib/aspect-range';
  import { copyDiscovery, dateInput, discoveryLabel, popularDiscovery, siteToday, type PopularPeriod } from './lib/discovery';
  import type { Discovery } from './lib/contracts';

  let site = $state<Site>('yandere');
  let accountOpen = $state(false);
  let accountReadOpen = $state(false);
  let downloadsOpen = $state(false);
  let snapshotsOpen = $state(false);
  let rating = $state<Rating>('all');
  let mode = $state<Mode>('offline');
  let connection = $state<ConnectionPreference>('auto');
  let activeConnection = $state<ConnectionPath | null>(null);
  let fallbackReason = $state<string | null>(null);
  let canNext = $state(false);
  let received = $state(0);
  let duplicates = $state(0);
  let page = $state(1);
  let posts = $state<Post[]>([]);
  let performancePreviewMode = $state<'normal' | 'placeholder' | 'lease-only'>('normal');
  let loading = $state(false);
  let error = $state('');
  let settingsReady = $state(false);
  let settingsRestored = false;
  let savingRating = $state(false);
  let settingsError = $state('');
  let startupRecovery = $state(false);
  let startupReason = $state('');
  let clearingPreviews = $state(false);
  let cacheError = $state('');
  let display = $state<DisplayPreferences>({ showInfo: true, theme: 'system', density: 'standard' });
  let savingDisplay = $state(false);
  let displayError = $state('');
  let selectedIndex = $state<number | null>(null);
  let favoritesOpen = $state(false);
  let historyOpen = $state(false);
  let viewHistoryOpen = $state(false);
  let searchInput = $state('');
  let query = $state<TagQuery>({ tags: [], excludedTags: [] });
  let scoreRange = $state<SearchSpec['aggregateScore']>(null);
  let scoreMin = $state('');
  let scoreMax = $state('');
  function restoreScoreRange(range: SearchSpec['aggregateScore']) {
    scoreRange = range ? { ...range } : null;
    scoreMin = range?.min == null ? '' : String(range.min);
    scoreMax = range?.max == null ? '' : String(range.max);
  }
  let widthRange = $state<SearchSpec['width']>(null);
  let heightRange = $state<SearchSpec['height']>(null);
  let widthMin = $state(''), widthMax = $state(''), heightMin = $state(''), heightMax = $state('');
  function restoreDimensions(spec: Pick<SearchSpec, 'width' | 'height'>) {
    widthRange = spec.width ? { ...spec.width } : null;
    heightRange = spec.height ? { ...spec.height } : null;
    widthMin = spec.width?.min == null ? '' : String(spec.width.min);
    widthMax = spec.width?.max == null ? '' : String(spec.width.max);
    heightMin = spec.height?.min == null ? '' : String(spec.height.min);
    heightMax = spec.height?.max == null ? '' : String(spec.height.max);
  }
  let aspectRange = $state<SearchSpec['aspectRatio']>(null);
  let aspectMin = $state(''), aspectMax = $state('');
  function restoreAspect(range: SearchSpec['aspectRatio']) {
    aspectRange = range ? { ...range } : null;
    aspectMin = range?.min == null ? '' : String(range.min);
    aspectMax = range?.max == null ? '' : String(range.max);
  }
  let queryLimit = $state(24);
  let direction = $state<'asc' | 'desc'>('desc');
  let sort = $state<NonNullable<SearchSpec['sort']>>('latest');
  let discovery = $state<Discovery>({ kind: 'latest' });
  const popular = $derived(discovery.kind === 'recent' || discovery.kind === 'calendar');
  let popularPeriod = $state<PopularPeriod>('recent');
  let popularDate = $state(siteToday());
  function restoreDiscovery(value?: Discovery) {
    discovery = copyDiscovery(value);
    popularPeriod = discovery.kind === 'calendar' ? discovery.period : 'recent';
    popularDate = dateInput(discovery);
  }
  function openDiscovery(next: 'latest' | 'popular' | 'score') {
    if (!settingsReady || clearingPreviews) return;
    if (next === 'popular') {
      try { discovery = popularDiscovery(popularPeriod, popularDate); }
      catch { searchError = text.popularDateInvalid; return; }
    } else discovery = { kind: 'latest' };
    queryLimit = next === 'popular' ? 40 : 24;
    query = { tags: [], excludedTags: [] }; searchInput = ''; searchError = '';
    restoreScoreRange(null); restoreDimensions({}); restoreAspect(null);
    sort = next === 'score' ? 'score' : 'latest'; direction = 'desc';
    if (next === 'popular') mode = 'live';
    void load(true);
  }
  function changePopular() {
    try { discovery = popularDiscovery(popularPeriod, popularDate); }
    catch { searchError = text.popularDateInvalid; return; }
    searchError = ''; void load(true);
  }
  let searchError = $state('');
  let querySaveError = $state('');
  let savedSearches = $state<SavedSearch[]>([]);
  let savedSearchesReady = $state(false);
  let savedSearchesBusy = $state(false);
  let savedSearchesError = $state('');
  let savedName = $state('');
  let savedDrafts = $state<Record<number, string>>({});
  let savedDialog = $state<HTMLDialogElement>();
  let settingsDialog = $state<HTMLDialogElement>();
  let helpDialog = $state<HTMLDialogElement>();
  const profile = $derived(siteProfiles[site]);
  let disposed = false;
  let performancePreviewFailure = $state<((post: Post, kind: PreviewFailure, token: string) => void) | undefined>();
  let performancePreviewReady = $state<((post: Post, size: {width: number; height: number}, token: string) => void) | undefined>();
  let generation = Date.now() * 1000;
  const pagination = new Pagination();
  const ratingOptions: Rating[] = ['all', 'safe', 'questionable', 'explicit'];

  async function load(reset = false) {
    selectedIndex = null;
    if (reset) { page = 1; activeConnection = null; pagination.reset(); }
    // 同一查询后续页固定首个成功路径，自动切换时从第一页重新读取。
    const selectedConnection = page > 1 && connection === 'auto' && activeConnection !== null && activeConnection !== 'offline'
      ? activeConnection : connection;
    const current = ++generation;
    pagination.begin({ generation: current, page, site, mode, finite: popular,
      path: mode === 'offline' ? 'offline' : selectedConnection === 'auto' ? null : selectedConnection });
    posts = [];
    canNext = false; received = 0; duplicates = 0;
    fallbackReason = null;
    error = '';
    if (!isTauri()) { error = text.browserNotice; return; }
    loading = true;
    try {
      const spec: SearchSpec = { site, rating, page, limit: queryLimit, sort, direction, discovery: copyDiscovery(discovery), aggregateScore: scoreRange, width: widthRange, height: heightRange, aspectRatio: aspectRange, ...query };
      const result = await invoke<Page>('list_posts', {
        spec, mode, generation: current, connection: selectedConnection,
      });
      if (current === generation) {
        const accepted = pagination.accept(current, result);
        if (!accepted) return;
        posts = accepted.posts; received = accepted.received;
        duplicates = accepted.duplicates; canNext = accepted.canNext;
        activeConnection = result.connection;
        fallbackReason = result.fallbackReason;
        // 仅保存被当前代次接受的成功查询，失败及未提交草稿不覆盖旧记录。
        if (settingsRestored) {
          querySaveError = '';
          try { await invoke('save_search', { spec }); }
          catch { if (!disposed && current === generation) querySaveError = text.querySaveFailed; }
        }
      }
    } catch (cause) {
      if (current === generation) {
        if (typeof cause === 'object' && cause !== null && 'code' in cause && cause.code === 'restart_query') {
          await load(true); return;
        }
        error = cause instanceof Error && cause.message === 'pagination_contract' ? text.paginationContract
          : typeof cause === 'object' && cause !== null && 'message' in cause
          ? String(cause.message) : String(cause);
      }
    } finally { if (current === generation) loading = false; }
  }
  async function initialize() {
    if (isTauri()) {
      try {
        const settings = await invoke<Settings>('get_settings');
        if (disposed) return;
        rating = settings.rating;
        display = settings.display;
        settingsRestored = true;
        const initialSearch = startupSearch(settings);
        if (initialSearch) {
          site = initialSearch.site;
          queryLimit = initialSearch.limit;
          direction = initialSearch.direction ?? 'desc';
          sort = initialSearch.sort ?? 'latest';
          restoreDiscovery(initialSearch.discovery);
          query = { tags: initialSearch.tags ?? [], excludedTags: initialSearch.excludedTags ?? [] };
          restoreScoreRange(initialSearch.aggregateScore);
          restoreDimensions(initialSearch);
          restoreAspect(initialSearch.aspectRatio);
          searchInput = formatTagSearch(query);
        }
      } catch(cause) {
        if (!disposed) {startupReason=startupRecoveryError(cause);startupRecovery = true;}
        return;
      }
    }
    if (disposed) return;
    settingsReady = true;
    if (isTauri()) void readSavedSearches();
    await load();
  }
  async function ratingChanged() {
    // 过滤立即生效；保存失败独立呈现，不伪称持久化成功。
    void load(true);
    savingRating = true;
    settingsError = '';
    try { await invoke<Settings>('save_rating', { rating }); }
    catch { if (!disposed) settingsError = text.settingsSaveFailed; }
    finally { if (!disposed) savingRating = false; }
  }
  async function clearPreviews() {
    if (!isTauri() || clearingPreviews) return;
    clearingPreviews = true;
    cacheError = '';
    ++generation;
    posts = [];
    try { await invoke('clear_preview_cache'); }
    catch { if (!disposed) cacheError = text.clearPreviewsFailed; }
    finally { if (!disposed) { clearingPreviews = false; await load(true); } }
  }
  async function displayChanged() {
    if (!isTauri() || savingDisplay) return;
    savingDisplay = true;
    displayError = '';
    try { await invoke<Settings>('save_display', { display: { ...display } }); }
    catch { if (!disposed) displayError = text.displaySaveFailed; }
    finally { if (!disposed) savingDisplay = false; }
  }
  function search(event?: SubmitEvent) {
    event?.preventDefault();
    if (popular) return;
    try {
      const nextQuery = parseTagSearch(searchInput);
      const nextRange = parseScoreRange(scoreMin, scoreMax);
      const nextWidth = parseDimensionRange(widthMin, widthMax), nextHeight = parseDimensionRange(heightMin, heightMax);
      const nextAspect = parseAspectRange(aspectMin, aspectMax);
      query = nextQuery; restoreAspect(nextAspect); restoreScoreRange(nextRange); restoreDimensions({ width: nextWidth, height: nextHeight });
    }
    catch (cause) {
      searchError = cause instanceof Error && cause.message === 'aspect_range' ? text.aspectInvalid : cause instanceof Error && cause.message === 'dimension_range' ? text.dimensionInvalid : cause instanceof Error && cause.message === 'score_range' ? text.scoreRangeInvalid : cause instanceof Error && cause.message === 'limit' ? text.searchLimit : text.searchInvalid;
      return;
    }
    searchError = '';
    searchInput = formatTagSearch(query);
    void load(true);
  }
  function siteChanged() {
    restoreDiscovery(); queryLimit = 24;
    restoreScoreRange(null);
    restoreDimensions({}); restoreAspect(null);
    // 换站点回到其最新列表；不把 yande.re 的已验证搜索能力套给其他站。
    searchInput = ''; query = { tags: [], excludedTags: [] }; searchError = ''; direction = 'desc'; sort = 'latest';
    void load(true);
  }
  function applyImageTag(selectedSite: Site, tag: string) {
    if (clearingPreviews || !settingsReady) return;
    let selectedQuery: TagQuery;
    try { selectedQuery = imageTagQuery(selectedSite, tag); }
    catch { searchError = text.searchInvalid; return; }
    selectedIndex = null; favoritesOpen = false; viewHistoryOpen = false;
    // 热门不支持标签；点图中标签时明确转入普通搜索。
    if (popular) { restoreDiscovery(); queryLimit = 24; sort = 'latest'; direction = 'desc'; }
    site = selectedSite; query = selectedQuery; searchError = '';
    restoreScoreRange(scoreRange);
    restoreDimensions({ width: widthRange, height: heightRange }); restoreAspect(aspectRange);
    searchInput = formatTagSearch(query);
    void load(true);
  }
  function currentSearch(): SearchSpec { return { site, rating, page: 1, limit: queryLimit, sort, direction, discovery: copyDiscovery(discovery), aggregateScore: scoreRange ? { ...scoreRange } : null, width: widthRange ? { ...widthRange } : null, height: heightRange ? { ...heightRange } : null, aspectRatio: aspectRange ? { ...aspectRange } : null, tags: [...query.tags], excludedTags: [...query.excludedTags] }; }
  function sortChanged() { if (sort === 'ratio') direction = 'desc'; void load(true); }
  function acceptSaved(searches: SavedSearch[]) {
    savedSearches = searches;
    savedDrafts = Object.fromEntries(searches.map((item) => [item.id, item.name]));
  }
  async function readSavedSearches() {
    if (!isTauri() || savedSearchesBusy) return;
    savedSearchesBusy = true; savedSearchesError = '';
    try {
      const result = await invoke<SavedSearch[]>('get_saved_searches');
      if (!disposed) { acceptSaved(result); savedSearchesReady = true; }
    } catch { if (!disposed) savedSearchesError = text.savedReadFailed; }
    finally { if (!disposed) savedSearchesBusy = false; }
  }
  async function changeSaved(action: SavedSearchAction) {
    if (!savedSearchesReady || savedSearchesBusy || !isTauri()) return;
    savedSearchesBusy = true; savedSearchesError = '';
    try {
      const result = await invoke<SavedSearch[]>('change_saved_search', { action });
      if (!disposed) { acceptSaved(result); if (action.kind === 'create') savedName = ''; }
    } catch (cause) {
      if (!disposed) savedSearchesError = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.savedWriteFailed;
    } finally { if (!disposed) savedSearchesBusy = false; }
  }
  function applySaved(item: SavedSearch) {
    if (clearingPreviews || savedSearchesBusy || !settingsReady) return;
    savedDialog?.close();
    applySearch(item.spec);
  }
  function applySearch(original: SearchSpec) {
    if (clearingPreviews || !settingsReady) return;
    const spec = restoredSearch(original, rating);
    site = spec.site;
    queryLimit = spec.limit;
    direction = spec.direction ?? 'desc';
    sort = spec.sort ?? 'latest';
    restoreDiscovery(spec.discovery);
    query = { tags: spec.tags ?? [], excludedTags: spec.excludedTags ?? [] };
    restoreScoreRange(spec.aggregateScore);
    restoreDimensions(spec); restoreAspect(spec.aspectRatio);
    searchInput = formatTagSearch(query); searchError = '';
    historyOpen = false;
    void load(true);
  }
  $effect(() => { document.documentElement.dataset.theme = display.theme; });
  onMount(() => {
    void initialize();
    if (import.meta.env.VITE_ANIMEWALLPAPER_PERFORMANCE === '1') {
      let active = true;
      let cleanup: (() => void) | undefined;
      void import('./lib/performance-diagnostics').then(({ installPreviewDiagnostics, DecodedGridObservation }) => {
        if (!active) return;
        const decodedGrid = new DecodedGridObservation();
        performancePreviewReady = (post, size, token) => decodedGrid.observe(post, size, token);
        performancePreviewFailure = (post, kind, token) => decodedGrid.failed(post, kind, token);
        const removeBridge = installPreviewDiagnostics(async () => {
          if (disposed) throw new Error('测量网格已卸载');
          const current = ++generation;
          decodedGrid.clear();
          selectedIndex = null; posts = []; loading = true; error = '';
          site = 'yandere'; rating = 'safe'; mode = 'live'; page = 1; canNext = false;
          try {
            const result = await invoke<{posts: Post[]; pagesRead: number; connection: ConnectionPath}>(
              'prepare_performance_live_grid', { generation: current });
            if (disposed || current !== generation) throw new Error('测量网格代次失效');
            decodedGrid.begin(result.posts);
            posts = result.posts; received = posts.length; duplicates = 0;
            activeConnection = result.connection; fallbackReason = null;
            return {posts: posts.length, pagesRead: result.pagesRead, connection: result.connection,
              postIds: posts.map(post => post.postId)};
          } catch (cause) {
            if (current === generation && !disposed) error = typeof cause === 'object' && cause !== null && 'message' in cause
              ? String(cause.message) : '真实长网格准备失败';
            throw cause;
          } finally { if (current === generation) loading = false; }
        }, () => decodedGrid.snapshot(), async (requested) => {
          if (disposed) throw new Error('测量网格已卸载');
          performancePreviewMode = requested;
          await tick();
          return requested;
        });
        cleanup = () => {removeBridge(); decodedGrid.clear(); performancePreviewReady = undefined; performancePreviewFailure = undefined;};
      });
      return () => { active = false; cleanup?.(); };
    }
  });
  onDestroy(() => { disposed = true; ++generation; if (isTauri()) void invoke('cancel_requests').catch(() => {}); });
</script>

{#if startupRecovery}
  <main class="startup-recovery" data-status="startup-recovery">
    <h1>{text.startupRecoveryTitle}</h1>
    <p role="alert">{startupReason}</p>
    {#if startupReason !== text.startupRecoveryBusy}<p>{text.startupRecoveryHint}</p>{/if}
    <button data-action="startup-recovery" onclick={()=>{snapshotsOpen=true;}}>{text.snapshots}</button>
  </main>
  {#if snapshotsOpen}<DatabaseSnapshots recoveryOnly onclose={()=>{snapshotsOpen=false;}} />{/if}
{:else}
<header class="app-header">
  <div class="brand"><h1>{profile.name}</h1><p>{profile.title}</p></div>
  <div class="header-tools">
    <TagSearch bind:value={searchInput} {site} {mode} {connection} disabled={!settingsReady || clearingPreviews || popular || site !== 'yandere' || !isTauri()} onsearch={search} />
    <button class="circle-button" aria-label={text.help} onclick={() => helpDialog?.showModal()}>?</button>
    <button class="circle-button" data-action="settings" aria-label={text.settings} onclick={() => settingsDialog?.showModal()}>⚙</button>
    <button class="circle-button account-button" data-action="account" aria-label={text.accountCheck} title={text.accountCheck} disabled={!isTauri()} onclick={() => { accountOpen = true; }}>♙</button>
    <button data-action="account-collections" disabled={!isTauri()} onclick={() => { accountReadOpen = true; }}>{text.accountReadTitle}</button>
    <button data-action="downloads" disabled={!isTauri()} onclick={() => { downloadsOpen = true; }}>{text.downloads}</button>
  </div>
</header>
<main>
  <section class="browse-heading" aria-label="发现入口">
    <div class="home-entries">
      <button class="home-entry" class:active={!popular && sort === 'latest'} data-action="latest" disabled={!settingsReady || clearingPreviews} onclick={() => openDiscovery('latest')}>{text.newest}</button>
      {#if site === 'yandere'}
        <button class="home-entry" class:active={popular} data-action="popular" disabled={!isTauri() || !settingsReady || clearingPreviews} onclick={() => openDiscovery('popular')}>{text.popular}</button>
        <button class="home-entry" class:active={!popular && sort === 'score'} data-action="score-ranking" disabled={!isTauri() || !settingsReady || clearingPreviews} onclick={() => openDiscovery('score')}>{text.scoreRanking}</button>
      {:else}
        {#each profile.entries as entry}<span title={text.discoveryPending}><button class="home-entry" disabled>{entry}<small>{text.pending}</small></button></span>{/each}
      {/if}
    </div>
    <span class="badge">{mode === 'offline' ? text.offline : text.live}</span>
  </section>
  <section class="toolbar" aria-label="浏览选项">
    <label>{text.site}<select data-setting="site" bind:value={site} disabled={!settingsReady || clearingPreviews} onchange={siteChanged}><option value="yandere">yande.re</option><option value="konachan">Konachan</option></select></label>
    <label>{text.sortBy}<select data-setting="sort" bind:value={sort} disabled={!settingsReady || clearingPreviews || popular || site !== 'yandere'} onchange={sortChanged}><option value="latest">{text.postOrder}</option><option value="score">{text.score}</option><option value="area">{text.pixelArea}</option><option value="ratio">{text.aspectRatioOrder}</option></select></label>
    <label>{text.sortDirection}<select data-setting="direction" bind:value={direction} disabled={!settingsReady || clearingPreviews || popular || site !== 'yandere'} onchange={() => load(true)}><option value="desc">{orderLabel({sort, direction:'desc'})}</option><option value="asc" disabled={sort === 'ratio'}>{orderLabel({sort, direction:'asc'})}</option></select></label>
    <label>{text.contentRating}<select data-setting="rating" bind:value={rating} disabled={!settingsReady || savingRating || clearingPreviews} onchange={ratingChanged}>{#each ratingOptions as value}<option value={value}>{text[value]}</option>{/each}</select></label>
    <button onclick={() => load()} disabled={loading || !settingsReady || clearingPreviews}>{loading ? text.loading : text.refresh}</button>
    <button data-action="saved-searches" onclick={() => savedDialog?.showModal()} disabled={!isTauri()}>{text.savedSearches}</button>
    <button data-action="search-history" onclick={() => { historyOpen = true; }} disabled={!isTauri() || !settingsReady || clearingPreviews}>{text.searchHistory}</button>
    <button data-action="view-history" onclick={() => { viewHistoryOpen = true; }} disabled={!isTauri() || !settingsReady || clearingPreviews}>{text.viewHistory}</button>
    <button data-action="local-favorites" onclick={() => { favoritesOpen = true; }} disabled={!isTauri()}>{text.localFavorite}</button>
  </section>
  {#if savedSearches.length > 0}<nav class="saved-shortcuts" aria-label={text.savedSearches}>
    {#each savedSearches as item (item.id)}<button data-saved-search={item.id} disabled={!settingsReady || clearingPreviews || savedSearchesBusy} onclick={() => applySaved(item)}>{item.name}</button>{/each}
  </nav>{/if}
  {#if popular}
    <form class="toolbar" onsubmit={(event) => { event.preventDefault(); changePopular(); }}>
      <label>{text.popularPeriod}<select data-setting="popular-period" bind:value={popularPeriod} onchange={changePopular} disabled={clearingPreviews}>
        <option value="recent">{text.popularRecent}</option><option value="day">{text.popularDay}</option><option value="week">{text.popularWeek}</option><option value="month">{text.popularMonth}</option>
      </select></label>
      {#if popularPeriod !== 'recent'}<label>{text.popularDate}<input data-setting="popular-date" type="date" min="1970-01-01" max="9999-12-31" bind:value={popularDate} disabled={clearingPreviews} /></label><button disabled={clearingPreviews}>{text.applyFilter}</button>{/if}
    </form>
    <p data-status="discovery">{discoveryLabel({ discovery })}</p>
    <p class="notice">{text.popularScope} {discovery.kind === 'recent' ? text.popularRecentHint : text.popularCalendarHint}</p>
    {#if mode === 'offline'}<p class="notice">{text.popularOfflineHint}</p>{/if}
  {:else}
  <details class="advanced-filters" data-action="advanced-filters">
  <summary>{text.advancedFilters}{scoreRange || widthRange || heightRange || aspectRange ? ` · ${text.activeFilters}` : ''}</summary>
  <form class="toolbar score-filter" aria-label={text.scoreFilter} onsubmit={search}>
    <label>{text.scoreMinimum}<input data-setting="score-min" inputmode="numeric" maxlength="12" bind:value={scoreMin} placeholder={text.unlimited} disabled={!settingsReady || clearingPreviews || site !== 'yandere'} /></label>
    <label>{text.scoreMaximum}<input data-setting="score-max" inputmode="numeric" maxlength="12" bind:value={scoreMax} placeholder={text.unlimited} disabled={!settingsReady || clearingPreviews || site !== 'yandere'} /></label>
    <button type="submit" data-action="apply-score" disabled={!settingsReady || clearingPreviews || site !== 'yandere'}>{text.applyFilter}</button>
    <span class="notice" data-status="score-range">{scoreRangeLabel(scoreRange) || text.scoreRangeHint}</span>
  </form>
  <form class="toolbar score-filter" aria-label={text.dimensionFilter} onsubmit={search}>
    <label>{text.widthMinimum}<input data-setting="width-min" inputmode="numeric" maxlength="6" bind:value={widthMin} placeholder={text.unlimited} disabled={!isTauri() || !settingsReady || clearingPreviews || site !== 'yandere'} /></label>
    <label>{text.widthMaximum}<input data-setting="width-max" inputmode="numeric" maxlength="6" bind:value={widthMax} placeholder={text.unlimited} disabled={!isTauri() || !settingsReady || clearingPreviews || site !== 'yandere'} /></label>
    <label>{text.heightMinimum}<input data-setting="height-min" inputmode="numeric" maxlength="6" bind:value={heightMin} placeholder={text.unlimited} disabled={!isTauri() || !settingsReady || clearingPreviews || site !== 'yandere'} /></label>
    <label>{text.heightMaximum}<input data-setting="height-max" inputmode="numeric" maxlength="6" bind:value={heightMax} placeholder={text.unlimited} disabled={!isTauri() || !settingsReady || clearingPreviews || site !== 'yandere'} /></label>
    <button type="submit" data-action="apply-dimensions" disabled={!isTauri() || !settingsReady || clearingPreviews || site !== 'yandere'}>{text.applyFilter}</button>
    <span class="notice" data-status="dimensions">{dimensionsLabel({ width: widthRange, height: heightRange })}</span>
  </form>
  <p class="notice">{text.dimensionHint}</p>
  <form class="toolbar score-filter" aria-label={text.aspectFilter} onsubmit={search}>
    <label>{text.aspectMinimum}<input data-setting="aspect-min" inputmode="decimal" maxlength="7" bind:value={aspectMin} placeholder={text.unlimited} disabled={!isTauri() || !settingsReady || clearingPreviews || site !== 'yandere'} /></label>
    <label>{text.aspectMaximum}<input data-setting="aspect-max" inputmode="decimal" maxlength="7" bind:value={aspectMax} placeholder={text.unlimited} disabled={!isTauri() || !settingsReady || clearingPreviews || site !== 'yandere'} /></label>
    <button type="submit" data-action="apply-aspect" disabled={!isTauri() || !settingsReady || clearingPreviews || site !== 'yandere'}>{text.applyFilter}</button>
    <span class="notice" data-status="aspect">{aspectRangeLabel(aspectRange)}</span>
  </form>
  <p class="notice">{text.aspectHint}</p>
  {#if sort === 'area'}<p class="notice" data-status="area-scope">{text.areaHint}</p>{/if}
  {#if sort === 'ratio'}<p class="notice" data-status="ratio-scope">{text.ratioHint}</p>{/if}
  </details>
  {/if}
  <div class="browse-status"><p class="notice">{mode === 'offline' ? text.offlineNotice : text.liveNotice}</p>
  {#if activeConnection && !loading && !error}<p class="notice connection-status" data-connection={activeConnection}>{text.activeConnection}：{activeConnection === 'offline' ? text.offline : text[activeConnection]}{fallbackReason ? ` · ${text.fallback}` : ''}</p>{/if}</div>
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if searchError}<p role="alert" class="error">{searchError}</p>{/if}
  {#if querySaveError}<p role="alert" class="error">{querySaveError}</p>{/if}
  <p class="notice">{text.queryRestoreHint}</p>
  {#if !popular}<p class="notice search-status">{site === 'yandere' ? mode === 'offline' ? text.offlineSearchHint : text.searchHint : text.searchUnavailable}{formatTagSearch(query) ? ` · ${text.currentSearch}：${formatTagSearch(query)}` : ''}</p>{/if}
  {#if settingsError}<p role="alert" class="error">{settingsError}</p>{/if}
  {#if cacheError}<p role="alert" class="error">{cacheError}</p>{/if}
  <VirtualGrid {posts} {loading} showInfo={display.showInfo} density={display.density} renderPreviews={import.meta.env.VITE_ANIMEWALLPAPER_PERFORMANCE !== '1' || performancePreviewMode !== 'placeholder'} leaseOnly={import.meta.env.VITE_ANIMEWALLPAPER_PERFORMANCE === '1' && performancePreviewMode === 'lease-only'} onselect={(post) => { selectedIndex = posts.indexOf(post); }} onpreviewready={import.meta.env.VITE_ANIMEWALLPAPER_PERFORMANCE === '1' ? performancePreviewReady : undefined} onpreviewfailure={import.meta.env.VITE_ANIMEWALLPAPER_PERFORMANCE === '1' ? performancePreviewFailure : undefined} />
  {#if !loading && !error && duplicates > 0}<p class="notice" role="status" data-status="duplicates">{text.duplicates}：{duplicates} {text.count}{posts.length === 0 ? ` · ${text.duplicatePage}${canNext ? text.duplicateNext : ''}` : ''}</p>{/if}
  {#if !loading && !error && received === 0}<p>{text.empty}</p>{/if}
  {#if popular && !loading && !error}<p class="notice" data-status="popular-end">{text.popularEnd}</p>{/if}
  {#if !loading && !error && mode === 'live' && page === MAX_PAGE}<p class="notice">{text.pageLimit}</p>{/if}
  <footer><span>第 {page} 页 · {posts.length} {text.count}</span><div><button data-action="previous-page" disabled={loading || clearingPreviews || page === 1} onclick={() => { page--; void load(); }}>{text.previous}</button><button data-action="next-page" disabled={loading || clearingPreviews || !canNext || !!error} onclick={() => { page++; void load(); }}>{text.next}</button></div></footer>
</main>

<dialog bind:this={settingsDialog} class="settings-panel" aria-labelledby="settings-title">
  <div class="panel-heading"><h2 id="settings-title">{text.settings}</h2><button class="circle-button" aria-label={text.close} onclick={() => settingsDialog?.close()}>×</button></div>
  <p class="notice">{text.settingsHint}</p>
  <label>{text.data}<select data-setting="mode" bind:value={mode} disabled={!settingsReady || clearingPreviews} onchange={() => load(true)}><option value="offline">{text.offline}</option><option value="live">{text.live}</option></select></label>
  <label>{text.connection}<select data-setting="connection" bind:value={connection} disabled={mode === 'offline' || clearingPreviews} onchange={() => load(true)}><option value="auto">{text.auto}</option><option value="api">{text.api}</option><option value="webpage">{text.webpage}</option></select></label>
  <label class="checkbox-label"><input data-setting="show-info" type="checkbox" bind:checked={display.showInfo} disabled={!settingsReady || savingDisplay || !isTauri()} onchange={displayChanged} />{text.showInfo}</label>
  <label>{text.theme}<select data-setting="theme" bind:value={display.theme} disabled={!settingsReady || savingDisplay || !isTauri()} onchange={displayChanged}><option value="system">{text.systemTheme}</option><option value="light">{text.lightTheme}</option><option value="dark">{text.darkTheme}</option></select></label>
  <label>{text.density}<select data-setting="density" bind:value={display.density} disabled={!settingsReady || savingDisplay || !isTauri()} onchange={displayChanged}><option value="compact">{text.compact}</option><option value="standard">{text.standard}</option><option value="spacious">{text.spacious}</option></select></label>
  <p class="notice">{text.displayPreference}</p>
  {#if displayError}<p role="alert" class="error">{displayError}</p>{/if}
  <button data-action="clear-previews" onclick={clearPreviews} disabled={loading || !settingsReady || clearingPreviews || !isTauri()}>{clearingPreviews ? text.clearingPreviews : text.clearPreviews}</button>
  {#if cacheError}<p class="error">{cacheError}</p>{/if}
  <p class="notice">{text.themeHint}</p>
  <button data-action="database-snapshots" disabled={!isTauri()} onclick={()=>{settingsDialog?.close();snapshotsOpen=true;}}>{text.snapshots}</button>
</dialog>
<dialog bind:this={helpDialog} class="help-panel" aria-labelledby="help-title">
  <div class="panel-heading"><h2 id="help-title">{text.help}</h2><button class="circle-button" aria-label={text.close} onclick={() => helpDialog?.close()}>×</button></div>
  <p>{text.helpBody}</p><p>{text.gridKeyboardHint}</p><p class="notice">{text.helpLimit}</p>
</dialog>
<dialog bind:this={savedDialog} class="saved-panel" aria-labelledby="saved-title">
  <div class="panel-heading"><h2 id="saved-title">{text.savedSearches}</h2><button class="circle-button" data-action="close-saved" aria-label={text.close} onclick={() => savedDialog?.close()}>×</button></div>
  <p class="notice">{text.savedHint}</p>
  <form onsubmit={(event) => { event.preventDefault(); void changeSaved({ kind: 'create', name: savedName, spec: currentSearch() }); }}>
    <label>{text.searchName}<input data-setting="saved-name" bind:value={savedName} maxlength="120" disabled={!savedSearchesReady || savedSearchesBusy} /></label>
    <button data-action="create-saved" type="submit" disabled={!savedSearchesReady || savedSearchesBusy || loading || !!error || savedSearches.length >= 20}>{text.saveCurrentSearch}</button>
  </form>
  {#if savedSearchesError}<p role="alert" class="error">{savedSearchesError}</p>{/if}
  <button data-action="reload-saved" disabled={savedSearchesBusy} onclick={readSavedSearches}>{text.refresh}</button>
  {#if savedSearchesReady && savedSearches.length === 0}<p>{text.noSavedSearches}</p>{/if}
  <ol class="saved-list">
    {#each savedSearches as item, index (item.id)}<li data-saved-id={item.id}>
      <label>{text.searchName}<input bind:value={savedDrafts[item.id]} maxlength="120" disabled={savedSearchesBusy} /></label>
      <p class="notice">{siteProfiles[item.spec.site].name} · {formatTagSearch({ tags: item.spec.tags ?? [], excludedTags: item.spec.excludedTags ?? [] }) || discoveryLabel(item.spec)} · {text[item.spec.rating]} · {item.spec.discovery?.kind === 'recent' || item.spec.discovery?.kind === 'calendar' ? text.scoreDescending : orderLabel(item.spec)}{item.spec.aggregateScore ? ` · ${scoreRangeLabel(item.spec.aggregateScore)}` : ''}{dimensionsLabel(item.spec) ? ` · ${dimensionsLabel(item.spec)}` : ''}{item.spec.aspectRatio ? ` · ${aspectRangeLabel(item.spec.aspectRatio)}` : ''}</p>
      <div class="saved-actions">
        <button data-action="home-saved" aria-pressed={item.isHome} disabled={savedSearchesBusy} onclick={() => changeSaved({ kind: 'setHome', id: item.isHome ? null : item.id })}>{item.isHome ? text.cancelHomeSearch : text.setHomeSearch}</button>
        <button data-action="apply-saved" disabled={!settingsReady || savedSearchesBusy || clearingPreviews} onclick={() => applySaved(item)}>{text.applySearch}</button>
        <button data-action="rename-saved" disabled={savedSearchesBusy} onclick={() => changeSaved({ kind: 'rename', id: item.id, name: savedDrafts[item.id] })}>{text.renameSearch}</button>
        <button data-action="replace-saved" disabled={savedSearchesBusy || loading || !!error} onclick={() => changeSaved({ kind: 'replace', id: item.id, spec: currentSearch() })}>{text.replaceSearch}</button>
        <button data-action="move-saved-up" disabled={savedSearchesBusy || index === 0} onclick={() => changeSaved({ kind: 'move', id: item.id, direction: 'up' })}>{text.moveUp}</button>
        <button data-action="move-saved-down" disabled={savedSearchesBusy || index === savedSearches.length - 1} onclick={() => changeSaved({ kind: 'move', id: item.id, direction: 'down' })}>{text.moveDown}</button>
        <button data-action="delete-saved" disabled={savedSearchesBusy} onclick={() => changeSaved({ kind: 'delete', id: item.id })}>{text.removeSearch}</button>
      </div>
    </li>{/each}
  </ol>
</dialog>
{#if selectedIndex !== null && posts[selectedIndex]}<ImageViewer {posts} connection={activeConnection} {fallbackReason} initialIndex={selectedIndex} canSearch={site === 'yandere'} onsearch={(tag) => applyImageTag(site, tag)} onclose={() => { selectedIndex = null; }} />{/if}
{#if accountOpen}<AccountCheck initialSite={site} onclose={() => { accountOpen = false; }} />{/if}
{#if accountReadOpen}<AccountRead initialSite={site} {rating} onsearch={applyImageTag} onclose={() => { accountReadOpen = false; }} />{/if}
{#if downloadsOpen}<Downloads {mode} {connection} onclose={() => { downloadsOpen = false; }} />{/if}
{#if snapshotsOpen}<DatabaseSnapshots onclose={()=>{snapshotsOpen=false;}} />{/if}
{#if favoritesOpen}<LocalFavorites initialSite={site} {rating} {mode} {connection} onsearch={applyImageTag} onclose={() => { favoritesOpen = false; }} />{/if}
{#if historyOpen}<SearchHistory onclose={() => { historyOpen = false; }} onapply={applySearch} />{/if}
{#if viewHistoryOpen}<ViewHistory initialSite={site} {rating} {mode} {connection} onsearch={applyImageTag} onclose={() => { viewHistoryOpen = false; }} />{/if}
{/if}
