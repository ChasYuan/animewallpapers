<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { invoke, isDesktop, isElectron, supportsDesktopAction, onSiteApiReady } from './lib/desktop';
  import brandTile from './assets/brand-tile.png';
  import VirtualGrid from './lib/VirtualGrid.svelte';
  import ImageViewer from './lib/ImageViewer.svelte';
  import LocalFavorites from './lib/LocalFavorites.svelte';
  import SearchHistory from './lib/SearchHistory.svelte';
  import ViewHistory from './lib/ViewHistory.svelte';
  import TagSearch from './lib/TagSearch.svelte';
  import Icon from './lib/Icon.svelte';
  import StatusTone from './lib/StatusTone.svelte';
  import BusyLabel from './lib/BusyLabel.svelte';
  import AccountLogin from './lib/AccountLogin.svelte';
  import KonachanAccess from './lib/KonachanAccess.svelte';
  import Downloads from './lib/Downloads.svelte';
  import DatabaseSnapshots from './lib/DatabaseSnapshots.svelte';
  import { startupRecoveryError } from './lib/snapshots';
  import { loadCapabilities, siteCapability } from './lib/capabilities.svelte.ts';
  import { accountSession } from './lib/account-api';
  import { nextIdentityCheck, identityError } from './lib/account-check';
  import { siteProfiles } from './lib/site-profiles';
  import type { ConnectionPath, ConnectionPreference, DisplayPreferences, Mode, Page, Post, Rating, SavedSearch, SavedSearchAction, SearchSpec, Settings, Site } from './lib/contracts';
  import { text } from './lib/text';
  import { tagKindLabel } from './lib/tag-style';
  import { runningBuild, type RunningBuild } from './lib/build-identity';
  import { confirmPreference, savedRating, savedDisplay, sameDisplay, savedCacheLimit, persistentCacheStatus } from './lib/settings-persistence';
  const appInfo = __APP_INFO__;
  const customTitlebar = supportsDesktopAction('set_window_theme');
  let windowTitle = $state(appInfo.name);
  import { formatTagSearch, imageTagQuery, type TagQuery } from './lib/search';
  import { formatSearchSyntax, parseSearchSyntax } from './lib/search-syntax';
  import { MAX_PAGE, Pagination, mergePageWindow, pageAtPosition, pageLinks, parsePageInput } from './lib/pagination';
  import { restoredSearch, startupSearch, savedNameDrafts, savedActionFocus, validateSavedSearches, searchBookmarkSpec, searchBookmarkName, searchBookmarkKey, tagBookmarkName, isTagBookmark, bookmarkEntries, appliedBookmark, bookmarkOrder } from './lib/saved-search';
  import type { LocalInteger } from './lib/contracts';
  import { revealPanelPage } from './lib/panel-page';
  import { revealListResult, revealListPending } from './lib/list-focus';
  import { guardFormComposition } from './lib/form-composition';
  import { browseMode, orderLabel } from './lib/query-order';
  import { parseScoreRange, scoreRangeLabel } from './lib/score-range';
  import { parseDimensionRange, dimensionsLabel } from './lib/dimensions';
  import { parseAspectRange, aspectRangeLabel } from './lib/aspect-range';
  import { periodTabs, parseDateRange, formatDate, copyDiscovery, dateInput, discoveryLabel, rankedDiscovery, rankingToday, legacyRankingAlternative, type PopularPeriod } from './lib/discovery';
  import type { Discovery } from './lib/contracts';

  let site = $state<Site>('yandere');
  let accountReadOpen = $state(false);
  let accountUsers = $state<Partial<Record<Site, string | null>>>({});
  let konachanAccountChecked = false;
  let activeDownloads = $state(false);
  const accountBadgeRevision: Record<Site, number> = { yandere: 0, konachan: 0 };
  async function syncAccountBadge(targetSite: Site, syncNotice = false) {
    if (!isDesktop() || !siteCapability(targetSite).accountRead) return;
    if (targetSite === 'konachan') konachanAccountChecked = true;
    const current = ++accountBadgeRevision[targetSite];
    try {
      const value = await accountSession.status(targetSite);
      if (!disposed && current === accountBadgeRevision[targetSite]) {
        const nextUser = value.identity?.username ?? null;
        const previousUser = accountUsers[targetSite];
        if (previousUser !== undefined && previousUser !== nextUser) discoveryCache.clear(targetSite);
        accountUsers[targetSite] = nextUser;
      }
      if (syncNotice) {
        const notice = await accountSession.notice(targetSite);
        if (!disposed && current === accountBadgeRevision[targetSite] && site === targetSite) loginNotice = notice;
      }
    } catch { /* 状态读取失败不阻塞浏览或弹出误报。 */ }
  }
  $effect(() => {
    if (!activeDownloads || downloadsOpen || !isDesktop() || !supportsDesktopAction('get_download_activity')) return;
    let stopped = false;
    const poll = () => {
      void invoke<unknown[]>('get_download_activity')
        .then(items => { if (!stopped && !disposed && Array.isArray(items)) activeDownloads = items.length > 0; })
        .catch(() => {});
    };
    const timer = setInterval(poll, 3000);
    return () => { stopped = true; clearInterval(timer); };
  });
  $effect(() => {
    if (settingsReady && isDesktop() && site === 'konachan' && siteCapability('konachan').accountRead && !konachanAccountChecked) {
      void syncAccountBadge('konachan', true);
    }
  });
  let filterButton = $state<HTMLButtonElement>();
  let filterPanel = $state<HTMLDivElement>();
  let libraryButton = $state<HTMLButtonElement>();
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
  function positionLibrary() { positionPopup(libraryButton, libraryPanel, 232); }
  function dismissLibrary(event: PointerEvent) {
    if (libraryPanel?.matches(':popover-open') && event.target instanceof Node
      && !libraryPanel.contains(event.target) && !libraryButton?.contains(event.target)) libraryPanel.hidePopover();
  }
  let downloadsOpen = $state(false);
  let snapshotsOpen = $state(false);
  let rating = $state<Rating>('all');
  let mode = $state<Mode>(isElectron() ? 'offline' : 'live');
  let connection = $state<ConnectionPreference>('auto');
  let activeConnection = $state<ConnectionPath | null>(null);
  let fallbackReason = $state<string | null>(null);
  let canNext = $state(false);
  let forwardAvailable = $state(false);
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
  let loading = $state(false);
  let pendingList = $state(0);
  let pendingListAppend = $state(false);
  let pendingListPrepend = false;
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
  let display = $state<DisplayPreferences>({ showInfo: true, glass: true, theme: 'system', density: 'standard' });
  const themes = [['system', text.systemTheme], ['light', text.lightTheme], ['dark', text.darkTheme]] as const;
  const densities = [['compact', text.compact], ['standard', text.standard], ['spacious', text.spacious]] as const;
  let savingDisplay = $state(false);
  let displayError = $state('');
  let displayNotice = $state('');
  let selectedIndex = $state<number | null>(null);
  let viewerOrigin: Element | null = null;
  let grid = $state<{ restorePostFocus: (post: Post, origin?: Element | null) => Promise<void>; scrollToPost: (post: Post) => Promise<void>; position: () => {scrollTop: number; activeIndex: number; containerScrollTop?: number}; restorePosition: (position: {scrollTop: number; activeIndex: number; containerScrollTop?: number}) => Promise<void> }>();
  import { restorePageWindows, type BrowsingState } from './lib/navigation';
  import { DiscoveryCache, discoveryCacheKey } from './lib/discovery-cache';
  const discoveryCache = new DiscoveryCache();
  type NavigationEntry = BrowsingState | { surface: 'bookmarks'; id?: undefined; site: Site; scrollTop: number };
  let backStack = $state<NavigationEntry[]>([]), forwardStack = $state<NavigationEntry[]>([]);
  let bookmarksOpen = $state(false);
  let bookmarkSite: Site = 'yandere';
  let loadedView: BrowsingState | null = null;
  let navigationBusy = $state(false), navigationError = $state('');
  let uploader = $state<string | null>(null);
  let uploaderProfile = $state<{id: number; name: string} | null>(null), uploaderError = $state('');
  let uploaderRevision = 0;
  let loginNotice = $state('');
  async function checkpoint(preserveId?: number): Promise<NavigationEntry | null> {
    if (bookmarksOpen) return { surface: 'bookmarks', site: bookmarkSite, scrollTop: bookmarkPanel?.parentElement?.scrollTop ?? 0 };
    if (!loadedView) return null;
    const saved = { ...loadedView, position: grid?.position() ?? loadedView.position, visiblePage, selectedIndex: loadedView.selectedIndex };
    // 成功的空结果只需本地查询状态，不向资源层提交空token快照。
    if (!posts.length) {
      if (!error && !loading) discoveryCache.remember(saved);
      return saved;
    }
    const navIds = [...backStack, ...forwardStack].flatMap(item => item.id ? [item.id] : []);
    if (preserveId !== undefined) navIds.push(preserveId);
    saved.id = await invoke<number>('checkpoint_navigation', { tokens: posts.map(post => post.previewToken), keep: discoveryCache.keepIds(navIds) });
    if (!error && !loading) discoveryCache.remember(saved);
    return saved;
  }
  async function openBookmarks() {
    if (bookmarksOpen || loading || navigationBusy || clearingPreviews || !settingsReady) return;
    navigationBusy = true; navigationError = '';
    const current = ++generation;
    try {
      const outgoing = await checkpoint();
      if (disposed || current !== generation) return;
      if (outgoing) backStack = [...backStack, outgoing].slice(-10);
      forwardStack = [];
      filterPanel?.hidePopover(); libraryPanel?.hidePopover();
      bookmarkSite = site;
      bookmarksOpen = true;
      await tick();
      bookmarkPanel?.focus();
      if (bookmarkPanel?.parentElement) bookmarkPanel.parentElement.scrollTop = 0;
    } catch { navigationError = text.navigationCheckpointFailed; }
    finally { navigationBusy = false; }
  }
  function applyBrowsingSpec(spec: SearchSpec) {
    site = spec.site; uploader = spec.uploader ?? null; queryLimit = spec.limit; sort = spec.sort ?? 'latest'; direction = spec.direction ?? 'desc';
    rating = spec.rating; periodOffset = 0; restoreDiscovery(spec.discovery);
    query = {tags: spec.tags ?? [], excludedTags: spec.excludedTags ?? []};
    restoreScoreRange(spec.aggregateScore); restoreDimensions(spec); restoreAspect(spec.aspectRatio); restoreDates(spec.dateRange);
    searchDraft = null; searchError = '';
  }
  async function navigateHistory(direction: 'back' | 'forward') {
    const stack = direction === 'back' ? backStack : forwardStack, target = stack.at(-1);
    if (!target || loading || navigationBusy || clearingPreviews) return;
    navigationBusy = true; navigationError = '';
    const current = ++generation;
    try {
      const outgoing = await checkpoint();
      if ('surface' in target) {
        if (disposed || current !== generation) return;
        selectedIndex = null; ++viewerRevision;
        if (direction === 'back') { backStack = backStack.slice(0, -1); if (outgoing) forwardStack = [...forwardStack, outgoing].slice(-10); }
        else { forwardStack = forwardStack.slice(0, -1); if (outgoing) backStack = [...backStack, outgoing].slice(-10); }
        site = bookmarkSite = target.site;
        bookmarksOpen = true;
        await tick();
        bookmarkPanel?.focus();
        if (bookmarkPanel?.parentElement) bookmarkPanel.parentElement.scrollTop = target.scrollTop;
        return;
      }
      const keepSnapshot = target.id !== undefined && discoveryCache.keepIds([]).includes(target.id);
      const restored = target.id ? await invoke<Post[]>('restore_navigation', {id: target.id, generation: current, ...(keepSnapshot ? { preserve: true } : {})}) : [];
      if (disposed || current !== generation) return;
      const windows = restorePageWindows(target.windows, restored, target.spec.site);
      if (direction === 'back') { backStack = backStack.slice(0, -1); if (outgoing) forwardStack = [...forwardStack, outgoing].slice(-10); }
      else { forwardStack = forwardStack.slice(0, -1); if (outgoing) backStack = [...backStack, outgoing].slice(-10); }
      await adoptBrowsingState(target, restored, windows, current);
    } catch (cause) { navigationError = typeof cause === 'object' && cause !== null && 'message' in cause && typeof cause.message === 'string' && cause.message ? cause.message : text.navigationCheckpointFailed; }
    finally { navigationBusy = false; }
  }
  async function adoptBrowsingState(target: BrowsingState, restored: Post[], windows: {page: number; posts: Post[]}[], current: number) {
    bookmarksOpen = false;
    applyBrowsingSpec(target.spec); mode = target.mode; connection = target.connection;
    activeConnection = target.path; fallbackReason = target.fallback; posts = restored;
    pageWindow = windows;
    page = pageWindow.at(-1)?.page ?? 1; visiblePage = target.visiblePage; canNext = target.canNext; forwardAvailable = canNext;
    resourceGeneration = current; error = ''; loading = false; pendingList = 0; appendFailed = false; listStopped = false;
    received = restored.length; duplicates = 0; prependFailed = false;
    pagination.reset(); ++gridRevision; selectedIndex = null;
    loadedView = {...target, id: undefined};
    await tick();
    await grid?.restorePosition(target.position);
    selectedIndex = target.selectedIndex;
    void saveRating(); void readUploader();
  }
  async function restoreDiscoveryView(): Promise<boolean> {
    const spec = currentSearch();
    if (!bookmarksOpen && !error && loadedView && discoveryCache.matches(loadedView, spec, mode, connection)) return true;
    const target = discoveryCache.get(spec, mode, connection);
    if (!target) return false;
    navigationBusy = true; navigationError = '';
    const current = ++generation;
    try {
      const outgoing = await checkpoint(target.id);
      if (disposed || current !== generation) return true;
      if (!discoveryCache.matches(target, currentSearch(), mode, connection)) return false;
      const restored = target.id ? await invoke<Post[]>('restore_navigation', {id: target.id, generation: current, preserve: true}) : [];
      if (disposed || current !== generation) return true;
      if (!discoveryCache.matches(target, currentSearch(), mode, connection)) return false;
      const windows = restorePageWindows(target.windows, restored, target.spec.site);
      if (outgoing) backStack = [...backStack, outgoing].slice(-10);
      forwardStack = [];
      const rememberedPeriod = popularPeriod, rememberedDate = popularDate;
      await adoptBrowsingState({...target, selectedIndex: null}, restored, windows, current);
      if (target.spec.discovery?.kind === 'latest') { popularPeriod = rememberedPeriod; popularDate = rememberedDate; }
      if (disposed || current !== generation) return true;
      if (settingsRestored) {
        querySaveError = '';
        try { await invoke('save_search', {spec: target.spec, generation: current}); }
        catch { if (!disposed && current === generation) querySaveError = text.querySaveFailed; }
      }
      return true;
    } catch {
      discoveryCache.delete(spec, mode, connection);
      return false;
    } finally { navigationBusy = false; }
  }
  function refreshList() {
    discoveryCache.clear(site);
    if (loadedView) loadedView.fetchedAt = undefined;
    void load(false, document.activeElement);
  }
  function navigationKey(event: KeyboardEvent) {
    if (event.defaultPrevented || event.isComposing || event.keyCode === 229) return;
    if (document.querySelector('dialog[open], :popover-open')) return;
    if (event.altKey && !event.ctrlKey && !event.metaKey && !event.shiftKey && ['ArrowLeft', 'ArrowRight'].includes(event.key)) {
      event.preventDefault(); void navigateHistory(event.key === 'ArrowLeft' ? 'back' : 'forward');
      return;
    }
    const target = event.target;
    const editable = typeof Element !== 'undefined' && target instanceof Element
      && (target.closest('input, textarea, select, [contenteditable]') !== null || (target as HTMLElement).isContentEditable === true);
    if (!editable && event.key === '/' && !event.ctrlKey && !event.metaKey && !event.altKey && !event.shiftKey) {
      event.preventDefault();
      if (typeof tagSearch !== 'undefined') tagSearch?.focusInput?.(true);
      return;
    }
    if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      if (typeof tagSearch !== 'undefined') tagSearch?.focusInput?.(true);
    }
  }
  async function readUploader() {
    const name = uploader, requestedSite = site, current = ++uploaderRevision;
    uploaderProfile = null; uploaderError = '';
    if (!name || mode === 'offline' || !(siteCapability(requestedSite).api || isElectron() && siteCapability(requestedSite).uploader)) return;
    try {
      const value = await invoke<{id: number; name: string}>('get_uploader_profile', {site: requestedSite, name});
      if (!disposed && current === uploaderRevision && site === requestedSite && uploader === name) uploaderProfile = value;
    } catch (cause) {
      if (!disposed && current === uploaderRevision && site === requestedSite && uploader === name) {
        uploaderError = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : String(cause);
      }
    }
  }
  function openUploader(selectedSite: Site, name: string) {
    if ((loading && viewerPageRequest?.generation !== resourceGeneration) || clearingPreviews || navigationBusy || !siteCapability(selectedSite).uploader) return;
    site = selectedSite;
    selectedIndex = null; favoritesOpen = false; viewHistoryOpen = false; accountReadOpen = false;
    uploader = name; connection = 'auto'; mode = 'live'; query = {tags: [], excludedTags: []}; searchDraft = null; restoreDiscovery(); sort = 'latest'; direction = 'desc'; queryLimit = 24;
    restoreScoreRange(null); restoreDimensions({}); restoreAspect(null); restoreDates(null);
    void readUploader(); void load(true);
  }
  async function finishGridViewer() {
    const post = selectedIndex === null ? null : posts[selectedIndex];
    const origin = viewerOrigin;
    viewerOrigin = null;
    const current = generation;
    selectedIndex = null;
    ++viewerRevision;
    viewerPrefetchAttempts.clear();
    if (loadedView) loadedView.selectedIndex = null;
    await tick();
    if (disposed || current !== generation || selectedIndex !== null || !post) return;
    await grid?.scrollToPost(post);
    if (!disposed && current === generation && selectedIndex === null) await grid?.restorePostFocus(post, origin);
  }
  let favoritesOpen = $state(false);
  let historyOpen = $state(false);
  let viewHistoryOpen = $state(false);
  let searchDraft = $state<string | null>(null);
  let query = $state<TagQuery>({ tags: [], excludedTags: [] });
  type FilterKind = 'width' | 'height' | 'aspect' | 'date' | 'score';
  let filters = $state<FilterKind[]>([]);
  // 全部已验证的筛选条件均可在面板中添加、修改和移除，并与搜索框语法同步。
  const filterKinds: FilterKind[] = ['width', 'height', 'aspect', 'score', 'date'];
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
  function selectPeriod(value: string) { if (navigationBusy || clearingPreviews || !settingsReady) return; popularDate = value; changePopular(); }
  function selectPeriodKind() { if (navigationBusy || clearingPreviews || !settingsReady) return; periodOffset = 0; selectPeriod(periodTabs(popularPeriod === 'recent' ? 'day' : popularPeriod)[0].value); }
  function selectShape(value: string) {
    aspectMin = value === 'landscape' ? '1.001' : value === 'square' ? '1' : '';
    aspectMax = value === 'portrait' ? '0.999' : value === 'square' ? '1' : '';
  }
  let queryLimit = $state(24);
  let direction = $state<'asc' | 'desc'>('desc');
  let sort = $state<NonNullable<SearchSpec['sort']>>('score');
  let discovery = $state<Discovery>(rankedDiscovery('day', rankingToday()));
  const activeSpec = $derived<SearchSpec>({
    site, uploader, rating, page: 1, limit: queryLimit, dateRange, sort, direction,
    discovery, aggregateScore: scoreRange, width: widthRange, height: heightRange,
    aspectRatio: aspectRange, tags: query.tags, excludedTags: query.excludedTags,
  });
  const appliedSearchInput = $derived(formatSearchSyntax(activeSpec));
  const searchInput = $derived(searchDraft ?? appliedSearchInput);
  const legacyPopular = $derived(discovery.kind === 'recent' || discovery.kind === 'calendar');
  const popular = $derived(legacyPopular || discovery.kind === 'rankedPeriod');
  const browsingMode = $derived(browseMode(activeSpec));
  let popularPeriod = $state<PopularPeriod>('day');
  let popularDate = $state(rankingToday());
  const periods = $derived(periodTabs(popularPeriod === 'recent' ? 'day' : popularPeriod, periodOffset));
  const activePeriodValue = $derived(periodTabs(popularPeriod === 'recent' ? 'day' : popularPeriod, 0, popularDate)[0]?.value);

  function restoreDiscovery(value?: Discovery) {
    discovery = copyDiscovery(value);
    popularPeriod = discovery.kind === 'calendar' || discovery.kind === 'rankedPeriod' ? discovery.period : discovery.kind === 'recent' ? 'recent' : 'day';
    popularDate = dateInput(discovery);
  }
  async function openDiscovery(next: 'latest' | 'popular' | 'random') {
    if (!settingsReady || clearingPreviews || navigationBusy) return;
    const pendingKey = loading ? discoveryCacheKey(currentSearch(), mode, connection) : null;
    uploader = null; uploaderProfile = null; periodOffset = 0;
    if (next === 'popular') {
      try {
        const period = popularPeriod === 'recent' ? 'day' : popularPeriod;
        discovery = rankedDiscovery(period, popularDate);
        popularPeriod = period;
      }
      catch { searchError = text.popularDateInvalid; return; }
    } else discovery = { kind: 'latest' };
    queryLimit = 24;
    query = { tags: [], excludedTags: [] }; searchDraft = null; searchError = '';
    restoreScoreRange(null); restoreDimensions({}); restoreAspect(null); restoreDates(null);
    sort = next === 'popular' ? 'score' : next; direction = 'desc';
    if (next === 'popular') mode = 'live';
    if (pendingKey && pendingKey === discoveryCacheKey(currentSearch(), mode, connection)) return;
    if (!await restoreDiscoveryView()) void load(true);
  }
  function changePopular() {
    if (navigationBusy || clearingPreviews || !settingsReady) return;
    try { discovery = rankedDiscovery(popularPeriod === 'recent' ? 'day' : popularPeriod, popularDate); }
    catch { searchError = text.popularDateInvalid; return; }
    sort = 'score'; direction = 'desc'; queryLimit = 24;
    searchDraft = null; searchError = ''; void load(true);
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
  let bookmarkPanel = $state<HTMLElement>();
  let bookmarkManaging = $state(false);
  let editingBookmark = $state<LocalInteger | null>(null);
  let selectedBookmarks = $state<string[]>([]);
  const visibleBookmarks = $derived(bookmarkEntries(savedSearches));
  const selectedBookmarkIds = $derived(visibleBookmarks.filter(entry => selectedBookmarks.includes(String(entry.item.id))).flatMap(entry => entry.ids));
  let knownTagTypes = $state<Record<string, string>>({});
  function rememberTagTypes(types: Record<string, string>) {
    knownTagTypes = Object.fromEntries(Object.entries({...knownTagTypes, ...Object.fromEntries(Object.entries(types).filter(([,kind]) => kind !== 'unknown'))}).slice(-512));
  }
  function toggleBookmark(id: LocalInteger) {
    const key = String(id);
    selectedBookmarks = selectedBookmarks.includes(key) ? selectedBookmarks.filter(item => item !== key) : [...selectedBookmarks, key];
  }
  function editBookmark(item: SavedSearch) {
    editingBookmark = item.id;
    if (savedDrafts[item.id] === item.name) savedDrafts[item.id] = tagBookmarkName(item.spec.site, visibleBookmarks.find(entry => entry.item.id === item.id)?.label ?? item.name);
    void tick().then(() => bookmarkPanel?.querySelector<HTMLInputElement>('[data-setting="saved-rename-name"]')?.focus());
  }
  const bookmarkSpec = $derived(searchBookmarkSpec(activeSpec));
  const bookmarkAlreadySaved = $derived(savedSearches.some(item => isTagBookmark(bookmarkSpec)
    ? isTagBookmark(item.spec) && item.spec.tags?.[0] === bookmarkSpec.tags?.[0]
    : searchBookmarkKey(item.spec) === searchBookmarkKey(bookmarkSpec)));
  let savedDrafts = $state<Record<string, string>>({});
  const savedDirtyCount = $derived(savedSearches.filter(item => savedDrafts[item.id] !== item.name).length);
  let verificationRefreshing = false;
  let accountLoginSite = $state<Site | null>(null);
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
  const searchDraftChanged = $derived(searchInput !== appliedSearchInput
    || scoreMin !== String(scoreRange?.min ?? '') || scoreMax !== String(scoreRange?.max ?? '')
    || widthMin !== String(widthRange?.min ?? '') || widthMax !== String(widthRange?.max ?? '')
    || heightMin !== String(heightRange?.min ?? '') || heightMax !== String(heightRange?.max ?? '')
    || dateMin !== formatDate(dateRange?.min) || dateMax !== formatDate(dateRange?.max)
    || aspectMin !== String(aspectRange?.min ?? '') || aspectMax !== String(aspectRange?.max ?? ''));
  async function restoreSearchDraft() {
    restoreScoreRange(scoreRange); restoreDimensions({ width: widthRange, height: heightRange }); restoreAspect(aspectRange); restoreDates(dateRange);
    searchDraft = null; searchError = '';
    filterPanel?.hidePopover();
    await tick(); tagSearch?.focusInput();
  }
  async function clearSearchFilters() {
    if (!settingsReady || navigationBusy || clearingPreviews || popular || !siteCapability(site).browsing) return;
    query = { tags: [], excludedTags: [] };
    searchDraft = null; searchError = '';
    restoreScoreRange(null); restoreDimensions({}); restoreAspect(null); restoreDates(null);
    filterPanel?.hidePopover();
    void load(true);
    await tick(); tagSearch?.focusInput();
  }
  const profile = $derived(siteProfiles[site]);
  let disposed = false;
  let firstGridPreview = false;
  function gridPreviewReady() {
    if (!firstGridPreview) {
      firstGridPreview = true;
      performance.mark('anime:first-grid-preview');
    }
  }
  let generation = Date.now() * 1000;
  const pagination = new Pagination();
  let viewerRevision = 0;
  let viewerPageRequest: { generation: number; viewer: number; target: number; request: Promise<void> } | null = null;
  const viewerPrefetchAttempts = new Set<string>();
  const ratingOptions: Rating[] = ['all', 'safe', 'questionable', 'explicit'];

  async function load(reset = false, focusOrigin?: Element | null, append = false, prepend = false, keepViewer = false) {
    if (navigationBusy) return;
    const viewer = viewerRevision;
    const navigationRequest = ++generation;
    if (!append && (bookmarksOpen || loadedView) && isDesktop()) {
      navigationBusy = true;
      try { const previous = await checkpoint(); if (disposed || navigationRequest !== generation) return; if (previous) { backStack = [...backStack, previous].slice(-10); forwardStack = []; } }
      catch { if (disposed || navigationRequest !== generation) return; navigationError = text.navigationCheckpointFailed; }
      finally { navigationBusy = false; }
    }
    bookmarksOpen = false;
    if (!keepViewer) selectedIndex = null;
    if (!append) viewerPrefetchAttempts.clear();
    if (reset) { page = 1; activeConnection = null; pagination.reset(); }
    // 同一查询后续页固定首个成功路径，自动切换时从第一页重新读取。
    const selectedConnection = (append || page > 1) && connection === 'auto' && activeConnection !== null && activeConnection !== 'offline'
      ? activeConnection : connection;
    const current = ++generation;
    pagination.begin({ generation: current, page, site, mode, finite: legacyPopular,
      path: mode === 'offline' ? 'offline' : selectedConnection === 'auto' ? null : selectedConnection });
    if (!append) { posts = []; pageWindow = []; loadedView = null; ++gridRevision; visiblePage = page; resourceGeneration = current; forwardAvailable = false; }
    appendFailed = false;
    if (!keepViewer) canNext = false;
    received = 0; duplicates = 0;
    fallbackReason = null;
    error = ''; listStopped = false;
    if (!isDesktop()) { error = text.browserNotice; return; }
    loading = true; pendingList = current; pendingListAppend = append; pendingListPrepend = prepend;
    if (focusOrigin !== undefined) void revealListPending(focusOrigin, () => !disposed && current === generation && loading);
    try {
      const spec: SearchSpec = { ...currentSearch(), page };
      const cacheEpoch = append ? loadedView?.cacheEpoch : discoveryCache.epoch(spec.site);
      const result = await invoke<Page>('list_posts', {
        spec, mode, generation: resourceGeneration, requestGeneration: current, connection: selectedConnection,
        retainTokens: append ? posts.map(post => post.previewToken) : null,
      });
      if (current === generation) {
        pendingList = 0; loading = false;
        if (keepViewer && (selectedIndex === null || viewer !== viewerRevision)) {
          page = pageWindow.at(-1)?.page ?? page;
          return;
        }
        const accepted = pagination.accept(current, result);
        if (!accepted) return;
        const previousLastPage = pageWindow.at(-1)?.page ?? 0;
        // 预加载期间允许继续切图，提交时以此刻正在查看的图片为准。
        const viewing = keepViewer && selectedIndex !== null ? posts[selectedIndex] : null;
        // 连续重复／空页只保留最新边界，避免挤掉详情仍在查看的图片页。
        const oppositeEdge = prepend ? pageWindow.length - 1 : 0;
        const retained = keepViewer ? pageWindow.filter((item, index) => item.posts.length > 0 || index === oppositeEdge) : pageWindow;
        const merged = mergePageWindow(append ? retained : [], { page, posts: accepted.posts }, prepend);
        if (viewing && !merged.some(item => item.posts.some(post => post.site === viewing.site && post.postId === viewing.postId))) {
          page = previousLastPage; canNext = forwardAvailable;
          return;
        }
        pageWindow = merged;
        page = pageWindow[pageWindow.length - 1].page;
        posts = pageWindow.flatMap(item => item.posts);
        if (viewing && selectedIndex !== null) selectedIndex = posts.findIndex(post => post.site === viewing.site && post.postId === viewing.postId);
        rememberTagTypes(Object.assign({}, ...posts.map(post => post.tagTypes))); received = accepted.received;
        duplicates = accepted.duplicates;
        if (!prepend) forwardAvailable = accepted.canNext;
        else if (page < previousLastPage) forwardAvailable = true;
        canNext = forwardAvailable;
        activeConnection = result.connection;
        fallbackReason = result.fallbackReason;
        const fetchedAt = append ? loadedView?.fetchedAt : Date.now();
        loadedView = { fetchedAt, cacheEpoch, spec: JSON.parse(JSON.stringify(spec)), mode, connection, path: activeConnection, fallback: fallbackReason, windows: pageWindow.map(item => ({page: item.page, ids: item.posts.map(post => post.postId)})), canNext, visiblePage, position: {scrollTop: 0, activeIndex: 0}, selectedIndex: keepViewer ? selectedIndex : null };
        // 仅保存被当前代次接受的成功查询，失败及未提交草稿不覆盖旧记录。
        if (settingsRestored && !keepViewer) {
          querySaveError = '';
          try { await invoke('save_search', { spec, generation: current }); }
          catch { if (!disposed && current === generation) querySaveError = text.querySaveFailed; }
        }
      }
    } catch (cause) {
      if (current === generation) {
        if (keepViewer && (selectedIndex === null || viewer !== viewerRevision)) {
          page = pageWindow.at(-1)?.page ?? page;
          return;
        }
        if (typeof cause === 'object' && cause !== null && 'code' in cause && cause.code === 'restart_query') {
          if (!keepViewer) { await load(true, focusOrigin); return; }
        }
        if (append) page = pageWindow.at(-1)?.page ?? 1;
        appendFailed = append; prependFailed = prepend;
        error = cause instanceof Error && cause.message === 'pagination_contract' ? text.paginationContract
          : typeof cause === 'object' && cause !== null && 'message' in cause
          ? String(cause.message) : String(cause);
      }
    } finally { if (current === generation) {
      loading = false; pendingList = 0; pendingListAppend = false; pendingListPrepend = false;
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
    if (bookmarksOpen || navigationBusy || loading || clearingPreviews || !settingsReady || selectedIndex !== null || !canNext || error || page >= MAX_PAGE) return;
    ++page;
    await load(false, undefined, true);
  }
  async function loadPrevious() {
    if (bookmarksOpen || navigationBusy || loading || clearingPreviews || !settingsReady || selectedIndex !== null || error || (pageWindow[0]?.page ?? 1) <= 1) return;
    page = pageWindow[0].page - 1;
    await load(false, undefined, true, true);
  }
  function retryAppend() {
    if (loading || !appendFailed) return;
    const target = prependFailed ? (pageWindow[0]?.page ?? 2) - 1 : (pageWindow.at(-1)?.page ?? 0) + 1;
    if (target < 1 || target > MAX_PAGE) return;
    page = target;
    void load(false, undefined, true, prependFailed);
  }
  function gridPosition(index: number, end?: number, atEnd = false) {
    if (selectedIndex !== null) return;
    visiblePage = pageAtPosition(pageWindow, index, end, atEnd) ?? page;
  }
  function syncViewerIndex(index: number) {
    selectedIndex = index;
    const post = posts[index];
    if (!post) return;
    visiblePage = pageAtPosition(pageWindow, index) ?? visiblePage;
    if (loadedView) { loadedView.selectedIndex = index; loadedView.visiblePage = visiblePage; }
  }
  function viewerPostIndex(selected: Post) {
    return posts.findIndex(post => post.site === selected.site && post.postId === selected.postId);
  }
  async function loadViewerPage(target: number, delta: number, scope: number, selected: Post): Promise<void> {
    const viewer = viewerRevision;
    while (viewerPageRequest?.generation === scope) {
      const inFlight = viewerPageRequest;
      if (inFlight.viewer === viewer && inFlight.target === target) return inFlight.request;
      await inFlight.request.catch(() => {});
      if (viewerPageRequest === inFlight) break;
    }
    if (disposed || scope !== resourceGeneration || viewer !== viewerRevision || loading || clearingPreviews || navigationBusy || selectedIndex === null
      || viewerPostIndex(selected) !== selectedIndex || pageWindow.some(item => item.page === target)) return;
    // 相反方向等共享列表入口空闲后，再核对边界和目标页。
    const edge = delta < 0 ? pageWindow[0]?.page ?? 1 : pageWindow.at(-1)?.page ?? page;
    if (target !== edge + delta || target < 1 || target > MAX_PAGE || delta > 0 && !forwardAvailable) return;
    page = target;
    const request = load(false, undefined, true, delta < 0, true).then(() => {
      if (scope === resourceGeneration && viewer === viewerRevision && selectedIndex !== null && error) throw new Error(error);
    });
    const entry = { generation: scope, viewer, target, request };
    viewerPageRequest = entry;
    try { await request; }
    finally { if (viewerPageRequest === entry) viewerPageRequest = null; }
  }
  async function prefetchViewerPages(selected: Post) {
    const scope = resourceGeneration, viewer = viewerRevision;
    // 最多补三页短页；遇到没有新增图片的页就等用户显式翻页。
    for (const delta of [1, -1]) {
      for (let attempt = 0; attempt < (delta > 0 ? 3 : 1); attempt++) {
        const current = viewerPostIndex(selected);
        if (disposed || scope !== resourceGeneration || viewer !== viewerRevision || current < 0 || selectedIndex !== current) return;
        const remaining = posts.length - current - 1;
        if (delta > 0 ? remaining >= 3 || !forwardAvailable || !pageWindow.at(-1)?.posts.length : current !== 0) break;
        const target = delta > 0 ? (pageWindow.at(-1)?.page ?? page) + 1 : (pageWindow[0]?.page ?? 1) - 1;
        if (target < 1 || target > MAX_PAGE) break;
        // 不让后台补页为容纳新页而淘汰当前图。
        const evicted = delta > 0 ? pageWindow[0] : pageWindow.at(-1);
        if (pageWindow.length === 5 && evicted?.posts.includes(posts[current])) break;
        const key = `${scope}:${target}`;
        if (viewerPrefetchAttempts.has(key)) break;
        if (loading && viewerPageRequest?.generation !== scope) return;
        viewerPrefetchAttempts.add(key);
        try { await loadViewerPage(target, delta, scope, selected); }
        catch { return; }
        if (!pageWindow.find(item => item.page === target)?.posts.length) break;
      }
    }
  }
  async function viewerBoundary(delta: number): Promise<Post | null> {
    if (selectedIndex === null) return null;
    const selected = posts[selectedIndex], scope = resourceGeneration, viewer = viewerRevision;
    if (posts[selectedIndex + delta]) return posts[selectedIndex + delta];
    const target = delta < 0 ? (pageWindow[0]?.page ?? 1) - 1 : (pageWindow.at(-1)?.page ?? page) + 1;
    await loadViewerPage(target, delta, scope, selected);
    if (disposed || scope !== resourceGeneration || viewer !== viewerRevision || selectedIndex === null) return null;
    const current = viewerPostIndex(selected);
    if (current < 0 || selectedIndex !== current) return null;
    return posts[current + delta] ?? null;
  }
  async function stopList() {
    if (!pendingList) return;
    const requested = pendingList, wasAppend = pendingListAppend, wasPrepend = pendingListPrepend;
    const current = ++generation, origin = document.activeElement;
    pendingList = 0; pendingListAppend = false; pendingListPrepend = false; loading = false; listStopped = true; error = '';
    if (wasAppend) {
      page = pageWindow.at(-1)?.page ?? 1;
      appendFailed = true; prependFailed = wasPrepend;
    }
    try { await invoke('cancel_list_request', { generation: requested }); }
    catch { if (!disposed && current === generation) error = text.stopListFailed; }
    finally { await revealListResult(origin, () => !disposed && current === generation && !loading); }
  }
  let initializing = false;
  async function initialize() {
    if (initializing) return;
    initializing = true;
    try {
    initializationError = false;
    if (isDesktop()) {
      try { await loadCapabilities(); }
      catch { if (!disposed) initializationError = true; return; }
      try {
        const settings = await invoke<Settings>('get_settings');
        if (disposed) return;
        rating = settings.rating;
        display = {...settings.display, glass: settings.display.glass ?? true};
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
          searchDraft = null;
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
      if (initialSite === 'konachan') konachanAccountChecked = true;
      void syncAccountBadge(initialSite, true);
      // 初始位于 Yande.re 时不提前拉起 Konachan 浏览器窗口；切入 Konachan 或打开账号面板时再按需静默预热与恢复。
      if (initialSite === 'konachan') void syncAccountBadge('yandere');
    }
    if (isDesktop() && supportsDesktopAction('get_download_activity')) {
      void invoke<unknown[]>('get_download_activity')
        .then(items => { if (!disposed && Array.isArray(items)) activeDownloads = items.length > 0; })
        .catch(() => {});
    }
    if (isDesktop()) void readSavedSearches();
    await load();
    } finally { initializing = false; }
  }
  async function ratingChanged() {
    if (navigationBusy || clearingPreviews || !settingsReady) return;
    // 过滤立即生效；保存与只读核对不改变当前选择或再次发起搜索。
    searchDraft = null; searchError = '';
    void load(true);
    await saveRating();
  }
  let ratingDirty = false;
  async function saveRating() {
    if (!isDesktop() || !settingsReady) return;
    if (savingRating) { ratingDirty = true; return; }
    savingRating = true;
    try {
      do {
        ratingDirty = false;
        const requested = rating;
        settingsError = ''; settingsNotice = '';
        const result = await confirmPreference(requested, () => invoke('save_rating', { rating: requested }),
          () => invoke('get_settings'), savedRating, (left,right) => left === right);
        if (disposed) return;
        settingsError = result === 'different' ? text.settingsSaveDifferent : result === 'unknown' ? text.settingsSaveFailed : '';
        settingsNotice = result === 'readBack' ? text.settingsReadBack : '';
      } while (ratingDirty && !disposed);
    } finally {
      if (!disposed) savingRating = false;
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
  async function resumeVerifiedSite() {
    if (disposed || !settingsReady || accountReadOpen || verificationRefreshing) return;
    verificationRefreshing = true;
    discoveryCache.clear('konachan');
    const generation = nextIdentityCheck();
    try {
      // 新的验证文档会撤销旧隔离世界绑定；无论当前停在哪个站点，记住的 Konachan 账号均自动重新认证并核对稳定ID。
      const saved = await accountSession.saved('konachan');
      if (disposed || accountReadOpen) return;
      if (saved) {
        try {
          await accountSession.restore('konachan', generation);
          const notice = await accountSession.notice('konachan');
          if (!disposed && site === 'konachan') loginNotice = notice;
        }
        catch (cause) { if (!disposed && site === 'konachan') loginNotice = identityError(cause); }
      }
    } catch { /* 钱包状态不可读仍可恢复公开浏览，账号保留显式登录入口。 */ }
    finally {
      verificationRefreshing = false;
      if (typeof syncAccountBadge === 'function') void syncAccountBadge('konachan');
      if (!disposed && site === 'konachan' && !accountReadOpen && !bookmarksOpen) void load(true);
    }
  }
  async function clearPreviews() {
    if (!isDesktop() || clearingPreviews || navigationBusy) return;
    clearingPreviews = true;
    discoveryCache.clear();
    cacheError = '';
    ++generation;
    posts = [];
    loadedView = null;
    try { await invoke('clear_preview_cache'); }
    catch { if (!disposed) cacheError = text.clearPreviewsFailed; }
    finally { if (!disposed) { clearingPreviews = false; void readCacheStatus(); if (!bookmarksOpen) await load(true); } }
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
  let displayDirty = false;
  function selectDisplay<K extends 'theme' | 'density'>(key: K, value: DisplayPreferences[K]) {
    if (display[key] === value) return;
    display[key] = value;
    void displayChanged();
  }
  async function displayChanged() {
    if (!isDesktop() || !settingsReady) return;
    if (savingDisplay) { displayDirty = true; return; }
    savingDisplay = true;
    try {
      do {
        displayDirty = false;
        const requested = { ...display };
        displayError = ''; displayNotice = '';
        const result = await confirmPreference(requested, () => invoke('save_display', { display: requested }),
          () => invoke('get_settings'), savedDisplay, sameDisplay);
        if (disposed) return;
        displayError = result === 'different' ? text.displaySaveDifferent : result === 'unknown' ? text.displaySaveFailed : '';
        displayNotice = result === 'readBack' ? text.settingsReadBack : '';
      } while (displayDirty && !disposed);
    } finally {
      if (!disposed) savingDisplay = false;
    }
  }
  function search(event?: SubmitEvent) {
    event?.preventDefault();
    if (navigationBusy || clearingPreviews || !settingsReady) return;
    const filterSubmission = event?.currentTarget instanceof HTMLFormElement && event.currentTarget.classList.contains('score-filter');
    const scoreDraftChanged = scoreMin !== String(scoreRange?.min ?? '') || scoreMax !== String(scoreRange?.max ?? '');
    const widthDraftChanged = widthMin !== String(widthRange?.min ?? '') || widthMax !== String(widthRange?.max ?? '');
    const heightDraftChanged = heightMin !== String(heightRange?.min ?? '') || heightMax !== String(heightRange?.max ?? '');
    const dateDraftChanged = dateMin !== formatDate(dateRange?.min) || dateMax !== formatDate(dateRange?.max);
    const aspectDraftChanged = aspectMin !== String(aspectRange?.min ?? '') || aspectMax !== String(aspectRange?.max ?? '');
    const textDraftActive = searchDraft !== null && searchDraft !== appliedSearchInput;
    try {
      const syntax = (!filterSubmission || textDraftActive) ? parseSearchSyntax(searchInput, siteCapability(site).query.maxTags) : null;
      const nextQuery = syntax ? { tags: syntax.tags, excludedTags: syntax.excludedTags } : { tags: [...query.tags], excludedTags: [...query.excludedTags] };
      const usePanel = (changed: boolean, parsed: unknown, current: unknown) => filterSubmission || (changed && JSON.stringify(parsed ?? null) === JSON.stringify(current ?? null));
      const nextRange = usePanel(scoreDraftChanged, syntax?.aggregateScore, scoreRange) ? parseScoreRange(scoreMin, scoreMax) : syntax?.aggregateScore ?? null;
      const nextWidth = usePanel(widthDraftChanged, syntax?.width, widthRange) ? parseDimensionRange(widthMin, widthMax) : syntax?.width ?? null;
      const nextHeight = usePanel(heightDraftChanged, syntax?.height, heightRange) ? parseDimensionRange(heightMin, heightMax) : syntax?.height ?? null;
      const nextDates = usePanel(dateDraftChanged, syntax?.dateRange, dateRange) ? parseDateRange(dateMin, dateMax) : syntax?.dateRange ?? null;
      const nextAspect = usePanel(aspectDraftChanged, syntax?.aspectRatio, aspectRange) ? parseAspectRange(aspectMin, aspectMax) : syntax?.aspectRatio ?? null;
      if (nextDates && syntax?.discovery) throw new Error('discovery_date');
      periodOffset = 0;
      if (syntax) {
        restoreDiscovery(filterSubmission && !textDraftActive ? undefined : syntax.discovery);
        sort = syntax.sort ?? 'latest'; direction = syntax.direction ?? 'desc'; queryLimit = syntax.limit ?? 24;
        if (syntax.discovery) mode = 'live';
        uploader = syntax.uploader ?? null; uploaderProfile = null; void readUploader();
        if (syntax.rating && syntax.rating !== rating) { rating = syntax.rating; void saveRating(); }
      }
      if (filterSubmission && popular) { restoreDiscovery(); queryLimit = 24; sort = 'latest'; direction = 'desc'; }
      query = nextQuery; restoreDates(nextDates); restoreAspect(nextAspect); restoreScoreRange(nextRange); restoreDimensions({ width: nextWidth, height: nextHeight });
    }
    catch (cause) {
      searchError = cause instanceof Error && cause.message === 'discovery_date' ? text.popularDateInvalid : cause instanceof Error && cause.message === 'aspect_range' ? text.aspectInvalid : cause instanceof Error && cause.message === 'dimension_range' ? text.dimensionInvalid : cause instanceof Error && cause.message === 'score_range' ? text.scoreRangeInvalid : cause instanceof Error && cause.message === 'query_limit' ? text.searchPageLimit : cause instanceof Error && cause.message === 'limit' ? text.searchLimit : text.searchInvalid;
      return;
    }
    searchError = '';
    searchDraft = null;
    if (filterSubmission) filterPanel?.hidePopover();
    void load(true);
  }
  function siteChanged() {
    if (bookmarksOpen) bookmarkSite = site;
    uploader = null; uploaderProfile = null; loginNotice = ''; periodOffset = 0;
    if ((connection === 'api' && !siteCapability(site).api)
      || (connection === 'webpage' && !siteCapability(site).webpage)) connection = 'auto';
    if (site === 'konachan') mode = 'live';
    restoreDiscovery(); queryLimit = 24;
    restoreScoreRange(null);
    restoreDimensions({}); restoreAspect(null); restoreDates(null);
    // 换站点回到其最新列表；不把 yande.re 的已验证搜索能力套给其他站。
    searchDraft = null; query = { tags: [], excludedTags: [] }; searchError = ''; direction = 'desc'; sort = 'latest';
    if (typeof syncAccountBadge === 'function') void syncAccountBadge(site, true);
    if (!bookmarksOpen) void load(true);
  }
  function applyImageTag(selectedSite: Site, tag: string) {
    if (navigationBusy || clearingPreviews || !settingsReady) return;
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
    restoreDimensions({ width: widthRange, height: heightRange }); restoreAspect(aspectRange); restoreDates(dateRange);
    searchDraft = null;
    void load(true, origin);
  }
  function currentSearch(): SearchSpec { return { site, uploader, rating, page: 1, limit: queryLimit, dateRange, sort, direction, discovery: copyDiscovery(discovery), aggregateScore: scoreRange ? { ...scoreRange } : null, width: widthRange ? { ...widthRange } : null, height: heightRange ? { ...heightRange } : null, aspectRatio: aspectRange ? { ...aspectRange } : null, tags: [...query.tags], excludedTags: [...query.excludedTags] }; }
  function sortChanged() { if (navigationBusy || clearingPreviews || !settingsReady) return; if (sort === 'ratio' || sort === 'random') direction = 'desc'; searchDraft = null; void load(true); }
  function acceptSaved(searches: SavedSearch[], renamedId?: LocalInteger) {
    savedDrafts = savedNameDrafts(savedSearches, savedDrafts, searches, renamedId);
    savedSearches = searches;
    const entries = bookmarkEntries(searches);
    selectedBookmarks = selectedBookmarks.filter(id => entries.some(entry => String(entry.item.id) === id));
    if (!entries.some(entry => entry.item.id === editingBookmark)) editingBookmark = null;
  }
  async function restoreSavedName(item: SavedSearch, input?: HTMLInputElement | null) {
    if (savedSearchesBusy) return;
    const origin = document.activeElement;
    savedDrafts[item.id] = item.name;
    await tick();
    if (!disposed && bookmarkPanel?.isConnected && input?.isConnected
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
    if (disposed || current !== savedFeedbackRevision || savedSearchesBusy || !bookmarkPanel?.isConnected
      || document.querySelector('dialog[open]') || document.activeElement !== origin && document.activeElement !== document.body) return;
    const row = bookmarkPanel.querySelector<HTMLElement>(id === null ? '[data-status="saved-feedback"]' : `[data-saved-id="${id}"]`);
    const control = row?.querySelector<HTMLElement>('[data-action="apply-saved"]:not(:disabled)') ?? row;
    control?.focus({ preventScroll: true });
  }
  async function saveCurrentBookmark() {
    if (loading || clearingPreviews || !settingsReady || searchDraftChanged || !savedSearchesConfirmed || savedSearchesBusy || savedSearches.length >= 20 || error) return;
    if (navigationBusy || bookmarkAlreadySaved) return;
    const spec = searchBookmarkSpec(currentSearch());
    const name = isTagBookmark(spec) ? tagBookmarkName(site, spec.tags![0]) : searchBookmarkName(spec);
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
      case 'delete': case 'deleteMany': return text.removeSearch;
      case 'reorder': return text.moveBookmark;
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
    applySearch(appliedBookmark(item, site));
  }
  function applySearch(original: SearchSpec) {
    if (navigationBusy || clearingPreviews || !settingsReady) return;
    const origin = document.activeElement;
    if (!siteCapability(original.site).browsing) return;
    const spec = restoredSearch(original, rating);
    if (spec.site !== site) loginNotice = '';
    site = spec.site; uploader = spec.uploader ?? null; periodOffset = 0; void readUploader();
    if (spec.site === 'konachan' || (spec.discovery && spec.discovery.kind !== 'latest')) mode = 'live';
    queryLimit = spec.limit;
    direction = spec.direction ?? 'desc';
    sort = spec.sort ?? 'latest';
    restoreDiscovery(spec.discovery);
    query = { tags: spec.tags ?? [], excludedTags: spec.excludedTags ?? [] };
    restoreScoreRange(spec.aggregateScore);
    restoreDimensions(spec); restoreAspect(spec.aspectRatio); restoreDates(spec.dateRange);
    searchDraft = null; searchError = '';
    historyOpen = false;
    void load(true, origin);
  }
  function openLegacyAlternative() {
    if (!isElectron() || !legacyPopular || loading || navigationBusy || clearingPreviews) return;
    const alternative = legacyRankingAlternative(currentSearch());
    if (alternative) applySearch(alternative);
  }
  $effect(() => {
    const theme = display.theme;
    document.documentElement.dataset.theme = theme;
    document.documentElement.dataset.titlebar = customTitlebar ? 'custom' : 'system';
    if (customTitlebar) void invoke<{title: string}>('set_window_theme', {theme})
      .then(result => { if (!disposed && typeof result?.title === 'string') windowTitle = result.title; })
      .catch(() => { /* 原生按钮保持可用；外观失败不阻断业务或关闭窗口。 */ });
  });
  $effect(() => { document.documentElement.dataset.glass = display.glass ? 'on' : 'off'; });
  onMount(() => {
    void initialize();
    return onSiteApiReady(() => { void resumeVerifiedSite(); });
  });
  onDestroy(() => { disposed = true; ++generation; clearTimeout(bookmarkFeedbackTimer); if (isDesktop()) void invoke('cancel_requests').catch(() => {}); });
</script>

<svelte:window onkeydown={navigationKey} onpointerdown={dismissLibrary} onresize={() => { if (filterPanel?.matches(':popover-open')) positionFilters(); if (libraryPanel?.matches(':popover-open')) positionLibrary(); }} />

{#snippet browsingTools()}
  <div class="header-tools">
    <nav class="browse-navigation" aria-label="浏览导航"><button data-action="navigate-back" title={`${text.back} (Alt+←)`} aria-keyshortcuts="Alt+ArrowLeft" disabled={!backStack.length || loading || navigationBusy || clearingPreviews} onclick={() => navigateHistory('back')} aria-label={text.back}><Icon name="back" /></button><button data-action="navigate-forward" title={`${text.forward} (Alt+→)`} aria-keyshortcuts="Alt+ArrowRight" disabled={!forwardStack.length || loading || navigationBusy || clearingPreviews} onclick={() => navigateHistory('forward')} aria-label={text.forward}><Icon name="forward" /></button>
      <button data-action={pendingList ? 'stop-list' : 'refresh-list'} data-ui-status={loading ? 'busy' : undefined}
        aria-label={pendingList ? text.stopList : sort === 'random' ? text.randomBatch : text.refresh}
        title={pendingList ? `${text.loading} · ${text.stopList}` : activeConnection && fallbackReason ? `${text.activeConnection}：${text[activeConnection]} · ${text.fallback}` : loading ? text.loading : sort === 'random' ? text.randomBatch : text.refresh}
        onclick={pendingList ? stopList : refreshList} disabled={!pendingList && (bookmarksOpen || loading || !settingsReady || clearingPreviews || navigationBusy)}><Icon name={pendingList ? 'stop' : sort === 'random' ? 'shuffle' : 'refresh'} /></button>
      <span class="visually-hidden" role="status">{loading ? text.loading : ''}</span>
    </nav>
    <div class="search-group">
      <TagSearch ontypes={rememberTagTypes} bind:this={tagSearch} bind:value={() => searchInput, value => searchDraft = value} {site} {mode} {connection} disabled={!settingsReady || navigationBusy || clearingPreviews || !siteCapability(site).browsing || !isDesktop()} onsearch={search} />
      <button class="query-bookmark circle-button" class:bookmarked={bookmarkAlreadySaved} data-action="create-saved" aria-label={bookmarkAlreadySaved ? text.tagBookmarked : text.saveCurrentSearch} aria-pressed={bookmarkAlreadySaved} title={searchDraftChanged ? text.bookmarkApplyFirst : bookmarkAlreadySaved ? text.tagBookmarked : text.bookmarkSaveHint} disabled={bookmarksOpen || !isDesktop() || !settingsReady || !savedSearchesConfirmed || savedSearchesBusy || loading || navigationBusy || clearingPreviews || searchDraftChanged || !!error || savedSearches.length >= 20 || bookmarkAlreadySaved} onclick={saveCurrentBookmark}><Icon name="star" /></button>
      <span class="visually-hidden" role="status">{directSaveFeedback && savedNotice && !savedWriteError ? text.bookmarkSaved : ''}</span>
    </div>
    <div class="header-actions">
    <button class="circle-button" class:has-indicator={activeDownloads} aria-label={text.downloads} title={supportsDesktopAction('get_download_tasks') ? activeDownloads ? text.downloadsActiveHint : text.downloads : text.desktopActionPending} data-action="downloads" disabled={!isDesktop() || !supportsDesktopAction('get_download_tasks')} onclick={() => { downloadsOpen = true; }}><Icon name="download" /></button>
    <button class="circle-button account-button" class:connected={!!accountUsers[site]} data-account-connected={accountUsers[site] ? 'true' : undefined} aria-label={text.accountMenu} title={accountUsers[site] ? `${text.accountReadConnected}：${accountUsers[site]}` : text.accountMenu} data-action="account-collections" disabled={!isDesktop()} onclick={() => { accountReadOpen = true; }}><Icon name="account" /></button>
    <button class="circle-button" data-action="settings" aria-label={text.settings} title={text.settings} onclick={openSettings}><Icon name="settings" /></button>
    <button class="circle-button" aria-label={text.help} onclick={openHelp} title={text.help}><Icon name="help" /></button>
    </div>
  </div>
{/snippet}

{#if customTitlebar}
  <header class="app-titlebar">
    <div class="app-titlebar-content">
      <div class="titlebar-brand" title={windowTitle}><img src={brandTile} alt="" draggable="false" /><span>{windowTitle}</span></div>
      {#if !initializationError && !startupRecovery}{@render browsingTools()}{/if}
    </div>
  </header>
{/if}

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
{#if !customTitlebar}
<header class="app-header">
  <div class="brand"><img src={brandTile} alt="" class="brand-icon" /><h1>animewallpapers</h1></div>
  {@render browsingTools()}
</header>
{/if}
<main inert={selectedIndex !== null}>
  <section class="browse-heading" aria-label="发现入口">
    <div class="home-entries">
    <div class="site-switch" role="group" aria-label={text.site}>
      {#each ['yandere', 'konachan'] as value}
        <button data-setting="site" data-site={value} aria-pressed={site === value} disabled={!settingsReady || navigationBusy || clearingPreviews || !siteCapability(value as Site).browsing} onclick={() => { if (site !== value) { site = value as Site; siteChanged(); } }}>{value === 'yandere' ? 'Yande.re' : 'Konachan'}</button>
      {/each}
    </div>


      <div class="discovery-entries">{#if siteCapability(site).browsing}
        <button class="home-entry" class:active={!bookmarksOpen && browsingMode === 'popular'} aria-pressed={!bookmarksOpen && browsingMode === 'popular'} data-action="popular" disabled={!siteCapability(site).query.ranking || !isDesktop() || !settingsReady || clearingPreviews || navigationBusy} onclick={() => openDiscovery('popular')}><Icon name="popular" size={18} />{text.popular}</button>
        <button class="home-entry" class:active={!bookmarksOpen && browsingMode === 'latest'} aria-pressed={!bookmarksOpen && browsingMode === 'latest'} data-action="latest" disabled={!settingsReady || clearingPreviews || navigationBusy} onclick={() => openDiscovery('latest')}><Icon name="latest" size={18} />{text.newest}</button>
        <button class="home-entry" class:active={!bookmarksOpen && browsingMode === 'random'} aria-pressed={!bookmarksOpen && browsingMode === 'random'} data-action="random" disabled={!siteCapability(site).query.random || !isDesktop() || !settingsReady || clearingPreviews || navigationBusy} onclick={() => openDiscovery('random')}><Icon name="shuffle" size={18} />{text.random}</button>
      {:else}
        {#each profile.entries as entry}<span title={text.discoveryPending}><button class="home-entry" disabled>{entry}</button></span>{/each}
      {/if}
      </div><div class="collection-entries"><button class="home-entry" class:active={bookmarksOpen} aria-pressed={bookmarksOpen} data-action="saved-tags" disabled={!isDesktop() || !settingsReady || loading || navigationBusy || clearingPreviews} onclick={openBookmarks}><Icon name="bookmark" size={18} />{text.savedSearches}</button>
      <button class="home-entry" bind:this={libraryButton} popovertarget="library-popup" data-action="library-menu"><Icon name="library" size={18} />{text.localLibrary}</button></div>
    </div>
    <div class="browse-actions">
    {#if !bookmarksOpen}
    <div class="browse-refinements">
    <label>{text.contentRating}<select data-setting="rating" bind:value={rating} disabled={!settingsReady || savingRating || clearingPreviews || navigationBusy} onchange={ratingChanged}>{#each ratingOptions as value}<option value={value}>{text[value]}</option>{/each}</select></label>
    {#if popular}
      <label>{text.popularPeriod}<select data-setting="popular-period" bind:value={popularPeriod} onchange={selectPeriodKind} disabled={clearingPreviews || navigationBusy}>
        {#if discovery.kind === 'recent'}<option value="recent" disabled>{text.popularRecent}</option>{/if}<option value="day">{text.popularDay}</option><option value="week">{text.popularWeek}</option><option value="month">{text.popularMonth}</option><option value="year">{text.popularYear}</option>
      </select></label>
    {/if}
    <button bind:this={filterButton} popovertarget="browse-filters" data-action="open-filters"><Icon name="filter" size={18} />{text.advancedFilters}{appliedFilters.length ? ` · ${appliedFilters.length}` : ''}{searchDraftChanged ? ' *' : ''}</button>
    </div>
    {/if}
    </div>
  </section>
  {#if navigationError}<p class="error" role="alert">{navigationError}</p>{/if}
  {#if searchError}<p role="alert" class="error search-error">{searchError}</p>{/if}
  {#if !bookmarksOpen && directSaveFeedback && savedWriteError}<p class="error" role="alert">{savedWriteError} {text.savedWriteUnconfirmed}</p><button onclick={readSavedSearches} disabled={savedSearchesBusy}>{text.refresh}</button>{/if}
  {#if bookmarksOpen}
  <section bind:this={bookmarkPanel} class="saved-tags-page" class:managing={bookmarkManaging} aria-label={text.savedSearches} tabindex="-1" data-status="saved-tags-page">
    <div class="panel-heading"><h2>{text.savedSearches}</h2>
    <button data-action="manage-saved" aria-pressed={bookmarkManaging} disabled={!isDesktop() || savedSearchesBusy} onclick={() => { bookmarkManaging = !bookmarkManaging; editingBookmark = null; selectedBookmarks = []; if (!bookmarkManaging) savedDrafts = Object.fromEntries(savedSearches.map(item => [item.id, item.name])); }}>{bookmarkManaging ? text.finishBookmarkManagement : text.manageSavedSearches}</button>
    <button data-action="reload-saved" disabled={savedSearchesBusy} onclick={readSavedSearches}>{text.refresh}</button></div>
    <p class="notice">{text.savedTagsHint}</p>
    {#if !visibleBookmarks.length && savedSearchesConfirmed && !savedSearchesBusy}<p class="panel-empty" data-status="saved-tags-empty"><Icon name="bookmark" />{text.savedTagsEmpty}</p>{/if}
    {#if bookmarkManaging}<div class="bookmark-batch">
      <label><input type="checkbox" data-action="select-all-bookmarks" checked={visibleBookmarks.length > 0 && selectedBookmarks.length === visibleBookmarks.length} disabled={!savedSearchesConfirmed || savedSearchesBusy || !visibleBookmarks.length} onchange={event => { selectedBookmarks = event.currentTarget.checked ? visibleBookmarks.map(entry => String(entry.item.id)) : []; }} />{text.selectAllBookmarks}</label>
      <button class="danger-button" data-action="delete-selected-bookmarks" disabled={!savedSearchesConfirmed || savedSearchesBusy || !selectedBookmarkIds.length} onclick={() => changeSaved({kind:'deleteMany',ids:selectedBookmarkIds})}>{text.deleteSelectedBookmarks} · {selectedBookmarks.length}</button>
    </div>{/if}
    <div class="saved-shortcuts" role="group" aria-label={text.savedSearches}>
      {#each visibleBookmarks as entry, index (entry.item.id)}
        {@const item = entry.item}
        {@const kind = isTagBookmark(item.spec) ? knownTagTypes[item.spec.tags?.[0] ?? ''] ?? 'unknown' : 'unknown'}
        <div class="saved-tag-card" class:managing={bookmarkManaging} class:selected={selectedBookmarks.includes(String(item.id))} data-saved-id={item.id} tabindex="-1">
          {#if bookmarkManaging}<input class="bookmark-select" type="checkbox" aria-label={`${text.selectBookmark}：${entry.label}`} checked={selectedBookmarks.includes(String(item.id))} disabled={!savedSearchesConfirmed || savedSearchesBusy} onchange={() => toggleBookmark(item.id)} />{/if}
          <button class="saved-tag viewer-tag-tile tag-colored" data-tag-type={kind} data-action="apply-saved" data-saved-search={item.id} title={isTagBookmark(item.spec) ? item.spec.tags?.[0] : item.name} disabled={!savedSearchesConfirmed || !settingsReady || clearingPreviews || savedSearchesBusy || navigationBusy} onclick={() => bookmarkManaging ? toggleBookmark(item.id) : applySaved(item)}>
            <span class="viewer-tag-name">{entry.isHome ? '⌂ ' : ''}{entry.label.replaceAll('_', ' ')}</span><span class="viewer-tag-kind">{isTagBookmark(item.spec) ? tagKindLabel(kind) : `${text.legacyBookmark} · ${siteProfiles[item.spec.site].name}`}</span>
          </button>
          {#if bookmarkManaging}<div class="bookmark-icons">
            <button data-action="edit-saved" aria-label={`${text.editBookmark}：${entry.label}`} title={text.editBookmark} disabled={savedSearchesBusy} onclick={() => editBookmark(item)}><Icon name="edit" size={15} /></button>
            <button class="danger-button" data-action="delete-saved" aria-label={`${text.deleteSavedSearch}：${entry.label}`} title={text.deleteSavedSearch} disabled={!savedSearchesConfirmed || savedSearchesBusy} onclick={() => changeSaved({kind:'deleteMany',ids:entry.ids})}><Icon name="trash" size={15} /></button>
          </div>{/if}
        </div>
        {#if bookmarkManaging && editingBookmark === item.id}<form class="bookmark-editor" use:guardFormComposition onsubmit={async event => { event.preventDefault(); await changeSaved({kind:'rename',id:item.id,name:savedDrafts[item.id]}); if (!savedWriteError) editingBookmark = null; }}>
          <label>{text.searchName}<input data-setting="saved-rename-name" bind:value={savedDrafts[item.id]} maxlength="60" disabled={savedSearchesBusy} /></label>
          <button type="submit" data-action="rename-saved" disabled={!savedSearchesConfirmed || savedSearchesBusy}>{text.saveSettings}</button>
          <button type="button" disabled={savedSearchesBusy} onclick={() => { savedDrafts[item.id] = item.name; editingBookmark = null; }}>{text.cancel}</button>
          <button type="button" data-action="home-saved" disabled={!savedSearchesConfirmed || savedSearchesBusy} onclick={() => changeSaved({kind:'setHome',id:entry.isHome ? null : item.id})}>{entry.isHome ? text.cancelHomeSearch : text.setHomeSearch}</button>
          <button type="button" data-action="move-saved-up" disabled={!savedSearchesConfirmed || savedSearchesBusy || index === 0} onclick={() => changeSaved({kind:'reorder',ids:bookmarkOrder(savedSearches,item.id,'up')})}>{text.moveUp}</button>
          <button type="button" data-action="move-saved-down" disabled={!savedSearchesConfirmed || savedSearchesBusy || index === visibleBookmarks.length - 1} onclick={() => changeSaved({kind:'reorder',ids:bookmarkOrder(savedSearches,item.id,'down')})}>{text.moveDown}</button>
          {#if savedDrafts[item.id] !== item.name}<button type="button" data-action="restore-saved-name" disabled={savedSearchesBusy} onclick={event => restoreSavedName(item, event.currentTarget.closest('form')?.querySelector('input'))}>{text.restoreSavedName}</button>{/if}
        </form>{/if}
      {/each}
    </div>
  <div tabindex="-1" data-status="saved-feedback">
  {#if savedNotice}<span class="visually-hidden" role="status" data-status="saved-result">{savedNotice}</span>{/if}
  {#if savedSearchesError || savedWriteError}<p role="alert" class="error" data-status="saved-error">{savedSearchesError || savedWriteError}</p>{#if savedSearchesReady && !savedSearchesConfirmed}<p class="notice" data-status="saved-stale">{text.savedStateStale}</p>{/if}{/if}
  {#if savedWriteError}<p class="notice" role="status" data-status="saved-write-error">{text.savedWriteUnconfirmed}</p>{/if}
  {#if !savedSearchesBusy && !savedSearchesConfirmed}<p class="notice" data-status="saved-unknown">{text.savedReadRequired}</p>{/if}
  {#if savedSearchesBusy}<p role="status" data-status="saved-loading"><StatusTone label={savedSearchesReading ? text.loading : text.saving} /></p>{/if}
  </div>
  {#if savedDirtyCount}<p class="notice" role="status" data-status="saved-drafts">{savedDirtyCount} · {text.savedDraftHint}</p>{/if}
  </section>
  {/if}
  <div bind:this={libraryPanel} id="library-popup" popover="auto" class="library-popup" role="group" aria-label={text.localLibrary} onbeforetoggle={positionLibrary}>
    <button data-action="local-favorites" onclick={() => { libraryPanel?.hidePopover(); favoritesOpen = true; }} disabled={!isDesktop()}><Icon name="star" size={17} />{text.localFavorite}</button>
    <button data-action="search-history" onclick={() => { libraryPanel?.hidePopover(); historyOpen = true; }} disabled={!isDesktop() || !settingsReady || clearingPreviews}><Icon name="search" size={17} />{text.searchHistory}</button>
    <button data-action="view-history" onclick={() => { libraryPanel?.hidePopover(); viewHistoryOpen = true; }} disabled={!isDesktop() || !settingsReady || clearingPreviews}><Icon name="history" size={17} />{text.viewHistory}</button>
  </div>
  <div bind:this={filterPanel} id="browse-filters" popover="auto" class="browse-filter-popover" aria-label={text.advancedFilters} onbeforetoggle={positionFilters}>
    <div class="panel-heading"><strong>{text.advancedFilters}</strong><button class="circle-button" popovertarget="browse-filters" popovertargetaction="hide" aria-label={text.closeFilters}><Icon name="close" /></button></div>
    <div class="filter-controls">

    {#if !popular}
    <label>{text.sortBy}<select data-setting="sort" bind:value={sort} disabled={!settingsReady || clearingPreviews || navigationBusy || popular || !siteCapability(site).browsing} onchange={sortChanged}><option value="latest">{text.postOrder}</option><option value="score" disabled={!siteCapability(site).query.score}>{text.score}</option><option value="area" disabled={!siteCapability(site).query.geometry}>{text.pixelArea}</option><option value="ratio" disabled={!siteCapability(site).query.geometry}>{text.aspectRatioOrder}</option><option value="random" disabled={!siteCapability(site).query.random}>{text.random}</option></select></label>
    {#if sort !== 'random'}<label>{text.sortDirection}<select data-setting="direction" bind:value={direction} disabled={!settingsReady || clearingPreviews || navigationBusy || popular || !siteCapability(site).browsing} onchange={() => { if (navigationBusy || clearingPreviews || !settingsReady) return; searchDraft = null; void load(true); }}><option value="desc">{orderLabel({sort, direction:'desc'})}</option><option value="asc" disabled={!siteCapability(site).query.ascending || (sort === 'ratio' && !siteCapability(site).query.ratioAscending)}>{orderLabel({sort, direction:'asc'})}</option></select></label>{/if}
    {/if}
    </div>

    {#if popular}<p class="notice">{text.popularFilterHint}</p>{/if}
  <section class="advanced-filters" data-action="advanced-filters">
  <form use:guardFormComposition class="toolbar score-filter" aria-label={text.dimensionFilter} onsubmit={search}>
    <label title={text.optionalFilters}>{text.addFilter}<select value="" onchange={event => { const kind = filterKinds.find(item => item === event.currentTarget.value); if (kind) showFilter(kind, true); event.currentTarget.value = ""; }}><option value="">{text.addFilter}</option>{#each filterKinds.filter(kind => !filters.includes(kind)) as kind}<option value={kind} disabled={kind === 'date' ? !siteCapability(site).query.dates : kind === 'score' ? !siteCapability(site).query.score : !siteCapability(site).query.geometry}>{filterLabels[kind]}</option>{/each}</select></label>
{#if filters.includes("width")}<fieldset class="filter-condition"><legend>{filterLabels.width}</legend>    <label>{text.widthMinimum}<input data-setting="width-min" inputmode="numeric" maxlength="6" bind:value={widthMin} placeholder={text.unlimited} disabled={!isDesktop() || !settingsReady || clearingPreviews || !siteCapability(site).browsing} /></label>
    <label>{text.widthMaximum}<input data-setting="width-max" inputmode="numeric" maxlength="6" bind:value={widthMax} placeholder={text.unlimited} disabled={!isDesktop() || !settingsReady || clearingPreviews || !siteCapability(site).browsing} /></label>
<button type="button" onclick={() => removeFilter("width")} aria-label={`${text.removeFilter}：${filterLabels.width}`}>{text.removeFilter}</button></fieldset>{/if}
{#if filters.includes("height")}<fieldset class="filter-condition"><legend>{filterLabels.height}</legend>    <label>{text.heightMinimum}<input data-setting="height-min" inputmode="numeric" maxlength="6" bind:value={heightMin} placeholder={text.unlimited} disabled={!isDesktop() || !settingsReady || clearingPreviews || !siteCapability(site).browsing} /></label>
    <label>{text.heightMaximum}<input data-setting="height-max" inputmode="numeric" maxlength="6" bind:value={heightMax} placeholder={text.unlimited} disabled={!isDesktop() || !settingsReady || clearingPreviews || !siteCapability(site).browsing} /></label>
<button type="button" onclick={() => removeFilter("height")} aria-label={`${text.removeFilter}：${filterLabels.height}`}>{text.removeFilter}</button></fieldset>{/if}
{#if filters.includes("aspect")}<fieldset class="filter-condition aspect-condition"><legend>{filterLabels.aspect}</legend>    <label>{text.orientation}<select data-setting="orientation" value={aspectMin === '1.001' && !aspectMax ? 'landscape' : aspectMax === '0.999' && !aspectMin ? 'portrait' : aspectMin === '1' && aspectMax === '1' ? 'square' : 'all'} onchange={event => selectShape(event.currentTarget.value)} disabled={!isDesktop() || !settingsReady || clearingPreviews || !siteCapability(site).browsing}><option value="all">{text.allShapes}</option><option value="landscape">{text.landscape}</option><option value="portrait">{text.portrait}</option><option value="square">{text.square}</option></select></label>
    <label>{text.aspectMinimum}<input data-setting="aspect-min" inputmode="decimal" maxlength="7" bind:value={aspectMin} placeholder={text.unlimited} disabled={!isDesktop() || !settingsReady || clearingPreviews || !siteCapability(site).browsing} /></label>
    <label>{text.aspectMaximum}<input data-setting="aspect-max" inputmode="decimal" maxlength="7" bind:value={aspectMax} placeholder={text.unlimited} disabled={!isDesktop() || !settingsReady || clearingPreviews || !siteCapability(site).browsing} /></label>
<button type="button" onclick={() => removeFilter("aspect")} aria-label={`${text.removeFilter}：${filterLabels.aspect}`}>{text.removeFilter}</button></fieldset>{/if}
{#if filters.includes("date")}<fieldset class="filter-condition"><legend>{filterLabels.date}</legend>    <label>{text.dateFrom}<input data-setting="date-min" type="date" min="1970-01-01" max="9999-12-31" bind:value={dateMin} disabled={!isDesktop() || !settingsReady || clearingPreviews || !siteCapability(site).browsing} /></label>
    <label>{text.dateTo}<input data-setting="date-max" type="date" min="1970-01-01" max="9999-12-31" bind:value={dateMax} disabled={!isDesktop() || !settingsReady || clearingPreviews || !siteCapability(site).browsing} /></label>
<button type="button" onclick={() => removeFilter("date")} aria-label={`${text.removeFilter}：${filterLabels.date}`}>{text.removeFilter}</button></fieldset>{/if}
    {#if filters.includes("score")}<fieldset class="filter-condition"><legend>{text.filterScore}</legend><label>{text.scoreMinimum}<input data-setting="score-min" inputmode="numeric" bind:value={scoreMin} placeholder={text.unlimited} disabled={!isDesktop() || !settingsReady || clearingPreviews || !siteCapability(site).browsing} /></label><label>{text.scoreMaximum}<input data-setting="score-max" inputmode="numeric" bind:value={scoreMax} placeholder={text.unlimited} disabled={!isDesktop() || !settingsReady || clearingPreviews || !siteCapability(site).browsing} /></label><button type="button" onclick={() => removeFilter("score")} aria-label={`${text.removeFilter}：${filterLabels.score}`}>{text.removeFilter}</button></fieldset>{/if}
    {#if searchError}<p role="alert" class="error">{searchError}</p>{/if}
    <button type="submit" class="primary-button" data-action="apply-dimensions" disabled={!isDesktop() || !settingsReady || clearingPreviews || navigationBusy || !siteCapability(site).browsing}>{text.applyFilter}</button>
  </form>
  </section>
  {#if appliedFilters.length || searchDraftChanged || searchError}
    <section class="search-summary" aria-label={text.searchSummary} data-status="search-summary">
      {#if searchDraftChanged}<p class="notice" role="status" data-status="search-draft">{text.searchDraftHint}</p>{/if}
      <div class="actions">
        <button data-action="restore-search-draft" disabled={!searchDraftChanged && !searchError || !settingsReady || clearingPreviews} onclick={restoreSearchDraft}>{text.restoreSearchDraft}</button>
        <button data-action="clear-search-filters" disabled={!settingsReady || clearingPreviews || navigationBusy || popular || !siteCapability(site).browsing} onclick={clearSearchFilters}>{text.clearSearchFilters}</button>
      </div>
    </section>
  {/if}
  </div>
  {#if !bookmarksOpen}
  {#if popular}

    {#if isElectron() && legacyPopular}
    <section class="notice" data-status="legacy-query-recovery" aria-label={text.legacyQueryTitle}>
      <p>{text.legacyQueryHint}</p>
      <p>{discoveryLabel({discovery})}</p>
      <button data-action="open-legacy-ranking-alternative" disabled={loading || navigationBusy || clearingPreviews || !settingsReady} onclick={openLegacyAlternative}>{text.legacyQueryAlternative}</button>
    </section>
    {:else}
    <nav class="period-tabs" data-period={popularPeriod === 'recent' ? 'day' : popularPeriod} aria-label={text.popularPeriod}>
      <button disabled={periodOffset === 0 || clearingPreviews || navigationBusy} onclick={() => { periodOffset = Math.max(0, periodOffset - 8); }}>{text.newerPeriods}</button>
      {#each periods as period}
        <button class="period-tab" class:active={activePeriodValue === period.value} aria-pressed={activePeriodValue === period.value} disabled={clearingPreviews || navigationBusy} onclick={() => selectPeriod(period.value)}>{period.label}</button>
      {/each}
      <button disabled={periods.length < 8 || periods.at(-1)?.value === '1970-01-01' || clearingPreviews || navigationBusy} onclick={() => { periodOffset += 8; }}>{text.olderPeriods}</button>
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
  {#if error}
    <div class="list-error-row">
      <p role="alert" class="error" data-status="list-error" tabindex="-1">{error}</p>
      {#if site === 'konachan' && isElectron() && supportsDesktopAction('prepare_site_api')}
        <KonachanAccess compact disabled={loading || clearingPreviews || navigationBusy} onready={() => { void resumeVerifiedSite(); }} />
      {/if}
    </div>
  {/if}
  {#if querySaveError}<p role="alert" class="error">{querySaveError}</p>{/if}
  {#if settingsError}<p role="alert" class="error" data-status="rating-save-error">{settingsError}</p><button data-action="retry-save-rating" disabled={savingRating} onclick={() => { void saveRating(); }}>{text.settingsRetrySave}</button>{/if}
  {#if settingsNotice}<p role="status" class="notice" data-status="rating-save-readback"><StatusTone showLabel kind="info" label={settingsNotice} /></p>{/if}
  {#if cacheError}<p role="alert" class="error">{cacheError}</p>{/if}
  {#if listStopped}<p class="notice" role="status" data-status="list-stopped" tabindex="-1"><StatusTone kind="paused" label={text.listStopped} /></p>{/if}
  {#if loginNotice}<p class="notice" role="status"><StatusTone showLabel kind="info" label={loginNotice} /></p>{/if}
  {#if uploader}<section class="uploader-profile" aria-label={text.uploaderProfile}><h2 title={text.uploaderProfileLimited}>{uploader}</h2><p>{text.uploader}{uploaderProfile ? ` · ID ${uploaderProfile.id}` : ''}</p>{#if isElectron()}<p class="notice">{text.uploaderWebpagePending}</p>{/if}{#if uploaderError}<p class="error" role="alert">{uploaderError}</p><button onclick={readUploader}>{text.retry}</button>{/if}<h3>{text.uploaderPosts}</h3></section>{/if}
  {#if !loading && !error && !listStopped && received === 0 && !posts.length && pageWindow.length}
    <p class="panel-empty gallery-empty" data-status="empty-list" tabindex="-1"><Icon name="search" size={26} />{sort === 'random' ? text.randomEmpty : text.empty}</p>
  {:else}
    <VirtualGrid bind:this={grid} {posts} {loading} appending={pendingListAppend} resetKey={gridRevision} onnearend={loadNext} onnearstart={loadPrevious} onposition={gridPosition} showInfo={display.showInfo} density={display.density} onselect={(post) => { viewerOrigin = document.activeElement; selectedIndex = posts.indexOf(post); }} onpreviewready={gridPreviewReady} />
  {/if}
  {#if !loading && !error && duplicates > 0}<p class="notice" role="status" data-status="duplicates" tabindex="-1">{text.duplicates}：{duplicates} {text.count}{posts.length === 0 ? ` · ${text.duplicatePage}${canNext ? text.duplicateNext : ''}` : ''}</p>{/if}
  {#if !loading && !error && !listStopped && received === 0 && posts.length}<p class="notice" data-status="empty-list" tabindex="-1">{sort === 'random' ? text.randomEmpty : text.empty}</p>{/if}
  {#if legacyPopular && !loading && !error && !listStopped}<p class="notice" data-status="popular-end">{text.popularEnd}</p>{/if}
  {#if !loading && !error && mode === 'live' && page === MAX_PAGE}<p class="notice">{text.pageLimit}</p>{/if}
  <footer><span>第 {visiblePage} 页 · {pageWindow.length > 1 ? `${pageWindow[0].page}–${pageWindow[pageWindow.length - 1].page} 页 · ` : ''}{posts.length} {text.count}</span>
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
  {/if}
</main>

<dialog bind:this={settingsDialog} class="settings-panel" aria-labelledby="settings-title">
  <div class="panel-heading"><h2 id="settings-title"><Icon name="settings" />{text.settings}</h2><button class="circle-button" aria-label={text.close} onclick={() => settingsDialog?.close()}><Icon name="close" /></button></div>
  <div class="settings-body"><div class="settings-column"><section class="settings-card">
  <h3 title={text.settingsHint}><Icon name="palette" />{text.displaySettings}</h3>

  <div class="settings-choice"><span>{text.theme}</span><div class="settings-segments" role="group" aria-label={text.theme}>
    {#each themes as [value, label]}
      <button data-setting="theme" data-value={value} aria-pressed={display.theme === value} disabled={!settingsReady || !isDesktop()} onclick={() => selectDisplay('theme', value)}>
        <span class="theme-swatch" aria-hidden="true"></span>{label}
      </button>
    {/each}
  </div></div>
  <div class="settings-choice"><span>{text.density}</span><div class="settings-segments" role="group" aria-label={text.density}>
    {#each densities as [value, label]}
      <button data-setting="density" data-value={value} aria-pressed={display.density === value} disabled={!settingsReady || !isDesktop()} onclick={() => selectDisplay('density', value)}>{label}</button>
    {/each}
  </div></div>
  <label class="checkbox-label settings-switch" title={text.displayPreference}><input data-setting="show-info" type="checkbox" role="switch" bind:checked={display.showInfo} disabled={!settingsReady || !isDesktop()} onchange={displayChanged} />{text.showInfo}</label>
  <label class="checkbox-label settings-switch"><input data-setting="glass" type="checkbox" role="switch" aria-describedby="glass-hint" bind:checked={display.glass} disabled={!settingsReady || !isDesktop()} onchange={displayChanged} />{text.glassEffects}</label>
  <p id="glass-hint" class="notice">{text.glassEffectsHint}</p>
  {#if displayError}<p role="alert" class="error" data-status="display-save-error">{displayError}</p><button data-action="retry-save-display" disabled={savingDisplay} onclick={() => { void displayChanged(); }}>{text.settingsRetrySave}</button>{/if}
  {#if displayNotice}<p role="status" class="notice" data-status="display-save-readback"><StatusTone showLabel kind="info" label={displayNotice} /></p>{/if}
  </section><section class="settings-card">
  <h3><Icon name="library" />{text.imageCache}</h3>
  <form use:guardFormComposition class="cache-limit-form" title={text.imageCacheHint} onsubmit={saveCacheLimit}>
    <label>{text.cacheLimit}<input data-setting="cache-limit" type="number" min="1" max="100" step="1" required bind:value={cacheLimit} disabled={!settingsReady || savingCacheLimit || clearingPreviews || !isDesktop()} /></label>
    <button data-action="save-cache-limit" disabled={!settingsReady || savingCacheLimit || clearingPreviews || !isDesktop()}><BusyLabel label={text.saveSettings} busy={savingCacheLimit} message={text.saving} /></button>
  </form>
  {#if isElectron() && supportsDesktopAction('get_preview_cache_status')}
    <div class="cache-status-row"><p class="notice" role="status" data-status="preview-cache-persistence"><StatusTone showLabel kind={cacheStatusBusy ? 'busy' : cachePersistent === true ? 'success' : cachePersistent === false ? 'info' : 'warning'} label={cacheStatusBusy ? text.cacheChecking : cachePersistent === true ? text.cachePersistent : cachePersistent === false ? text.cacheMemoryOnly : text.cacheStatusUnknown} /></p>
    <button data-action="refresh-cache-status" onclick={() => { void readCacheStatus(); }} disabled={cacheStatusBusy || clearingPreviews || savingCacheLimit}>{text.refresh}</button></div>
  {/if}
  {#if cacheLimitError}<p class="error" role="alert">{cacheLimitError}</p>{/if}
  {#if cacheLimitNotice}<p class="notice" role="status"><StatusTone showLabel kind="info" label={cacheLimitNotice} /></p>{/if}
  <button title={clearingPreviews ? text.clearingPreviews : text.themeHint} data-action="clear-previews" onclick={clearPreviews} disabled={loading || navigationBusy || !settingsReady || clearingPreviews || savingCacheLimit || !isDesktop()}><BusyLabel label={text.clearPreviews} busy={clearingPreviews} message={text.clearingPreviews} /></button>
  <p class="notice">{text.themeHint}</p>
  <p class="notice" data-status="retention-policy">{text.retentionPolicy}</p>
  <p class="notice">{text.imageCacheHint}</p>
  {#if cacheError}<p class="error">{cacheError}</p>{/if}
  </section>
  </div><div class="settings-column"><section class="settings-card">
  <h3><Icon name="download" />{text.downloadSettings}</h3>
  <button disabled={!isDesktop() || !supportsDesktopAction('get_download_tasks')} onclick={() => { settingsDialog?.close(); downloadsOpen = true; }}>{text.downloadDirectory} · {text.downloads}<Icon name="forward" size={16} /></button>
  </section>
  <section class="settings-card">
  <h3><Icon name="account" />{text.accountMenu}</h3>
  <p class="notice">{text.settingsAccountHint}</p>
  <div class="settings-actions">{#each ['yandere', 'konachan'] as accountSite}<button disabled={!isDesktop()} onclick={() => { settingsDialog?.close(); accountLoginSite = accountSite === 'yandere' ? 'yandere' : 'konachan'; accountReadOpen = true; }}>{accountSite === 'yandere' ? 'Yande.re' : 'Konachan'}</button>{/each}</div>
  </section>
  <section class="settings-card">
  <h3><Icon name="library" />{text.dataBackup}</h3>
  <p class="notice">{text.settingsBackupHint}</p>
  <button data-action="database-snapshots" title={supportsDesktopAction('get_database_snapshots') ? text.snapshots : text.desktopActionPending} disabled={!isDesktop() || !supportsDesktopAction('get_database_snapshots')} onclick={()=>{settingsDialog?.close();snapshotsOpen=true;}}>{text.snapshots}</button>
  </section></div></div>
  <footer class="settings-footer"><span>{text.displayPreference}</span><button onclick={() => settingsDialog?.close()}>{text.close}</button></footer>
</dialog>
<dialog bind:this={helpDialog} class="help-panel" aria-labelledby="help-title">
  <div class="panel-heading"><h2 id="help-title">{text.help}</h2><button class="circle-button" aria-label={text.close} onclick={() => helpDialog?.close()}><Icon name="close" /></button></div>
  <p class="about-version" data-app-version={appInfo.version}><strong>{appInfo.name}</strong> · {appInfo.version}</p>
  <h3>{text.helpSearchTitle}</h3><p>{text.helpSearchBody}</p>
  <h3>{text.helpTagsTitle}</h3><p>{text.helpTagsBody}</p>
  <h3>{text.helpBrowsing}</h3><p>{text.helpBody}</p>
  <details class="help-section"><summary>{text.helpKeyboard}</summary><p>{text.gridKeyboardHint}</p><p>{text.helpViewerKeys}</p></details>
  <h3>{text.helpLocalTitle}</h3><p>{text.helpLocalBody}</p>
  <h3>{text.accountMenu}</h3><p>{text.helpAccountBody}</p>
  <details class="help-section"><summary>{text.helpAvailableScope}</summary><p class="notice">{text.desktopHelpLimit}</p></details>
  <details class="help-section" data-help="privacy"><summary>{text.privacyTitle}</summary><p>{text.privacyLocal}</p><p>{text.privacyNetwork}</p><p>{text.desktopPrivacyAccount}</p><p class="notice">{text.privacySharing}</p></details>
  <details class="help-section" data-help="recovery"><summary>{text.upgradeRecoveryTitle}</summary><p>{text.upgradeBackup}</p><p>{text.upgradeRestore}</p><p class="notice">{text.upgradeExternalFiles}</p></details>
  {#if buildIdentityBusy}<p class="notice" role="status" data-status="build-identity-loading"><StatusTone label={text.buildIdentityLoading} /></p>{/if}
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

</dialog>
{#if selectedIndex !== null && posts[selectedIndex]}<ImageViewer {posts} {pageWindow} connection={activeConnection} initialIndex={selectedIndex} canSearch={siteCapability(site).query.maxTags > 0} onsearch={(tag) => { selectedIndex = null; ++viewerRevision; viewerOrigin = null; if (loadedView) loadedView.selectedIndex = null; applyImageTag(site, tag); }} onuploader={(targetSite, name) => { selectedIndex = null; ++viewerRevision; viewerOrigin = null; if (loadedView) loadedView.selectedIndex = null; openUploader(targetSite, name); }} onindexchange={syncViewerIndex} onprefetchpage={prefetchViewerPages} onboundary={viewerBoundary} ondownloadqueued={() => { activeDownloads = true; }} hasNextPage={forwardAvailable && (pageWindow.at(-1)?.page ?? page) < MAX_PAGE} hasPreviousPage={(pageWindow[0]?.page ?? 1) > 1} onclose={finishGridViewer} />{/if}
{#if accountReadOpen}<AccountLogin initialSite={accountLoginSite ?? site} onclose={(visitedKonachan) => { const closedSite = accountLoginSite ?? site; accountLoginSite = null; accountReadOpen = false; void syncAccountBadge('yandere'); if (visitedKonachan || closedSite === 'konachan' || site === 'konachan' || konachanAccountChecked) void syncAccountBadge('konachan'); if (site === 'konachan' && error && !bookmarksOpen) void load(true); void accountSession.notice(closedSite).then(value => { if (!disposed && site === closedSite) loginNotice = value; }).catch(() => {}); }} />{/if}
{#if downloadsOpen}<Downloads {mode} {connection} onactivitychange={active => { activeDownloads = active; }} onclose={() => { downloadsOpen = false; }} />{/if}
{#if snapshotsOpen}<DatabaseSnapshots onclose={()=>{snapshotsOpen=false;}} />{/if}
{#if favoritesOpen}<LocalFavorites initialSite={site} {rating} {mode} {connection} onsearch={applyImageTag} onuploader={openUploader} ondownloadqueued={() => { activeDownloads = true; }} onclose={() => { favoritesOpen = false; }} />{/if}
{#if historyOpen}<SearchHistory onclose={() => { historyOpen = false; }} onapply={applySearch} />{/if}
{#if viewHistoryOpen}<ViewHistory initialSite={site} {rating} {mode} {connection} onsearch={applyImageTag} onuploader={openUploader} ondownloadqueued={() => { activeDownloads = true; }} onclose={() => { viewHistoryOpen = false; }} />{/if}
{/if}

<style>
  .app-header { position: relative; z-index: 2; }
  .library-popup { width: min(232px, calc(100vw - 32px)); padding: 10px; }
  .library-popup:popover-open { display: grid; gap: 7px; }
  .library-popup > button {
    justify-content: flex-start; gap: 10px; padding: 8px 10px; min-height: 36px; text-align: start;
    border: 1px solid transparent; background: var(--surface); color: var(--ink);
  }
  .library-popup > button:not(:disabled):hover { background: var(--hover); }
  .library-popup > button:not(:disabled):active { background: var(--selected); }
  .library-popup :global(.ui-icon) { color: var(--accent); }
  main:has(#library-popup:popover-open) [popovertarget="library-popup"],
  main:has(#browse-filters:popover-open) [popovertarget="browse-filters"]:not([popovertargetaction]) {
    background: var(--selected); color: var(--accent); --control-shadow: var(--inset);
  }
  main:has(#browse-filters:popover-open) > .search-error { display: none; }
  .gallery-empty { flex: 1; display: grid; place-content: center; justify-items: center; gap: 12px; text-align: center; }
  .settings-card { container-type: inline-size; }
  [data-setting="theme"] { display: inline-flex; align-items: center; justify-content: center; gap: 6px; }
  .theme-swatch {
    width: 14px; height: 14px; flex: none; border: 1px solid var(--muted); border-radius: 50%;
    background-color: #eaf3f9;
  }
  [data-value="system"] .theme-swatch { background-image: linear-gradient(90deg, #eaf3f9 50%, #263547 50%); }
  [data-value="dark"] .theme-swatch { background-color: #263547; }
  @container (max-width: 400px) { .theme-swatch { display: none; } }
  @container (max-width: 310px) { .settings-choice { grid-template-columns: 1fr; } }
  @media (forced-colors: active) {
    .theme-swatch { display: none; }
    main:has(#library-popup:popover-open) [popovertarget="library-popup"],
    main:has(#browse-filters:popover-open) [popovertarget="browse-filters"]:not([popovertargetaction]) { border-color: Highlight; }
  }
</style>
