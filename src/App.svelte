<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { invoke, isDesktop, isElectron, supportsDesktopAction } from './lib/desktop';
  import brandTile from './assets/brand-tile.png';
  import VirtualGrid from './lib/VirtualGrid.svelte';
  import ImageViewer from './lib/ImageViewer.svelte';
  import LocalFavorites from './lib/LocalFavorites.svelte';
  import SearchHistory from './lib/SearchHistory.svelte';
  import ViewHistory from './lib/ViewHistory.svelte';
  import TagSearch from './lib/TagSearch.svelte';
  import AccountLogin from './lib/AccountLogin.svelte';
  import AccountRead from './lib/AccountRead.svelte';
  import KonachanAccess from './lib/KonachanAccess.svelte';
  import Downloads from './lib/Downloads.svelte';
  import DatabaseSnapshots from './lib/DatabaseSnapshots.svelte';
  import { startupRecoveryError } from './lib/snapshots';
  import { loadCapabilities, siteCapability } from './lib/capabilities.svelte.ts';
  import { accountSession } from './lib/account-api';
  import { siteProfiles } from './lib/site-profiles';
  import type { PreviewFailure } from './lib/preview';
  import type { ConnectionPath, ConnectionPreference, DisplayPreferences, Mode, Page, Post, Rating, SavedSearch, SavedSearchAction, SearchSpec, Settings, Site } from './lib/contracts';
  import { text } from './lib/text';
  import { runningBuild, type RunningBuild } from './lib/build-identity';
  import { confirmPreference, savedRating, savedDisplay, sameDisplay, savedCacheLimit, persistentCacheStatus } from './lib/settings-persistence';
  const appInfo = __APP_INFO__;
  import { formatTagSearch, imageTagQuery, type TagQuery } from './lib/search';
  import { parseSearchSyntax } from './lib/search-syntax';
  import { MAX_PAGE, Pagination, mergePageWindow, pageAtPosition, pageLinks, parsePageInput } from './lib/pagination';
  import { restoredSearch, startupSearch, savedNameDrafts, savedActionFocus, validateSavedSearches } from './lib/saved-search';
  import type { LocalInteger } from './lib/contracts';
  import { revealPanelPage } from './lib/panel-page';
  import { revealListResult, revealListPending } from './lib/list-focus';
  import { guardFormComposition } from './lib/form-composition';
  import { orderLabel } from './lib/query-order';
  import { parseScoreRange, scoreRangeLabel } from './lib/score-range';
  import { parseDimensionRange, dimensionsLabel } from './lib/dimensions';
  import { parseAspectRange, aspectRangeLabel } from './lib/aspect-range';
  import { periodTabs, parseDateRange, formatDate, copyDiscovery, dateInput, discoveryLabel, rankedDiscovery, rankingToday, legacyRankingAlternative, type PopularPeriod } from './lib/discovery';
  import type { Discovery } from './lib/contracts';

  let site = $state<Site>('yandere');
  let accountReadOpen = $state(false);
  let accountCollectionsOpen = $state(false);
  let filterButton = $state<HTMLButtonElement>();
  let filterPanel = $state<HTMLDivElement>();
  let libraryButton = $state<HTMLButtonElement>();
  let savedManagerButton = $state<HTMLButtonElement>();
  let libraryPanel = $state<HTMLDivElement>();
  function positionPopup(button: HTMLElement | undefined, panel: HTMLElement | undefined, maximumWidth: number) {
    if (!button || !panel) return;
    const bounds = button.getBoundingClientRect();
    const top = Math.max(16, Math.min(bounds.bottom + 8, window.innerHeight - 180));
    const width = Math.min(maximumWidth, window.innerWidth - 32);
    panel.style.top = `${top}px`;
    panel.style.right = `${Math.max(16, Math.min(window.innerWidth - bounds.right, window.innerWidth - width - 16))}px`;
    panel.style.maxHeight = `${window.innerHeight - top - 16}px`;
  }
  function positionFilters() { positionPopup(filterButton, filterPanel, 620); }
  function positionLibrary() { positionPopup(libraryButton, libraryPanel, 360); }
  function dismissLibrary(event: PointerEvent) {
    if (libraryPanel?.matches(':popover-open') && event.target instanceof Node
      && !libraryPanel.contains(event.target) && !libraryButton?.contains(event.target)
      && !savedManagerButton?.contains(event.target)) libraryPanel.hidePopover();
  }
  let downloadsOpen = $state(false);
  let snapshotsOpen = $state(false);
  let rating = $state<Rating>('all');
  let mode = $state<Mode>(isElectron() ? 'offline' : 'live');
  let connection = $state<ConnectionPreference>('auto');
  let activeConnection = $state<ConnectionPath | null>(null);
  let fallbackReason = $state<string | null>(null);
  let canNext = $state(false);
  let forwardAvailable = false;
  let received = $state(0);
  let duplicates = $state(0);
  let page = $state(1);
  let posts = $state<Post[]>([]);
  let pageWindow = $state<{ page: number; posts: Post[] }[]>([]);
  let visiblePage = $state(1);
  let gridRevision = $state(0);
  let resourceGeneration = 0;
  let appendFailed = $state(false);
  let prependFailed = false;
  let performancePreviewMode = $state<'normal' | 'placeholder' | 'lease-only'>('normal');
  let loading = $state(false);
  let pendingList = $state(0);
  let listStopped = $state(false);
  let error = $state('');
  let settingsReady = $state(false);
  let settingsRestored = false;
  let savingRating = $state(false);
  let settingsError = $state('');
  let settingsNotice = $state('');
  let startupRecovery = $state(false);
  let initializationError = $state(false);
  let startupReason = $state('');
  let clearingPreviews = $state(false);
  let cacheError = $state('');
  let cachePersistent = $state<boolean | null>(null), cacheStatusBusy = $state(false);
  let cacheStatusRevision = 0;
  let cacheLimit = $state<number | undefined>(5), savingCacheLimit = $state(false), cacheLimitError = $state(''), cacheLimitNotice = $state('');
  let display = $state<DisplayPreferences>({ showInfo: true, theme: 'system', density: 'standard' });
  let savingDisplay = $state(false);
  let displayError = $state('');
  let displayNotice = $state('');
  let selectedIndex = $state<number | null>(null);
  let grid = $state<{ restorePostFocus: (post: Post) => Promise<void>; scrollToPost: (post: Post) => Promise<void>; position: () => {scrollTop: number; activeIndex: number; containerScrollTop?: number}; restorePosition: (position: {scrollTop: number; activeIndex: number; containerScrollTop?: number}) => Promise<void> }>();
  import { restorePageWindows, type BrowsingState } from './lib/navigation';
  let backStack = $state<BrowsingState[]>([]), forwardStack = $state<BrowsingState[]>([]);
  let loadedView: BrowsingState | null = null;
  let navigationBusy = $state(false), navigationError = $state('');
  let uploader = $state<string | null>(null);
  let uploaderProfile = $state<{id: number; name: string} | null>(null), uploaderError = $state('');
  let loginNotice = $state('');
  async function checkpoint(): Promise<BrowsingState | null> {
    if (!loadedView || !posts.length) return null;
    const saved = { ...loadedView, position: grid?.position() ?? loadedView.position, visiblePage, selectedIndex: loadedView.selectedIndex };
    saved.id = await invoke<number>('checkpoint_navigation', { tokens: posts.map(post => post.previewToken), keep: [...backStack, ...forwardStack].flatMap(item => item.id ? [item.id] : []) });
    return saved;
  }
  function applyBrowsingSpec(spec: SearchSpec) {
    site = spec.site; uploader = spec.uploader ?? null; queryLimit = spec.limit; sort = spec.sort ?? 'latest'; direction = spec.direction ?? 'desc';
    rating = spec.rating; restoreDiscovery(spec.discovery);
    query = {tags: spec.tags ?? [], excludedTags: spec.excludedTags ?? []};
    restoreScoreRange(spec.aggregateScore); restoreDimensions(spec); restoreAspect(spec.aspectRatio); restoreDates(spec.dateRange);
    searchInput = formatTagSearch(query); searchError = '';
  }
  async function navigateHistory(direction: 'back' | 'forward') {
    const stack = direction === 'back' ? backStack : forwardStack, target = stack.at(-1);
    if (!target?.id || loading || navigationBusy || clearingPreviews) return;
    navigationBusy = true; navigationError = '';
    const current = ++generation;
    try {
      const outgoing = await checkpoint();
      const restored = await invoke<Post[]>('restore_navigation', {id: target.id, generation: current});
      if (disposed || current !== generation) return;
      const windows = restorePageWindows(target.windows, restored, target.spec.site);
      if (direction === 'back') { backStack = backStack.slice(0, -1); if (outgoing) forwardStack = [...forwardStack, outgoing].slice(-10); }
      else { forwardStack = forwardStack.slice(0, -1); if (outgoing) backStack = [...backStack, outgoing].slice(-10); }
      applyBrowsingSpec(target.spec); mode = target.mode; connection = target.connection;
      activeConnection = target.path; fallbackReason = target.fallback; posts = restored;
      pageWindow = windows;
      page = pageWindow.at(-1)?.page ?? 1; visiblePage = target.visiblePage; canNext = target.canNext; forwardAvailable = canNext;
      resourceGeneration = current; error = ''; loading = false; pendingList = 0; appendFailed = false; listStopped = false;
      pagination.reset(); ++gridRevision; selectedIndex = null;
      loadedView = {...target, id: undefined};
      await grid?.restorePosition(target.position);
      selectedIndex = target.selectedIndex;
      void saveRating(); void readUploader();
    } catch (cause) { navigationError = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : String(cause); }
    finally { navigationBusy = false; }
  }
  function navigationKey(event: KeyboardEvent) {
    if (event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey && ['ArrowLeft', 'ArrowRight'].includes(event.key) && !document.querySelector('dialog[open]')) {
      event.preventDefault(); void navigateHistory(event.key === 'ArrowLeft' ? 'back' : 'forward');
    }
  }
  async function readUploader() {
    const name = uploader, requestedSite = site; uploaderProfile = null; uploaderError = '';
    if (!name || mode === 'offline' || !(siteCapability(requestedSite).api || isElectron() && siteCapability(requestedSite).uploader)) return;
    try { const value = await invoke<{id: number; name: string}>('get_uploader_profile', {site: requestedSite, name}); if (site === requestedSite && uploader === name) uploaderProfile = value; }
    catch (cause) { if (site === requestedSite && uploader === name) uploaderError = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : String(cause); }
  }
  function openUploader(selectedSite: Site, name: string) {
    if (loading || clearingPreviews || navigationBusy || !siteCapability(selectedSite).uploader) return;
    site = selectedSite;
    selectedIndex = null; favoritesOpen = false; viewHistoryOpen = false; accountReadOpen = false; accountCollectionsOpen = false;
    uploader = name; connection = 'auto'; mode = 'live'; query = {tags: [], excludedTags: []}; searchInput = ''; restoreDiscovery(); sort = 'latest'; direction = 'desc'; queryLimit = 24;
    restoreScoreRange(null); restoreDimensions({}); restoreAspect(null); restoreDates(null);
    void readUploader(); void load(true);
  }
  async function finishGridViewer() {
    const post = selectedIndex === null ? null : posts[selectedIndex];
    const current = generation;
    selectedIndex = null;
    if (loadedView) loadedView.selectedIndex = null;
    await tick();
    if (!disposed && current === generation && post) await grid?.restorePostFocus(post);
  }
  let favoritesOpen = $state(false);
  let historyOpen = $state(false);
  let viewHistoryOpen = $state(false);
  let searchInput = $state('');
  let query = $state<TagQuery>({ tags: [], excludedTags: [] });
  type FilterKind = 'width' | 'height' | 'aspect' | 'date' | 'score';
  let filters = $state<FilterKind[]>([]);
  // 新增条件仅提供用户选定的三项；旧规则中的比例／总分仍可查看、修改和移除。
  const filterKinds: FilterKind[] = ['width', 'height', 'date'];
  const filterLabels = { width: text.filterWidth, height: text.filterHeight, aspect: text.filterAspect, date: text.filterDate, score: text.filterScore };
  function showFilter(kind: FilterKind, enabled: boolean) {
    filters = enabled ? [...new Set([...filters, kind])] : filters.filter(item => item !== kind);
  }
  function removeFilter(kind: FilterKind) {
    showFilter(kind, false);
    if (kind === 'width') { widthMin = ''; widthMax = ''; }
    if (kind === 'height') { heightMin = ''; heightMax = ''; }
    if (kind === 'aspect') { aspectMin = ''; aspectMax = ''; }
    if (kind === 'date') { dateMin = ''; dateMax = ''; }
    if (kind === 'score') { scoreMin = ''; scoreMax = ''; }
  }
  let scoreRange = $state<SearchSpec['aggregateScore']>(null);
  let scoreMin = $state('');
  let scoreMax = $state('');
  function restoreScoreRange(range: SearchSpec['aggregateScore']) {
    showFilter('score', !!range);
    scoreRange = range ? { ...range } : null;
    scoreMin = range?.min == null ? '' : String(range.min);
    scoreMax = range?.max == null ? '' : String(range.max);
  }
  let widthRange = $state<SearchSpec['width']>(null);
  let heightRange = $state<SearchSpec['height']>(null);
  let widthMin = $state(''), widthMax = $state(''), heightMin = $state(''), heightMax = $state('');
  function restoreDimensions(spec: Pick<SearchSpec, 'width' | 'height'>) {
    showFilter('width', !!spec.width); showFilter('height', !!spec.height);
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
    showFilter('aspect', !!range);
    aspectRange = range ? { ...range } : null;
    aspectMin = range?.min == null ? '' : String(range.min);
    aspectMax = range?.max == null ? '' : String(range.max);
  }
  let dateRange = $state<SearchSpec['dateRange']>(null);
  let dateMin = $state(''), dateMax = $state('');
  function restoreDates(range: SearchSpec['dateRange']) {
    showFilter('date', !!range);
    dateRange = range ? { min: range.min ? { ...range.min } : null, max: range.max ? { ...range.max } : null } : null;
    dateMin = formatDate(range?.min); dateMax = formatDate(range?.max);
  }
  let periodOffset = $state(0);
  function selectPeriod(value: string) { popularDate = value; changePopular(); }
  function selectPeriodKind() { periodOffset = 0; selectPeriod(periodTabs(popularPeriod === 'recent' ? 'day' : popularPeriod)[0].value); }
  function selectShape(value: string) {
    aspectMin = value === 'landscape' ? '1.001' : value === 'square' ? '1' : '';
    aspectMax = value === 'portrait' ? '0.999' : value === 'square' ? '1' : '';
  }
  let queryLimit = $state(24);
  let direction = $state<'asc' | 'desc'>('desc');
  let sort = $state<NonNullable<SearchSpec['sort']>>('score');
  let discovery = $state<Discovery>(rankedDiscovery('day', rankingToday()));
  const legacyPopular = $derived(discovery.kind === 'recent' || discovery.kind === 'calendar');
  const popular = $derived(legacyPopular || discovery.kind === 'rankedPeriod');
  let popularPeriod = $state<PopularPeriod>('day');
  let popularDate = $state(rankingToday());
  const periods = $derived(periodTabs(popularPeriod === 'recent' ? 'day' : popularPeriod, periodOffset));

  function restoreDiscovery(value?: Discovery) {
    discovery = copyDiscovery(value);
    popularPeriod = discovery.kind === 'calendar' || discovery.kind === 'rankedPeriod' ? discovery.period : discovery.kind === 'recent' ? 'recent' : 'day';
    popularDate = dateInput(discovery);
  }
  function openDiscovery(next: 'latest' | 'popular') {
    if (!settingsReady || clearingPreviews) return;
    uploader = null; uploaderProfile = null;
    if (next === 'popular') {
      try {
        const period = popularPeriod === 'recent' ? 'day' : popularPeriod;
        discovery = rankedDiscovery(period, popularDate);
        popularPeriod = period;
      }
      catch { searchError = text.popularDateInvalid; return; }
    } else discovery = { kind: 'latest' };
    queryLimit = 24;
    query = { tags: [], excludedTags: [] }; searchInput = ''; searchError = '';
    restoreScoreRange(null); restoreDimensions({}); restoreAspect(null); restoreDates(null);
    sort = next === 'latest' ? 'latest' : 'score'; direction = 'desc';
    if (next === 'popular') mode = 'live';
    void load(true);
  }
  function changePopular() {
    try { discovery = rankedDiscovery(popularPeriod === 'recent' ? 'day' : popularPeriod, popularDate); }
    catch { searchError = text.popularDateInvalid; return; }
    sort = 'score'; direction = 'desc'; queryLimit = 24;
    searchError = ''; void load(true);
  }
  let searchError = $state('');
  let querySaveError = $state('');
  let savedSearches = $state<SavedSearch[]>([]);
  let savedSearchesReady = $state(false);
  let savedSearchesBusy = $state(false);
  let savedSearchesReading = $state(false);
  let savedSearchesError = $state('');
  let savedSearchesConfirmed = $state(false);
  let savedWriteError = $state('');
  let savedNotice = $state('');
  let savedFeedbackRevision = 0;
  let directSaveFeedback = $state(false);
  let bookmarkFeedbackTimer: ReturnType<typeof setTimeout> | undefined;
  let bookmarksExpanded = $state(false);
  let savedDrafts = $state<Record<string, string>>({});
  const savedDirtyCount = $derived(savedSearches.filter(item => savedDrafts[item.id] !== item.name).length);
  let settingsDialog = $state<HTMLDialogElement>();
  let helpDialog = $state<HTMLDialogElement>();
  let buildIdentity = $state<RunningBuild | null>(null);
  let buildIdentityBusy = $state(false), buildIdentityError = $state('');
  async function readBuildIdentity() {
    if (buildIdentityBusy || !isDesktop()) return;
    buildIdentityBusy = true; buildIdentityError = '';
    try {
      const identity = runningBuild(await invoke<unknown>('get_running_build'));
      if (!identity) throw new Error('invalid_build_identity');
      if (!disposed) buildIdentity = identity;
    } catch { if (!disposed) buildIdentityError = text.buildIdentityFailed; }
    finally { if (!disposed) buildIdentityBusy = false; }
  }
  function openHelp() {
    helpDialog?.showModal();
    if (!buildIdentity) void readBuildIdentity();
  }
  let tagSearch = $state<TagSearch>();
  const appliedFilters = $derived([
    formatTagSearch(query), scoreRangeLabel(scoreRange),
    dimensionsLabel({ width: widthRange, height: heightRange }), aspectRangeLabel(aspectRange),
    dateRange ? `${formatDate(dateRange.min) || "…"}～${formatDate(dateRange.max) || "…"}` : "",
  ].filter(Boolean));
  const searchDraftChanged = $derived(searchInput !== formatTagSearch(query)
    || scoreMin !== String(scoreRange?.min ?? '') || scoreMax !== String(scoreRange?.max ?? '')
    || widthMin !== String(widthRange?.min ?? '') || widthMax !== String(widthRange?.max ?? '')
    || heightMin !== String(heightRange?.min ?? '') || heightMax !== String(heightRange?.max ?? '')
    || dateMin !== formatDate(dateRange?.min) || dateMax !== formatDate(dateRange?.max)
    || aspectMin !== String(aspectRange?.min ?? '') || aspectMax !== String(aspectRange?.max ?? ''));
  async function restoreSearchDraft() {
    searchInput = formatTagSearch(query); searchError = '';
    restoreScoreRange(scoreRange); restoreDimensions({ width: widthRange, height: heightRange }); restoreAspect(aspectRange); restoreDates(dateRange);
    await tick(); tagSearch?.focusInput();
  }
  async function clearSearchFilters() {
    if (!settingsReady || clearingPreviews || popular || !siteCapability(site).browsing) return;
    query = { tags: [], excludedTags: [] };
    searchInput = ''; searchError = '';
    restoreScoreRange(null); restoreDimensions({}); restoreAspect(null); restoreDates(null);
    void load(true);
    await tick(); tagSearch?.focusInput();
  }
  const profile = $derived(siteProfiles[site]);
  let disposed = false;
  let performancePreviewFailure = $state<((post: Post, kind: PreviewFailure, token: string) => void) | undefined>();
  let firstGridPreview = false;
  function gridPreviewReady(post: Post, size: {width: number; height: number}, token: string) {
    if (!firstGridPreview) {
      firstGridPreview = true;
      performance.mark('anime:first-grid-preview');
    }
    if (import.meta.env.VITE_ANIMEWALLPAPER_PERFORMANCE === '1') performancePreviewReady?.(post, size, token);
  }
  let performancePreviewReady = $state<((post: Post, size: {width: number; height: number}, token: string) => void) | undefined>();
  let generation = Date.now() * 1000;
  const pagination = new Pagination();
  const ratingOptions: Rating[] = ['all', 'safe', 'questionable', 'explicit'];

  async function load(reset = false, focusOrigin?: Element | null, append = false, prepend = false) {
    if (navigationBusy) return;
    const navigationRequest = ++generation;
    if (!append && loadedView && posts.length && isDesktop()) {
      try { const previous = await checkpoint(); if (navigationRequest !== generation) return; if (previous) { backStack = [...backStack, previous].slice(-10); forwardStack = []; } }
      catch { if (navigationRequest !== generation) return; navigationError = '未能保存上一浏览状态'; }
    }
    selectedIndex = null;
    if (reset) { page = 1; activeConnection = null; pagination.reset(); }
    // 同一查询后续页固定首个成功路径，自动切换时从第一页重新读取。
    const selectedConnection = (append || page > 1) && connection === 'auto' && activeConnection !== null && activeConnection !== 'offline'
      ? activeConnection : connection;
    const current = ++generation;
    pagination.begin({ generation: current, page, site, mode, finite: legacyPopular,
      path: mode === 'offline' ? 'offline' : selectedConnection === 'auto' ? null : selectedConnection });
    if (!append) { posts = []; pageWindow = []; ++gridRevision; visiblePage = page; resourceGeneration = current; forwardAvailable = false; }
    appendFailed = false;
    canNext = false; received = 0; duplicates = 0;
    fallbackReason = null;
    error = ''; listStopped = false;
    if (!isDesktop()) { error = text.browserNotice; return; }
    loading = true; pendingList = current;
    if (focusOrigin !== undefined) void revealListPending(focusOrigin, () => !disposed && current === generation && loading);
    try {
      const spec: SearchSpec = { site, uploader, rating, page, limit: queryLimit, dateRange, sort, direction, discovery: copyDiscovery(discovery), aggregateScore: scoreRange, width: widthRange, height: heightRange, aspectRatio: aspectRange, ...query };
      const result = await invoke<Page>('list_posts', {
        spec, mode, generation: resourceGeneration, connection: selectedConnection,
        retainTokens: append ? posts.map(post => post.previewToken) : null,
      });
      if (current === generation) {
        pendingList = 0; loading = false;
        const accepted = pagination.accept(current, result);
        if (!accepted) return;
        const previousLastPage = pageWindow.at(-1)?.page ?? 0;
        pageWindow = mergePageWindow(append ? pageWindow : [], { page, posts: accepted.posts }, prepend);
        page = pageWindow[pageWindow.length - 1].page;
        posts = pageWindow.flatMap(item => item.posts); received = accepted.received;
        duplicates = accepted.duplicates;
        if (!prepend) forwardAvailable = accepted.canNext;
        else if (page < previousLastPage) forwardAvailable = true;
        canNext = forwardAvailable;
        activeConnection = result.connection;
        fallbackReason = result.fallbackReason;
        loadedView = { spec: JSON.parse(JSON.stringify(spec)), mode, connection, path: activeConnection, fallback: fallbackReason, windows: pageWindow.map(item => ({page: item.page, ids: item.posts.map(post => post.postId)})), canNext, visiblePage, position: {scrollTop: 0, activeIndex: 0}, selectedIndex: null };
        // 仅保存被当前代次接受的成功查询，失败及未提交草稿不覆盖旧记录。
        if (settingsRestored) {
          querySaveError = '';
          try { await invoke('save_search', { spec, generation: current }); }
          catch { if (!disposed && current === generation) querySaveError = text.querySaveFailed; }
        }
      }
    } catch (cause) {
      if (current === generation) {
        if (typeof cause === 'object' && cause !== null && 'code' in cause && cause.code === 'restart_query') {
          await load(true, focusOrigin); return;
        }
        appendFailed = append; prependFailed = prepend;
        error = cause instanceof Error && cause.message === 'pagination_contract' ? text.paginationContract
          : typeof cause === 'object' && cause !== null && 'message' in cause
          ? String(cause.message) : String(cause);
      }
    } finally { if (current === generation) {
      loading = false; pendingList = 0;
      if (focusOrigin !== undefined) await revealListResult(focusOrigin, () => !disposed && current === generation && !loading);
    } }
  }
  const lastNonEmptyPage = $derived(pageWindow.filter(item => item.posts.length > 0).at(-1)?.page ?? null);
  const knownLastPage = $derived(mode === 'offline' || legacyPopular ? 1 : !loading && !forwardAvailable ? lastNonEmptyPage : null);
  const numberedPages = $derived(pageLinks(visiblePage, knownLastPage));
  const hasFollowingPage = $derived(visiblePage < (lastNonEmptyPage ?? visiblePage) || forwardAvailable && visiblePage < MAX_PAGE);
  let pageInput = $state('');
  let pageJumpError = $state('');
  async function jumpToPage(event: SubmitEvent) {
    event.preventDefault();
    if (loading || clearingPreviews || navigationBusy) return;
    const target = parsePageInput(pageInput, knownLastPage);
    if (target === null) { pageJumpError = `${text.pageRange} 1–${knownLastPage ?? MAX_PAGE}`; return; }
    pageJumpError = '';
    await goToPage(target);
    pageInput = '';
  }
  async function goToPage(target: number) {
    if (loading || clearingPreviews || navigationBusy || !settingsReady || selectedIndex !== null || target < 1 || target > MAX_PAGE || target === visiblePage) return;
    const loaded = pageWindow.find(item => item.page === target && item.posts.length > 0);
    if (loaded) { await grid?.scrollToPost(loaded.posts[0]); return; }
    page = target; pagination.reset();
    await load(false, document.activeElement);
  }
  async function loadNext() {
    if (loading || clearingPreviews || !settingsReady || selectedIndex !== null || !canNext || error || page >= MAX_PAGE) return;
    ++page;
    await load(false, undefined, true);
  }
  async function loadPrevious() {
    if (loading || clearingPreviews || !settingsReady || selectedIndex !== null || error || (pageWindow[0]?.page ?? 1) <= 1) return;
    page = pageWindow[0].page - 1;
    await load(false, undefined, true, true);
  }
  function retryAppend() {
    if (!loading && appendFailed) void load(false, undefined, true, prependFailed);
  }
  function gridPosition(index: number, end?: number, atEnd = false) {
    visiblePage = pageAtPosition(pageWindow, index, end, atEnd) ?? page;
  }
  async function stopList() {
    if (!pendingList) return;
    const requested = resourceGeneration, current = ++generation, origin = document.activeElement;
    pendingList = 0; loading = false; listStopped = true; error = '';
    try { await invoke('cancel_list_request', { generation: requested }); }
    catch { if (!disposed && current === generation) error = text.stopListFailed; }
    finally { await revealListResult(origin, () => !disposed && current === generation && !loading); }
  }
  async function initialize() {
    initializationError = false;
    if (isDesktop()) {
      try { await loadCapabilities(); }
      catch { if (!disposed) initializationError = true; return; }
      try {
        const settings = await invoke<Settings>('get_settings');
        if (disposed) return;
        rating = settings.rating;
        display = settings.display;
        cacheLimit = settings.cacheLimitGib;
        settingsRestored = true;
        const initialSearch = startupSearch(settings);
        if (initialSearch) {
          site = initialSearch.site; uploader = initialSearch.uploader ?? null; void readUploader();
          queryLimit = initialSearch.limit;
          direction = initialSearch.direction ?? 'desc';
          sort = initialSearch.sort ?? 'latest';
          restoreDiscovery(initialSearch.discovery); restoreDates(initialSearch.dateRange);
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
    if (isElectron() && (siteCapability(site).api || siteCapability(site).webpage)) mode = 'live';
    settingsReady = true;
    if (isDesktop() && siteCapability(site).accountRead) {
      const initialSite = site;
      void accountSession.status(initialSite).then(() => accountSession.notice(initialSite))
        .then(value => { if (!disposed && site === initialSite) loginNotice = value; }).catch(() => {});
    }
    if (isDesktop()) void readSavedSearches();
    await load();
  }
  async function ratingChanged() {
    // 过滤立即生效；保存与只读核对不改变当前选择或再次发起搜索。
    void load(true);
    await saveRating();
  }
  async function saveRating() {
    if (!isDesktop() || savingRating || !settingsReady) return;
    const requested = rating;
    savingRating = true;
    settingsError = ''; settingsNotice = '';
    const result = await confirmPreference(requested, () => invoke('save_rating', { rating: requested }),
      () => invoke('get_settings'), savedRating, (left,right) => left === right);
    if (!disposed) {
      settingsError = result === 'different' ? text.settingsSaveDifferent : result === 'unknown' ? text.settingsSaveFailed : '';
      settingsNotice = result === 'readBack' ? text.settingsReadBack : '';
      savingRating = false;
    }
  }
  async function readCacheStatus() {
    if (!isElectron() || !supportsDesktopAction('get_preview_cache_status')) return;
    const current = ++cacheStatusRevision;
    cacheStatusBusy = true; cachePersistent = null;
    try {
      const value = persistentCacheStatus(await invoke<unknown>('get_preview_cache_status'));
      if (!disposed && current === cacheStatusRevision) cachePersistent = value;
    } catch { /* 暂不可确认与明确关闭磁盘缓存分开，不宣称已持久化。 */ }
    finally { if (!disposed && current === cacheStatusRevision) cacheStatusBusy = false; }
  }
  function openSettings() {
    settingsDialog?.showModal();
    void readCacheStatus();
  }
  async function clearPreviews() {
    if (!isDesktop() || clearingPreviews) return;
    clearingPreviews = true;
    cacheError = '';
    ++generation;
    posts = [];
    try { await invoke('clear_preview_cache'); }
    catch { if (!disposed) cacheError = text.clearPreviewsFailed; }
    finally { if (!disposed) { clearingPreviews = false; void readCacheStatus(); await load(true); } }
  }
  async function saveCacheLimit(event: SubmitEvent) {
    event.preventDefault();
    if (savingCacheLimit || !settingsReady || !isDesktop()) return;
    if (cacheLimit === undefined || !Number.isInteger(cacheLimit) || cacheLimit < 1 || cacheLimit > 100) {
      cacheLimitError = text.cacheLimitInvalid; return;
    }
    const requested = cacheLimit;
    savingCacheLimit = true; cacheLimitError = ''; cacheLimitNotice = '';
    const result = await confirmPreference(requested, () => invoke('save_cache_limit', { limitGib: requested }),
      () => invoke('get_settings'), savedCacheLimit, (left, right) => left === right);
    if (!disposed) {
      cacheLimitError = result === 'different' ? text.settingsSaveDifferent : result === 'unknown' ? text.settingsSaveFailed : '';
      cacheLimitNotice = result === 'saved' || result === 'readBack' ? text.cacheLimitSaved : '';
      savingCacheLimit = false;
      void readCacheStatus();
    }
  }
  async function displayChanged() {
    if (!isDesktop() || savingDisplay || !settingsReady) return;
    const requested = { ...display };
    savingDisplay = true;
    displayError = ''; displayNotice = '';
    const result = await confirmPreference(requested, () => invoke('save_display', { display: requested }),
      () => invoke('get_settings'), savedDisplay, sameDisplay);
    if (!disposed) {
      displayError = result === 'different' ? text.displaySaveDifferent : result === 'unknown' ? text.displaySaveFailed : '';
      displayNotice = result === 'readBack' ? text.settingsReadBack : '';
      savingDisplay = false;
    }
  }
  function search(event?: SubmitEvent) {
    event?.preventDefault();
    try {
      const syntax = parseSearchSyntax(searchInput, siteCapability(site).query.maxTags);
      const nextQuery = { tags: syntax.tags, excludedTags: syntax.excludedTags };
      const nextRange = syntax.aggregateScore ?? parseScoreRange(scoreMin, scoreMax);
      const nextWidth = syntax.width ?? parseDimensionRange(widthMin, widthMax), nextHeight = syntax.height ?? parseDimensionRange(heightMin, heightMax);
      const nextDates = parseDateRange(dateMin, dateMax);
      const nextAspect = syntax.aspectRatio ?? parseAspectRange(aspectMin, aspectMax);
      if (popular) { restoreDiscovery(); queryLimit = 24; sort = 'latest'; direction = 'desc'; }
      if (syntax.sort) { sort = syntax.sort; direction = syntax.direction ?? 'desc'; }
      if (syntax.rating && syntax.rating !== rating) { rating = syntax.rating; void saveRating(); }
      query = nextQuery; restoreDates(nextDates); restoreAspect(nextAspect); restoreScoreRange(nextRange); restoreDimensions({ width: nextWidth, height: nextHeight });
    }
    catch (cause) {
      searchError = cause instanceof Error && cause.message === 'discovery_date' ? text.popularDateInvalid : cause instanceof Error && cause.message === 'aspect_range' ? text.aspectInvalid : cause instanceof Error && cause.message === 'dimension_range' ? text.dimensionInvalid : cause instanceof Error && cause.message === 'score_range' ? text.scoreRangeInvalid : cause instanceof Error && cause.message === 'limit' ? text.searchLimit : text.searchInvalid;
      return;
    }
    searchError = '';
    searchInput = formatTagSearch(query);
    void load(true);
  }
  function siteChanged() {
    uploader = null; uploaderProfile = null;
    if ((connection === 'api' && !siteCapability(site).api)
      || (connection === 'webpage' && !siteCapability(site).webpage)) connection = 'auto';
    if (site === 'konachan') mode = 'live';
    restoreDiscovery(); queryLimit = 24;
    restoreScoreRange(null);
    restoreDimensions({}); restoreAspect(null); restoreDates(null);
    // 换站点回到其最新列表；不把 yande.re 的已验证搜索能力套给其他站。
    searchInput = ''; query = { tags: [], excludedTags: [] }; searchError = ''; direction = 'desc'; sort = 'latest';
    void load(true);
  }
  function applyImageTag(selectedSite: Site, tag: string) {
    if (clearingPreviews || !settingsReady) return;
    let selectedQuery: TagQuery;
    try { selectedQuery = imageTagQuery(selectedSite, tag); }
    catch { searchError = text.searchInvalid; return; }
    const origin = document.activeElement;
    uploader = null; uploaderProfile = null;
    selectedIndex = null; favoritesOpen = false; viewHistoryOpen = false;
    // 热门不支持标签；点图中标签时明确转入普通搜索。
    if (popular) { restoreDiscovery(); queryLimit = 24; sort = 'latest'; direction = 'desc'; }
    site = selectedSite; query = selectedQuery; searchError = '';
    restoreScoreRange(scoreRange);
    restoreDimensions({ width: widthRange, height: heightRange }); restoreAspect(aspectRange);
    searchInput = formatTagSearch(query);
    void load(true, origin);
  }
  function currentSearch(): SearchSpec { return { site, uploader, rating, page: 1, limit: queryLimit, dateRange, sort, direction, discovery: copyDiscovery(discovery), aggregateScore: scoreRange ? { ...scoreRange } : null, width: widthRange ? { ...widthRange } : null, height: heightRange ? { ...heightRange } : null, aspectRatio: aspectRange ? { ...aspectRange } : null, tags: [...query.tags], excludedTags: [...query.excludedTags] }; }
  function sortChanged() { if (sort === 'ratio' || sort === 'random') direction = 'desc'; void load(true); }
  function acceptSaved(searches: SavedSearch[], renamedId?: LocalInteger) {
    savedDrafts = savedNameDrafts(savedSearches, savedDrafts, searches, renamedId);
    savedSearches = searches;
  }
  async function openSavedManager() {
    const origin = document.activeElement;
    bookmarksExpanded = true;
    libraryPanel?.showPopover();
    await tick();
    if (!disposed && libraryPanel?.matches(':popover-open')
      && (document.activeElement === origin || document.activeElement === document.body)) {
      libraryPanel.querySelector<HTMLElement>('.library-bookmarks')?.focus();
    }
  }
  async function restoreSavedName(item: SavedSearch, input?: HTMLInputElement | null) {
    if (savedSearchesBusy) return;
    const origin = document.activeElement;
    savedDrafts[item.id] = item.name;
    await tick();
    if (!disposed && libraryPanel?.matches(':popover-open') && input?.isConnected
      && (document.activeElement === origin || document.activeElement === document.body)) input.focus({ preventScroll: true });
  }
  async function readSavedState() {
    savedSearchesConfirmed = false; savedSearchesError = '';
    try {
      const result = validateSavedSearches(await invoke<SavedSearch[]>('get_saved_searches'));
      if (!disposed) { acceptSaved(result); savedSearchesReady = true; savedSearchesConfirmed = true; }
    } catch { if (!disposed) savedSearchesError = text.savedReadFailed; }
  }
  async function readSavedSearches() {
    if (!isDesktop() || savedSearchesBusy) return;
    const current = ++savedFeedbackRevision, origin = document.activeElement;
    savedSearchesBusy = true; savedSearchesReading = true; savedWriteError = ''; savedNotice = '';
    try { await readSavedState(); }
    finally { if (!disposed) {
      savedSearchesBusy = false; savedSearchesReading = false;
      if (savedSearchesConfirmed) savedNotice = `${text.savedRefreshed} · ${savedSearches.length} ${text.count}`;
      await revealSavedFeedback(current, origin);
    } }
  }
  async function revealSavedFeedback(current: number, origin: Element | null, id: LocalInteger | null = null) {
    await tick();
    if (disposed || current !== savedFeedbackRevision || savedSearchesBusy || !libraryPanel?.matches(':popover-open')
      || document.querySelector('dialog[open]') || document.activeElement !== origin && document.activeElement !== document.body) return;
    const row = libraryPanel.querySelector<HTMLElement>(id === null ? '[data-status="saved-feedback"]' : `[data-saved-id="${id}"]`);
    const control = row?.querySelector<HTMLElement>('[data-action="apply-saved"]:not(:disabled)') ?? row;
    control?.focus({ preventScroll: true });
    if (control) {
      const bounds = control.getBoundingClientRect(), panel = libraryPanel.getBoundingClientRect();
      if (bounds.bottom > panel.bottom) libraryPanel.scrollTop += bounds.bottom - panel.bottom + 8;
      else if (bounds.top < panel.top) libraryPanel.scrollTop += bounds.top - panel.top - 8;
    }
  }
  async function saveCurrentBookmark() {
    if (loading || clearingPreviews || !settingsReady || searchDraftChanged || !savedSearchesConfirmed || savedSearchesBusy || savedSearches.length >= 20 || error) return;
    const spec = currentSearch();
    const name = Array.from([uploader || formatTagSearch(query) || discoveryLabel(spec), dimensionsLabel(spec), spec.aspectRatio ? aspectRangeLabel(spec.aspectRatio) : '', spec.aggregateScore ? scoreRangeLabel(spec.aggregateScore) : '', spec.dateRange ? `${formatDate(spec.dateRange.min) || '…'}～${formatDate(spec.dateRange.max) || '…'}` : '', rating === 'all' ? '' : text[rating]].filter(Boolean).join(' · ')).slice(0, 120).join('');
    clearTimeout(bookmarkFeedbackTimer);
    directSaveFeedback = true;
    await changeSaved({ kind: 'create', name, spec });
    if (!disposed && !savedWriteError) {
      clearTimeout(bookmarkFeedbackTimer);
      bookmarkFeedbackTimer = setTimeout(() => { directSaveFeedback = false; }, 3000);
    }
  }
  function savedActionLabel(action: SavedSearchAction): string {
    switch (action.kind) {
      case 'create': return text.saveCurrentSearch;
      case 'rename': return text.renameSearch;
      case 'replace': return text.replaceSearch;
      case 'delete': return text.removeSearch;
      case 'move': return action.direction === 'up' ? text.moveUp : text.moveDown;
      case 'setHome': return action.id === null ? text.cancelHomeSearch : text.setHomeSearch;
    }
  }
  async function changeSaved(action: SavedSearchAction) {
    if (!savedSearchesConfirmed || savedSearchesBusy || !isDesktop()) return;
    const current = ++savedFeedbackRevision, origin = document.activeElement, previous = [...savedSearches];
    let target: LocalInteger | null = null;
    savedSearchesBusy = true; savedSearchesConfirmed = false; savedSearchesError = ''; savedWriteError = ''; savedNotice = '';
    try {
      const result = validateSavedSearches(await invoke<SavedSearch[]>('change_saved_search', { action }));
      if (!disposed) {
        target = savedActionFocus(action, previous, result);
        const changed = action.kind === 'delete' ? previous.find(item => item.id === action.id)
          : result.find(item => item.id === target);
        acceptSaved(result, action.kind === 'rename' ? action.id : undefined); savedSearchesConfirmed = true;
        savedNotice = `${text.savedActionDone} · ${savedActionLabel(action)}${changed ? ` · ${changed.name}` : ''}`;
      }
    } catch (cause) {
      if (!disposed) {
        savedWriteError = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.savedWriteFailed;
        // 无法由失败回执判断事务是否提交，只读核对；保留未确认的名称草稿。
        savedSearchesReading = true; await readSavedState();
      }
    } finally { if (!disposed) {
      savedSearchesBusy = false; savedSearchesReading = false;
      await revealSavedFeedback(current, origin, savedWriteError ? null : target);
    } }
  }
  function applySaved(item: SavedSearch) {
    if (clearingPreviews || !savedSearchesConfirmed || savedSearchesBusy || !settingsReady) return;
    libraryPanel?.hidePopover();
    filterPanel?.hidePopover();
    applySearch(item.spec);
  }
  function applySearch(original: SearchSpec) {
    if (clearingPreviews || !settingsReady) return;
    const origin = document.activeElement;
    if (!siteCapability(original.site).browsing) return;
    const spec = restoredSearch(original, rating);
    site = spec.site; uploader = spec.uploader ?? null; void readUploader();
    queryLimit = spec.limit;
    direction = spec.direction ?? 'desc';
    sort = spec.sort ?? 'latest';
    restoreDiscovery(spec.discovery);
    query = { tags: spec.tags ?? [], excludedTags: spec.excludedTags ?? [] };
    restoreScoreRange(spec.aggregateScore);
    restoreDimensions(spec); restoreAspect(spec.aspectRatio); restoreDates(spec.dateRange);
    searchInput = formatTagSearch(query); searchError = '';
    historyOpen = false;
    void load(true, origin);
  }
  function openLegacyAlternative() {
    if (!isElectron() || !legacyPopular || loading || navigationBusy || clearingPreviews) return;
    const alternative = legacyRankingAlternative(currentSearch());
    if (alternative) applySearch(alternative);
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
  onDestroy(() => { disposed = true; ++generation; clearTimeout(bookmarkFeedbackTimer); if (isDesktop()) void invoke('cancel_requests').catch(() => {}); });
</script>

<svelte:window onkeydown={navigationKey} onpointerdown={dismissLibrary} onresize={() => { positionFilters(); positionLibrary(); }} />

{#if initializationError}
  <main class="startup-recovery" data-status="initialization-error">
    <p class="error" role="alert">{text.initializationFailed}</p>
    <button data-action="retry-initialization" onclick={() => { void initialize(); }}>{text.retry}</button>
  </main>
{:else if startupRecovery}
  <main class="startup-recovery" data-status="startup-recovery">
    <h1>{text.startupRecoveryTitle}</h1>
    <p role="alert">{startupReason}</p>
    {#if startupReason !== text.startupRecoveryBusy}<p>{text.startupRecoveryHint}</p>{/if}
    <button data-action="startup-recovery" onclick={()=>{snapshotsOpen=true;}}>{text.snapshots}</button>
  </main>
  {#if snapshotsOpen}<DatabaseSnapshots recoveryOnly onclose={()=>{snapshotsOpen=false;}} />{/if}
{:else}
<header class="app-header">
  <div class="brand"><img src={brandTile} alt="" class="brand-icon" /><h1>animewallpapers</h1></div>
  <div class="header-tools">
    <nav class="browse-navigation" aria-label="浏览导航"><button data-action="navigate-back" title="Alt+←" disabled={!backStack.length || loading || navigationBusy || clearingPreviews} onclick={() => navigateHistory('back')}>← {text.back}</button><button data-action="navigate-forward" title="Alt+→" disabled={!forwardStack.length || loading || navigationBusy || clearingPreviews} onclick={() => navigateHistory('forward')}>{text.forward} →</button></nav>
    <TagSearch bind:this={tagSearch} bind:value={searchInput} {site} {mode} {connection} disabled={!settingsReady || clearingPreviews || !siteCapability(site).browsing || !isDesktop()} onsearch={search} />
    <button class="circle-button" aria-label={text.help} onclick={openHelp}>?</button>
    <button class="circle-button" data-action="settings" aria-label={text.settings} title={text.settings} onclick={openSettings}>⚙</button>
    <button class="circle-button account-button" aria-label={text.accountMenu} title={text.accountMenu} data-action="account-collections" disabled={!isDesktop()} onclick={() => { accountReadOpen = true; }}><svg aria-hidden="true" viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="1.7"><circle cx="12" cy="8" r="4"/><path d="M4 21v-2a8 8 0 0 1 16 0v2"/></svg></button>
    <button class="circle-button" aria-label={text.downloads} title={supportsDesktopAction('get_download_tasks') ? text.downloads : text.desktopActionPending} data-action="downloads" disabled={!isDesktop() || !supportsDesktopAction('get_download_tasks')} onclick={() => { downloadsOpen = true; }}>↓</button>
  </div>
</header>
<main>
  <section class="browse-heading" aria-label="发现入口">
    <div class="home-entries">
    <label>{text.site}<select data-setting="site" bind:value={site} disabled={!settingsReady || clearingPreviews} onchange={siteChanged}><option value="yandere">yande.re</option><option value="konachan" disabled={!siteCapability('konachan').browsing}>{siteCapability('konachan').browsing ? 'Konachan' : 'Konachan · 暂不可用'}</option></select></label>

      {#if siteCapability(site).browsing}
        <button class="home-entry" class:active={popular} aria-pressed={popular} data-action="popular" disabled={!siteCapability(site).query.ranking || !isDesktop() || !settingsReady || clearingPreviews} onclick={() => openDiscovery('popular')}>{text.popular}</button>
        <button class="home-entry" class:active={!popular} aria-pressed={!popular} data-action="latest" disabled={!settingsReady || clearingPreviews} onclick={() => openDiscovery('latest')}>{text.newest}</button>
      {:else}
        {#each profile.entries as entry}<span title={text.discoveryPending}><button class="home-entry" disabled>{entry}<small>{text.pending}</small></button></span>{/each}
      {/if}
    </div>
    <div class="browse-actions">
    <button data-action="refresh-list" title={activeConnection && fallbackReason ? `${text.activeConnection}：${text[activeConnection]} · ${text.fallback}` : text.refresh} onclick={() => load(false, document.activeElement)} disabled={loading || !settingsReady || clearingPreviews}>{loading ? text.loading : sort === 'random' ? text.randomBatch : text.refresh}</button>
    {#if pendingList}<button data-action="stop-list" onclick={stopList}>{text.stopList}</button>{/if}
    <button bind:this={filterButton} popovertarget="browse-filters" data-action="open-filters">{text.advancedFilters}{appliedFilters.length ? ` · ${appliedFilters.length}` : ''}{searchDraftChanged ? ' *' : ''}</button>
    <span title={searchDraftChanged ? text.bookmarkApplyFirst : text.bookmarkSaveHint}><button class="bookmark-save" data-action="create-saved" disabled={!isDesktop() || !settingsReady || !savedSearchesConfirmed || savedSearchesBusy || loading || clearingPreviews || searchDraftChanged || !!error || savedSearches.length >= 20} onclick={saveCurrentBookmark}>☆ {text.saveCurrentSearch}</button></span>
    <button bind:this={savedManagerButton} data-action="manage-saved" aria-controls="library-popup" disabled={!isDesktop()} onclick={openSavedManager}>{text.manageSavedSearches}</button>
    {#if directSaveFeedback && savedNotice && !savedWriteError}<span class="bookmark-feedback" role="status">{text.bookmarkSaved}</span>{/if}
    <button bind:this={libraryButton} popovertarget="library-popup" data-action="library-menu">{text.localLibrary}</button>
    <button data-action="source-favorites" disabled={!isDesktop() || !settingsReady || !siteCapability(site).accountRead || !supportsDesktopAction('get_account_mirror')} onclick={() => { accountCollectionsOpen = true; }}>{text.accountSourceFavorites}</button>
    </div>
  </section>
  {#if directSaveFeedback && savedWriteError}<p class="error" role="alert">{savedWriteError} {text.savedWriteUnconfirmed}</p>{/if}
  <div bind:this={libraryPanel} id="library-popup" popover="auto" class="library-popup" role="group" aria-label={text.localLibrary} onbeforetoggle={positionLibrary}>
    <button data-action="local-favorites" onclick={() => { libraryPanel?.hidePopover(); favoritesOpen = true; }} disabled={!isDesktop()}>{text.localFavorite}</button>
    <button data-action="saved-searches" aria-expanded={bookmarksExpanded} onclick={() => { bookmarksExpanded = !bookmarksExpanded; }} disabled={!isDesktop()}>{text.savedSearches} · {savedSearches.length}</button>
    <button data-action="search-history" onclick={() => { libraryPanel?.hidePopover(); historyOpen = true; }} disabled={!isDesktop() || !settingsReady || clearingPreviews}>{text.searchHistory}</button>
    <button data-action="view-history" onclick={() => { libraryPanel?.hidePopover(); viewHistoryOpen = true; }} disabled={!isDesktop() || !settingsReady || clearingPreviews}>{text.viewHistory}</button>

    {#if bookmarksExpanded}<section class="library-bookmarks" tabindex="-1" aria-label={text.manageSavedSearches}>
      <div class="panel-heading"><strong title={text.savedHint}>{text.savedSearches}</strong><button class="circle-button" data-action="reload-saved" title={text.refresh} aria-label={text.refresh} disabled={savedSearchesBusy} onclick={readSavedSearches}>↻</button></div>
  <div tabindex="-1" data-status="saved-feedback">
  {#if savedNotice}<span class="visually-hidden" role="status" data-status="saved-result">{savedNotice}</span>{/if}
  {#if savedSearchesError || savedWriteError}<p role="alert" class="error" data-status="saved-error">{savedSearchesError || savedWriteError}</p>{#if savedSearchesReady && !savedSearchesConfirmed}<p class="notice" data-status="saved-stale">{text.savedStateStale}</p>{/if}{/if}
  {#if savedWriteError}<p class="notice" role="status" data-status="saved-write-error">{text.savedWriteUnconfirmed}</p>{/if}
  {#if !savedSearchesBusy && !savedSearchesConfirmed}<p class="notice" data-status="saved-unknown">{text.savedReadRequired}</p>{/if}
  {#if savedSearchesBusy}<p role="status" data-status="saved-loading">{savedSearchesReading ? text.loading : text.saving}</p>{/if}
  </div>
  {#if savedDirtyCount}<p class="notice" role="status" data-status="saved-drafts">{savedDirtyCount} · {text.savedDraftHint}</p>{/if}
  {#if savedSearchesConfirmed && !savedSearchesBusy && savedSearches.length === 0}<p data-status="saved-empty">{text.noSavedSearches}</p>{/if}
      <ol class="saved-list" aria-busy={savedSearchesBusy}>
        {#each savedSearches as item, index (item.id)}<li data-saved-id={item.id}>
          <div class="bookmark-row">
          <button class="bookmark-entry" data-action="apply-saved" title={`${siteProfiles[item.spec.site].name} · ${formatTagSearch({tags:item.spec.tags ?? [],excludedTags:item.spec.excludedTags ?? []}) || discoveryLabel(item.spec)} · ${text[item.spec.rating]} · ${orderLabel(item.spec)}${dimensionsLabel(item.spec) ? ` · ${dimensionsLabel(item.spec)}` : ''}`} disabled={!siteCapability(item.spec.site).browsing || !savedSearchesConfirmed || !settingsReady || savedSearchesBusy || clearingPreviews} onclick={() => applySaved(item)}>{item.isHome ? '⌂ ' : ''}{item.name}</button>
          <button data-action="delete-saved" aria-label={`${text.deleteSavedSearch}：${item.name}`} disabled={!savedSearchesConfirmed || savedSearchesBusy} onclick={() => changeSaved({kind:'delete',id:item.id})}>{text.deleteSavedSearch}</button>
          </div>
          <details class="bookmark-edit"><summary>{text.editBookmark}</summary>
            <label>{text.searchName}<input data-setting="saved-rename-name" bind:value={savedDrafts[item.id]} maxlength="120" disabled={savedSearchesBusy} /></label>
            {#if savedDrafts[item.id] !== item.name}<div class="saved-name-draft" data-saved-name-draft><button data-action="restore-saved-name" title={`${text.savedStoredName}：${item.name}`} disabled={savedSearchesBusy} onclick={event => restoreSavedName(item, event.currentTarget.closest('li')?.querySelector('input'))}>{text.restoreSavedName}</button></div>{/if}
            <div class="saved-actions">
              <button data-action="rename-saved" disabled={!savedSearchesConfirmed || savedSearchesBusy} onclick={() => changeSaved({kind:'rename',id:item.id,name:savedDrafts[item.id]})}>{text.renameSearch}</button>
              <button data-action="home-saved" disabled={!siteCapability(item.spec.site).browsing || !savedSearchesConfirmed || savedSearchesBusy} onclick={() => changeSaved({kind:'setHome',id:item.isHome ? null : item.id})}>{item.isHome ? text.cancelHomeSearch : text.setHomeSearch}</button>
              <button data-action="replace-saved" title={text.bookmarkSaveHint} disabled={!savedSearchesConfirmed || savedSearchesBusy || loading || clearingPreviews || searchDraftChanged || !!error} onclick={() => changeSaved({kind:'replace',id:item.id,spec:currentSearch()})}>{text.replaceSearch}</button>
              <button data-action="move-saved-up" disabled={!savedSearchesConfirmed || savedSearchesBusy || index === 0} onclick={() => changeSaved({kind:'move',id:item.id,direction:'up'})}>{text.moveUp}</button>
              <button data-action="move-saved-down" disabled={!savedSearchesConfirmed || savedSearchesBusy || index === savedSearches.length-1} onclick={() => changeSaved({kind:'move',id:item.id,direction:'down'})}>{text.moveDown}</button>
            </div>
          </details>
        </li>{/each}
      </ol>
    </section>{/if}
  </div>
  <div bind:this={filterPanel} id="browse-filters" popover="auto" class="browse-filter-popover" aria-label={text.advancedFilters} onbeforetoggle={positionFilters}>
    <div class="panel-heading"><strong>{text.advancedFilters}</strong><button class="circle-button" popovertarget="browse-filters" popovertargetaction="hide" aria-label={text.closeFilters}>×</button></div>
    <div class="filter-controls">
    <label>{text.contentRating}<select data-setting="rating" bind:value={rating} disabled={!settingsReady || savingRating || clearingPreviews} onchange={ratingChanged}>{#each ratingOptions as value}<option value={value}>{text[value]}</option>{/each}</select></label>

    {#if !popular}
    <label>{text.sortBy}<select data-setting="sort" bind:value={sort} disabled={!settingsReady || clearingPreviews || popular || !siteCapability(site).browsing} onchange={sortChanged}><option value="latest">{text.postOrder}</option><option value="score" disabled={!siteCapability(site).query.score}>{text.score}</option><option value="area" disabled={!siteCapability(site).query.geometry}>{text.pixelArea}</option><option value="ratio" disabled={!siteCapability(site).query.geometry}>{text.aspectRatioOrder}</option><option value="random" disabled={!siteCapability(site).query.random}>{text.random}</option></select></label>
    {#if sort !== 'random'}<label>{text.sortDirection}<select data-setting="direction" bind:value={direction} disabled={!settingsReady || clearingPreviews || popular || !siteCapability(site).browsing} onchange={() => load(true)}><option value="desc">{orderLabel({sort, direction:'desc'})}</option><option value="asc" disabled={!siteCapability(site).query.ascending || (sort === 'ratio' && !siteCapability(site).query.ratioAscending)}>{orderLabel({sort, direction:'asc'})}</option></select></label>{/if}
    {/if}
    {#if popular}
    <form class="toolbar" onsubmit={(event) => { event.preventDefault(); changePopular(); }}>
      <label>{text.popularPeriod}<select data-setting="popular-period" bind:value={popularPeriod} onchange={selectPeriodKind} disabled={clearingPreviews}>
        {#if discovery.kind === 'recent'}<option value="recent" disabled>{text.popularRecent}</option>{/if}<option value="day">{text.popularDay}</option><option value="week">{text.popularWeek}</option><option value="month">{text.popularMonth}</option><option value="year">{text.popularYear}</option>
      </select></label>

    </form>
    {/if}
    </div>
  <nav class="saved-shortcuts" aria-label={text.savedSearches}>
    {#each savedSearches as item (item.id)}<button data-saved-search={item.id} disabled={!siteCapability(item.spec.site).browsing || !settingsReady || !savedSearchesConfirmed || clearingPreviews || savedSearchesBusy} onclick={() => applySaved(item)} class:home-shortcut={item.isHome}>{item.isHome ? '⌂ ' : ''}{item.name}</button>{/each}
  </nav>
    {#if !popular}
  <details open class="advanced-filters" data-action="advanced-filters">
  <summary>{text.advancedFilters}{scoreRange || widthRange || heightRange || aspectRange || dateRange ? ` · ${text.activeFilters}` : ''}</summary>
  <form use:guardFormComposition class="toolbar score-filter" aria-label={text.dimensionFilter} onsubmit={search}>
    <label title={text.optionalFilters}>{text.addFilter}<select value="" onchange={event => { const kind = filterKinds.find(item => item === event.currentTarget.value); if (kind) showFilter(kind, true); event.currentTarget.value = ""; }}><option value="">{text.addFilter}</option>{#each filterKinds.filter(kind => !filters.includes(kind)) as kind}<option value={kind} disabled={kind === 'date' ? !siteCapability(site).query.dates : kind === 'score' ? !siteCapability(site).query.score : !siteCapability(site).query.geometry}>{filterLabels[kind]}</option>{/each}</select></label>
{#if filters.includes("width")}<fieldset class="filter-condition"><legend>{filterLabels.width}</legend>    <label>{text.widthMinimum}<input data-setting="width-min" inputmode="numeric" maxlength="6" bind:value={widthMin} placeholder={text.unlimited} disabled={!isDesktop() || !settingsReady || clearingPreviews || !siteCapability(site).browsing} /></label>
    <label>{text.widthMaximum}<input data-setting="width-max" inputmode="numeric" maxlength="6" bind:value={widthMax} placeholder={text.unlimited} disabled={!isDesktop() || !settingsReady || clearingPreviews || !siteCapability(site).browsing} /></label>
<button type="button" onclick={() => removeFilter("width")} aria-label={`${text.removeFilter}：${filterLabels.width}`}>{text.removeFilter}</button></fieldset>{/if}
{#if filters.includes("height")}<fieldset class="filter-condition"><legend>{filterLabels.height}</legend>    <label>{text.heightMinimum}<input data-setting="height-min" inputmode="numeric" maxlength="6" bind:value={heightMin} placeholder={text.unlimited} disabled={!isDesktop() || !settingsReady || clearingPreviews || !siteCapability(site).browsing} /></label>
    <label>{text.heightMaximum}<input data-setting="height-max" inputmode="numeric" maxlength="6" bind:value={heightMax} placeholder={text.unlimited} disabled={!isDesktop() || !settingsReady || clearingPreviews || !siteCapability(site).browsing} /></label>
<button type="button" onclick={() => removeFilter("height")} aria-label={`${text.removeFilter}：${filterLabels.height}`}>{text.removeFilter}</button></fieldset>{/if}
{#if filters.includes("aspect")}<fieldset class="filter-condition"><legend>{filterLabels.aspect}</legend>    <label>{text.orientation}<select data-setting="orientation" value={aspectMin === '1.001' && !aspectMax ? 'landscape' : aspectMax === '0.999' && !aspectMin ? 'portrait' : aspectMin === '1' && aspectMax === '1' ? 'square' : 'all'} onchange={event => selectShape(event.currentTarget.value)}><option value="all">{text.allShapes}</option><option value="landscape">{text.landscape}</option><option value="portrait">{text.portrait}</option><option value="square">{text.square}</option></select></label>
    <label>{text.aspectMinimum}<input data-setting="aspect-min" inputmode="decimal" maxlength="7" bind:value={aspectMin} placeholder={text.unlimited} /></label>
    <label>{text.aspectMaximum}<input data-setting="aspect-max" inputmode="decimal" maxlength="7" bind:value={aspectMax} placeholder={text.unlimited} /></label>
<button type="button" onclick={() => removeFilter("aspect")} aria-label={`${text.removeFilter}：${filterLabels.aspect}`}>{text.removeFilter}</button></fieldset>{/if}
{#if filters.includes("date")}<fieldset class="filter-condition"><legend>{filterLabels.date}</legend>    <label>{text.dateFrom}<input data-setting="date-min" type="date" min="1970-01-01" max="9999-12-31" bind:value={dateMin} /></label>
    <label>{text.dateTo}<input data-setting="date-max" type="date" min="1970-01-01" max="9999-12-31" bind:value={dateMax} /></label>
<button type="button" onclick={() => removeFilter("date")} aria-label={`${text.removeFilter}：${filterLabels.date}`}>{text.removeFilter}</button></fieldset>{/if}
    {#if filters.includes("score")}<fieldset class="filter-condition"><legend>{text.filterScore}</legend><input aria-label={text.scoreMinimum} inputmode="numeric" bind:value={scoreMin} placeholder={text.unlimited} /><input aria-label={text.scoreMaximum} inputmode="numeric" bind:value={scoreMax} placeholder={text.unlimited} /><button type="button" onclick={() => removeFilter("score")}>{text.removeFilter}</button></fieldset>{/if}
    <button type="submit" data-action="apply-dimensions" disabled={!isDesktop() || !settingsReady || clearingPreviews || !siteCapability(site).browsing}>{text.applyFilter}</button>
  </form>
  </details>
  {#if appliedFilters.length || searchDraftChanged || searchError}
    <section class="search-summary" aria-label={text.searchSummary} data-status="search-summary">
      {#if appliedFilters.length}<p data-status="applied-filters"><strong>{text.appliedFilters}</strong>：{appliedFilters.join(' · ')}</p>{/if}
      {#if searchDraftChanged}<p class="notice" role="status" data-status="search-draft">{text.searchDraftHint}</p>{/if}
      <div class="actions">
        <button data-action="restore-search-draft" disabled={!searchDraftChanged && !searchError || !settingsReady || clearingPreviews} onclick={restoreSearchDraft}>{text.restoreSearchDraft}</button>
        <button data-action="clear-search-filters" disabled={!settingsReady || clearingPreviews || !siteCapability(site).browsing} onclick={clearSearchFilters}>{text.clearSearchFilters}</button>
      </div>
    </section>
  {/if}
    {/if}
  </div>
  {#if popular}

    {#if isElectron() && legacyPopular}
    <section class="notice" data-status="legacy-query-recovery" aria-label={text.legacyQueryTitle}>
      <p>{text.legacyQueryHint}</p>
      <p>{discoveryLabel({discovery})}</p>
      <button data-action="open-legacy-ranking-alternative" disabled={loading || navigationBusy || clearingPreviews || !settingsReady} onclick={openLegacyAlternative}>{text.legacyQueryAlternative}</button>
    </section>
    {:else}
    <nav class="period-tabs" aria-label={text.popularPeriod}>
      <button disabled={periodOffset === 0 || clearingPreviews} onclick={() => { periodOffset = Math.max(0, periodOffset - 8); }}>{text.newerPeriods}</button>
      {#each periods as period}
        <button class:active={periodTabs(popularPeriod === 'recent' ? 'day' : popularPeriod, 0, popularDate)[0]?.value === period.value} aria-pressed={periodTabs(popularPeriod === 'recent' ? 'day' : popularPeriod, 0, popularDate)[0]?.value === period.value} disabled={clearingPreviews} onclick={() => selectPeriod(period.value)}>{period.label}</button>
      {/each}
      <button disabled={periods.length < 8 || periods.at(-1)?.value === '1970-01-01' || clearingPreviews} onclick={() => { periodOffset += 8; }}>{text.olderPeriods}</button>
    </nav>
    {/if}
    {#if mode === 'offline'}<p class="notice">{text.popularOfflineHint}</p>{/if}
  {/if}
  {#if mode === 'offline' && siteCapability(site).browsing}
    <div class="offline-entry" data-status="offline-entry">
      <p class="notice">{isElectron() ? siteCapability(site).api ? site === 'konachan' ? text.desktopKonachanApiHint : text.desktopApiHint : siteCapability(site).webpage ? text.desktopWebpageHint : text.desktopMigrationHint : text.offlineEntryHint}</p>
      <button class="primary-button" data-action="go-live" disabled={(isElectron() && !(siteCapability(site).api || siteCapability(site).webpage)) || !isDesktop() || !settingsReady || loading || clearingPreviews} onclick={() => { mode = 'live'; void load(true); }}>{text.goLive}</button>
    </div>
  {/if}
  {#if appendFailed}<button data-action="retry-next-page" disabled={loading} onclick={retryAppend}>{text.retryReopen}</button>{/if}
  {#if error}<p role="alert" class="error" data-status="list-error" tabindex="-1">{error}</p>{/if}
  {#if error && site === 'konachan' && isElectron() && supportsDesktopAction('prepare_site_api')}
    <KonachanAccess titleId="konachan-list-access-title" />
  {/if}
  {#if searchError}<p role="alert" class="error">{searchError}</p>{/if}
  {#if querySaveError}<p role="alert" class="error">{querySaveError}</p>{/if}
  {#if settingsError}<p role="alert" class="error" data-status="rating-save-error">{settingsError}</p><button data-action="retry-save-rating" disabled={savingRating} onclick={() => { void saveRating(); }}>{text.settingsRetrySave}</button>{/if}
  {#if settingsNotice}<p role="status" class="notice" data-status="rating-save-readback">{settingsNotice}</p>{/if}
  {#if cacheError}<p role="alert" class="error">{cacheError}</p>{/if}
  {#if listStopped}<p class="notice" role="status" data-status="list-stopped" tabindex="-1">{text.listStopped}</p>{/if}
  {#if loginNotice}<p class="notice" role="status">{loginNotice}</p>{/if}
  {#if navigationError}<p class="error" role="alert">{navigationError}</p>{/if}
  {#if uploader}<section class="uploader-profile" aria-label={text.uploaderProfile}><h2 title={text.uploaderProfileLimited}>{uploader}</h2><p>{text.uploader}{uploaderProfile ? ` · ID ${uploaderProfile.id}` : ''}</p>{#if isElectron()}<p class="notice">{text.uploaderWebpagePending}</p>{/if}{#if uploaderError}<p class="error" role="alert">{uploaderError}</p><button onclick={readUploader}>{text.retry}</button>{/if}<h3>{text.uploaderPosts}</h3></section>{/if}
  <VirtualGrid bind:this={grid} {posts} {loading} resetKey={gridRevision} onnearend={loadNext} onnearstart={loadPrevious} onposition={gridPosition} showInfo={display.showInfo} density={display.density} renderPreviews={import.meta.env.VITE_ANIMEWALLPAPER_PERFORMANCE !== '1' || performancePreviewMode !== 'placeholder'} leaseOnly={import.meta.env.VITE_ANIMEWALLPAPER_PERFORMANCE === '1' && performancePreviewMode === 'lease-only'} onselect={(post) => { selectedIndex = posts.indexOf(post); }} onpreviewready={gridPreviewReady} onpreviewfailure={import.meta.env.VITE_ANIMEWALLPAPER_PERFORMANCE === '1' ? performancePreviewFailure : undefined} />
  {#if !loading && !error && duplicates > 0}<p class="notice" role="status" data-status="duplicates" tabindex="-1">{text.duplicates}：{duplicates} {text.count}{posts.length === 0 ? ` · ${text.duplicatePage}${canNext ? text.duplicateNext : ''}` : ''}</p>{/if}
  {#if !loading && !error && !listStopped && received === 0}<p data-status="empty-list" tabindex="-1">{sort === 'random' ? text.randomEmpty : text.empty}</p>{/if}
  {#if legacyPopular && !loading && !error && !listStopped}<p class="notice" data-status="popular-end">{text.popularEnd}</p>{/if}
  {#if !loading && !error && mode === 'live' && page === MAX_PAGE}<p class="notice">{text.pageLimit}</p>{/if}
  <footer><span>第 {visiblePage} 页 · {pageWindow.length > 1 ? `已加载 ${pageWindow[0].page}–${pageWindow[pageWindow.length - 1].page} 页 · ` : ''}{posts.length} {text.count}{loading ? ` · ${text.loading}` : ''}</span>
    <nav class="page-navigation" aria-label={text.pageNavigation}>
      <button data-action="previous-page" disabled={loading || clearingPreviews || navigationBusy || visiblePage <= 1} onclick={() => goToPage(visiblePage - 1)}>{text.previous}</button>
      {#each numberedPages as target}
        {#if target === 'gap'}<span class="page-gap" aria-hidden="true">…</span>
        {:else}<button data-page={target} class:current-page={target === visiblePage} aria-current={target === visiblePage ? 'page' : undefined} aria-label={`${text.pageNumber} ${target}`} disabled={loading || clearingPreviews || navigationBusy || target === visiblePage} onclick={() => goToPage(target)}>{target}</button>{/if}
      {/each}
      <button data-action="next-page" disabled={loading || clearingPreviews || navigationBusy || !hasFollowingPage || !!error} onclick={() => goToPage(visiblePage + 1)}>{text.next}</button>
      <form class="page-jump" onsubmit={jumpToPage} novalidate>
        <label><span>{text.jumpToPage}</span><input data-setting="jump-page" aria-label={text.jumpToPage} aria-invalid={!!pageJumpError} aria-describedby={pageJumpError ? 'page-jump-error' : undefined} inputmode="numeric" maxlength="4" placeholder={String(visiblePage)} bind:value={pageInput} oninput={() => { pageJumpError = ''; }} disabled={loading || clearingPreviews || navigationBusy} /></label>
        <button data-action="jump-page" disabled={loading || clearingPreviews || navigationBusy}>{text.jump}</button>
      </form>
      {#if pageJumpError}<span id="page-jump-error" class="error" role="alert">{pageJumpError}</span>{/if}
    </nav>
  </footer>
</main>

<dialog bind:this={settingsDialog} class="settings-panel" aria-labelledby="settings-title">
  <div class="panel-heading"><h2 id="settings-title">{text.settings}</h2><button class="circle-button" aria-label={text.close} onclick={() => settingsDialog?.close()}>×</button></div>
  <h3 title={text.settingsHint}>{text.displaySettings}</h3>
  <label class="checkbox-label" title={text.displayPreference}><input data-setting="show-info" type="checkbox" bind:checked={display.showInfo} disabled={!settingsReady || savingDisplay || !isDesktop()} onchange={displayChanged} />{text.showInfo}</label>
  <label>{text.theme}<select data-setting="theme" bind:value={display.theme} disabled={!settingsReady || savingDisplay || !isDesktop()} onchange={displayChanged}><option value="system">{text.systemTheme}</option><option value="light">{text.lightTheme}</option><option value="dark">{text.darkTheme}</option></select></label>
  <label>{text.density}<select data-setting="density" bind:value={display.density} disabled={!settingsReady || savingDisplay || !isDesktop()} onchange={displayChanged}><option value="compact">{text.compact}</option><option value="standard">{text.standard}</option><option value="spacious">{text.spacious}</option></select></label>
  {#if displayError}<p role="alert" class="error" data-status="display-save-error">{displayError}</p><button data-action="retry-save-display" disabled={savingDisplay} onclick={() => { void displayChanged(); }}>{text.settingsRetrySave}</button>{/if}
  {#if displayNotice}<p role="status" class="notice" data-status="display-save-readback">{displayNotice}</p>{/if}
  <h3>{text.imageCache}</h3>
  <form use:guardFormComposition class="cache-limit-form" title={text.imageCacheHint} onsubmit={saveCacheLimit}>
    <label>{text.cacheLimit}<input data-setting="cache-limit" type="number" min="1" max="100" step="1" required bind:value={cacheLimit} disabled={!settingsReady || savingCacheLimit || clearingPreviews || !isDesktop()} /></label>
    <button data-action="save-cache-limit" disabled={!settingsReady || savingCacheLimit || clearingPreviews || !isDesktop()}>{savingCacheLimit ? text.saving : text.saveSettings}</button>
  </form>
  {#if isElectron() && supportsDesktopAction('get_preview_cache_status')}
    <p class="notice" role="status" data-status="preview-cache-persistence">{cacheStatusBusy ? text.cacheChecking : cachePersistent === true ? text.cachePersistent : cachePersistent === false ? text.cacheMemoryOnly : text.cacheStatusUnknown}</p>
    <button data-action="refresh-cache-status" onclick={() => { void readCacheStatus(); }} disabled={cacheStatusBusy || clearingPreviews || savingCacheLimit}>{text.refresh}</button>
  {/if}
  {#if cacheLimitError}<p class="error" role="alert">{cacheLimitError}</p>{/if}
  {#if cacheLimitNotice}<p class="notice" role="status">{cacheLimitNotice}</p>{/if}
  <button title={text.themeHint} data-action="clear-previews" onclick={clearPreviews} disabled={loading || !settingsReady || clearingPreviews || savingCacheLimit || !isDesktop()}>{clearingPreviews ? text.clearingPreviews : text.clearPreviews}</button>
  {#if cacheError}<p class="error">{cacheError}</p>{/if}
  <KonachanAccess />
  <h3>{text.dataBackup}</h3>
  <button data-action="database-snapshots" title={supportsDesktopAction('get_database_snapshots') ? text.snapshots : text.desktopActionPending} disabled={!isDesktop() || !supportsDesktopAction('get_database_snapshots')} onclick={()=>{settingsDialog?.close();snapshotsOpen=true;}}>{text.snapshots}</button>
</dialog>
<dialog bind:this={helpDialog} class="help-panel" aria-labelledby="help-title">
  <div class="panel-heading"><h2 id="help-title">{text.help}</h2><button class="circle-button" aria-label={text.close} onclick={() => helpDialog?.close()}>×</button></div>
  <p class="about-version" data-app-version={appInfo.version}><strong>{appInfo.name}</strong> · {appInfo.version}</p>
  {#if buildIdentityBusy}<p class="notice" role="status" data-status="build-identity-loading">{text.buildIdentityLoading}</p>{/if}
  {#if buildIdentityError}<p class="error" role="alert" data-status="build-identity-error">{buildIdentityError}</p><button data-action="retry-build-identity" disabled={buildIdentityBusy} onclick={readBuildIdentity}>{text.retryBuildIdentity}</button>{/if}
  {#if buildIdentity}
    <details class="program-identity" data-running-build={buildIdentity.sha256}>
      <summary>{text.buildIdentity} · {buildIdentity.sha256.slice(0, 12)}</summary>
      <p class="notice">{text.buildIdentityHint}</p>
      <p>{text.programVersion}：<span data-program-version>{buildIdentity.version}</span></p>
      <code data-program-sha256>{buildIdentity.sha256}</code>
    </details>
    {#if buildIdentity.version !== appInfo.version}<p class="error" role="alert" data-status="build-version-mismatch">{text.buildVersionMismatch}</p>{/if}
  {/if}
  <h3>{text.helpBrowsing}</h3>
  <p>{text.helpBody}</p><p>{text.gridKeyboardHint}</p>
  <details class="help-section"><summary>{text.helpAvailableScope}</summary><p class="notice">{isElectron() ? text.desktopHelpLimit : text.helpLimit}</p></details>
  <details class="help-section" data-help="privacy"><summary>{text.privacyTitle}</summary><p>{text.privacyLocal}</p><p>{text.privacyNetwork}</p><p>{isElectron() ? text.desktopPrivacyAccount : text.privacyAccount}</p><p class="notice">{text.privacySharing}</p></details>
  <details class="help-section" data-help="recovery"><summary>{text.upgradeRecoveryTitle}</summary><p>{text.upgradeBackup}</p><p>{text.upgradeRestore}</p><p class="notice">{text.upgradeExternalFiles}</p></details>
</dialog>
{#if selectedIndex !== null && posts[selectedIndex]}<ImageViewer {posts} connection={activeConnection} {fallbackReason} initialIndex={selectedIndex} canSearch={siteCapability(site).query.maxTags > 0} onsearch={(tag) => applyImageTag(site, tag)} onuploader={openUploader} onindexchange={(index) => { if (loadedView) loadedView.selectedIndex = index; }} onclose={finishGridViewer} />{/if}
{#if accountReadOpen}<AccountLogin initialSite={site} onclose={() => { accountReadOpen = false; const closedSite = site; void accountSession.notice(closedSite).then(value => { if (!disposed && site === closedSite) loginNotice = value; }).catch(() => {}); }} />{/if}
{#if accountCollectionsOpen}<AccountRead initialSite={site} {rating} onclose={() => { accountCollectionsOpen = false; }} onsearch={(selectedSite, tag) => { accountCollectionsOpen = false; applyImageTag(selectedSite, tag); }} onuploader={openUploader} />{/if}
{#if downloadsOpen}<Downloads {mode} {connection} onclose={() => { downloadsOpen = false; }} />{/if}
{#if snapshotsOpen}<DatabaseSnapshots onclose={()=>{snapshotsOpen=false;}} />{/if}
{#if favoritesOpen}<LocalFavorites initialSite={site} {rating} {mode} {connection} onsearch={applyImageTag} onuploader={openUploader} onclose={() => { favoritesOpen = false; }} />{/if}
{#if historyOpen}<SearchHistory onclose={() => { historyOpen = false; }} onapply={applySearch} />{/if}
{#if viewHistoryOpen}<ViewHistory initialSite={site} {rating} {mode} {connection} onsearch={applyImageTag} onuploader={openUploader} onclose={() => { viewHistoryOpen = false; }} />{/if}
{/if}
