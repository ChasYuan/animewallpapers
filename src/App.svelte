<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { invoke, isTauri } from '@tauri-apps/api/core';
  import VirtualGrid from './lib/VirtualGrid.svelte';
  import ImageViewer from './lib/ImageViewer.svelte';
  import { siteProfiles } from './lib/site-profiles';
  import type { ConnectionPath, ConnectionPreference, DisplayPreferences, Mode, Page, Post, Rating, SearchSpec, Settings, Site } from './lib/contracts';
  import { text } from './lib/text';
  import { parseTagSearch, formatTagSearch, type TagQuery } from './lib/search';

  let site = $state<Site>('yandere');
  let rating = $state<Rating>('all');
  let mode = $state<Mode>('offline');
  let connection = $state<ConnectionPreference>('auto');
  let activeConnection = $state<ConnectionPath | null>(null);
  let fallbackReason = $state<string | null>(null);
  let hasNext = $state<boolean | null>(null);
  let page = $state(1);
  let posts = $state<Post[]>([]);
  let loading = $state(false);
  let error = $state('');
  let settingsReady = $state(false);
  let savingRating = $state(false);
  let settingsError = $state('');
  let clearingPreviews = $state(false);
  let cacheError = $state('');
  let display = $state<DisplayPreferences>({ showInfo: true, theme: 'system', density: 'standard' });
  let savingDisplay = $state(false);
  let displayError = $state('');
  let selectedIndex = $state<number | null>(null);
  let searchInput = $state('');
  let query = $state<TagQuery>({ tags: [], excludedTags: [] });
  let searchError = $state('');
  let settingsDialog: HTMLDialogElement;
  let helpDialog: HTMLDialogElement;
  const profile = $derived(siteProfiles[site]);
  let disposed = false;
  let generation = Date.now() * 1000;
  const ratingOptions: Rating[] = ['all', 'safe', 'questionable', 'explicit'];

  async function load(reset = false) {
    selectedIndex = null;
    if (reset) { page = 1; activeConnection = null; }
    // 同一查询后续页固定首个成功路径，自动切换时从第一页重新读取。
    const selectedConnection = page > 1 && connection === 'auto' && activeConnection !== null && activeConnection !== 'offline'
      ? activeConnection : connection;
    const current = ++generation;
    posts = [];
    hasNext = null;
    fallbackReason = null;
    error = '';
    if (!isTauri()) { error = text.browserNotice; return; }
    loading = true;
    try {
      const spec: SearchSpec = { site, rating, page, limit: 24, ...query };
      const result = await invoke<Page>('list_posts', {
        spec, mode, generation: current, connection: selectedConnection,
      });
      if (current === generation) {
        posts = result.posts; activeConnection = result.connection;
        fallbackReason = result.fallbackReason; hasNext = result.hasNext;
      }
    } catch (cause) {
      if (current === generation) {
        if (typeof cause === 'object' && cause !== null && 'code' in cause && cause.code === 'restart_query') {
          await load(true); return;
        }
        error = typeof cause === 'object' && cause !== null && 'message' in cause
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
      } catch { if (!disposed) settingsError = text.settingsReadFailed; }
    }
    if (disposed) return;
    settingsReady = true;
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
    try { query = parseTagSearch(searchInput); }
    catch (cause) {
      searchError = cause instanceof Error && cause.message === 'limit' ? text.searchLimit : text.searchInvalid;
      return;
    }
    searchError = '';
    searchInput = formatTagSearch(query);
    void load(true);
  }
  function siteChanged() {
    // 换站点回到其最新列表；不把 yande.re 的已验证搜索能力套给其他站。
    searchInput = ''; query = { tags: [], excludedTags: [] }; searchError = '';
    void load(true);
  }
  $effect(() => { document.documentElement.dataset.theme = display.theme; });
  onMount(() => { void initialize(); });
  onDestroy(() => { disposed = true; ++generation; if (isTauri()) void invoke('cancel_requests').catch(() => {}); });
</script>

<header class="app-header">
  <div class="brand"><h1>{profile.name}</h1><p>{profile.title}</p></div>
  <div class="header-tools">
    <form class="search-placeholder" onsubmit={search}>
      <input data-setting="search" aria-label={text.search} bind:value={searchInput} placeholder={text.searchPlaceholder} maxlength="520" disabled={!settingsReady || clearingPreviews || site !== 'yandere' || !isTauri()} />
      <button type="submit" aria-label={text.search} disabled={!settingsReady || clearingPreviews || site !== 'yandere' || !isTauri()}>⌕</button>
    </form>
    <button class="circle-button" aria-label={text.help} onclick={() => helpDialog.showModal()}>?</button>
    <button class="circle-button" data-action="settings" aria-label={text.settings} onclick={() => settingsDialog.showModal()}>⚙</button>
    <span title={text.accountPending}><button class="circle-button account-button" aria-label={text.accountPending} disabled>♙</button></span>
  </div>
</header>
<main>
  <section class="browse-heading" aria-label="发现入口">
    <div class="home-entries">
      <span class="home-entry active"><span class="entry-arrow" aria-hidden="true">➜</span>{text.newest}</span>
      {#each profile.entries as entry}<span title={text.discoveryPending}><button class="home-entry" disabled>{entry}<small>{text.pending}</small></button></span>{/each}
    </div>
    <span class="badge">{mode === 'offline' ? text.offline : text.live}</span>
  </section>
  <section class="toolbar" aria-label="浏览选项">
    <label>{text.site}<select data-setting="site" bind:value={site} disabled={!settingsReady || clearingPreviews} onchange={siteChanged}><option value="yandere">yande.re</option><option value="konachan">Konachan</option></select></label>
    <label>{text.contentRating}<select data-setting="rating" bind:value={rating} disabled={!settingsReady || savingRating || clearingPreviews} onchange={ratingChanged}>{#each ratingOptions as value}<option value={value}>{text[value]}</option>{/each}</select></label>
    <button onclick={() => load()} disabled={loading || !settingsReady || clearingPreviews}>{loading ? text.loading : text.refresh}</button>
  </section>
  <div class="browse-status"><p class="notice">{mode === 'offline' ? text.offlineNotice : text.liveNotice}</p>
  {#if activeConnection && !loading && !error}<p class="notice connection-status" data-connection={activeConnection}>{text.activeConnection}：{activeConnection === 'offline' ? text.offline : text[activeConnection]}{fallbackReason ? ` · ${text.fallback}` : ''}</p>{/if}</div>
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if searchError}<p role="alert" class="error">{searchError}</p>{/if}
  <p class="notice search-status">{site === 'yandere' ? mode === 'offline' ? text.offlineSearchHint : text.searchHint : text.searchUnavailable}{formatTagSearch(query) ? ` · ${text.currentSearch}：${formatTagSearch(query)}` : ''}</p>
  {#if settingsError}<p role="alert" class="error">{settingsError}</p>{/if}
  {#if cacheError}<p role="alert" class="error">{cacheError}</p>{/if}
  <VirtualGrid {posts} {loading} showInfo={display.showInfo} density={display.density} onselect={(post) => { selectedIndex = posts.indexOf(post); }} />
  {#if !loading && !error && posts.length === 0}<p>{text.empty}</p>{/if}
  <footer><span>第 {page} 页 · {posts.length} {text.count}</span><div><button disabled={loading || clearingPreviews || page === 1} onclick={() => { page--; void load(); }}>{text.previous}</button><button disabled={loading || clearingPreviews || hasNext === false || (posts.length === 0 && hasNext !== true) || mode === 'offline'} onclick={() => { page++; void load(); }}>{text.next}</button></div></footer>
</main>

<dialog bind:this={settingsDialog} class="settings-panel" aria-labelledby="settings-title">
  <div class="panel-heading"><h2 id="settings-title">{text.settings}</h2><button class="circle-button" aria-label={text.close} onclick={() => settingsDialog.close()}>×</button></div>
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
</dialog>
<dialog bind:this={helpDialog} class="help-panel" aria-labelledby="help-title">
  <div class="panel-heading"><h2 id="help-title">{text.help}</h2><button class="circle-button" aria-label={text.close} onclick={() => helpDialog.close()}>×</button></div>
  <p>{text.helpBody}</p><p class="notice">{text.helpLimit}</p>
</dialog>
{#if selectedIndex !== null && posts[selectedIndex]}<ImageViewer {posts} initialIndex={selectedIndex} canSearch={site === 'yandere'} onsearch={(tag) => { selectedIndex = null; searchInput = tag; search(); }} onclose={() => { selectedIndex = null; }} />{/if}
