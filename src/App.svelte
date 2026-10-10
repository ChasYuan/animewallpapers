<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { invoke, isTauri } from '@tauri-apps/api/core';
  import VirtualGrid from './lib/VirtualGrid.svelte';
  import type { ConnectionPath, ConnectionPreference, Mode, Page, Post, Rating, SearchSpec, Settings, Site } from './lib/contracts';
  import { text } from './lib/text';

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
  let disposed = false;
  let generation = Date.now() * 1000;
  const ratingOptions: Rating[] = ['all', 'safe', 'questionable', 'explicit'];

  async function load(reset = false) {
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
      const spec: SearchSpec = { site, rating, page, limit: 24 };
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
  onMount(() => { void initialize(); });
  onDestroy(() => { disposed = true; ++generation; if (isTauri()) void invoke('cancel_requests').catch(() => {}); });
</script>

<header>
  <div><h1>{text.title}</h1><p>{text.subtitle}</p></div>
  <span class="badge">{mode === 'offline' ? text.offline : text.live}</span>
</header>
<main>
  <section class="toolbar" aria-label="浏览选项">
    <label>站点<select bind:value={site} disabled={!settingsReady} onchange={() => load(true)}><option value="yandere">yande.re</option><option value="konachan">Konachan</option></select></label>
    <label>数据<select bind:value={mode} disabled={!settingsReady} onchange={() => load(true)}><option value="offline">{text.offline}</option><option value="live">{text.live}</option></select></label>
    <label>内容分级<select bind:value={rating} disabled={!settingsReady || savingRating} onchange={ratingChanged}>{#each ratingOptions as value}<option value={value}>{text[value]}</option>{/each}</select></label>
    <label>{text.connection}<select bind:value={connection} disabled={mode === 'offline'} onchange={() => load(true)}><option value="auto">{text.auto}</option><option value="api">{text.api}</option><option value="webpage">{text.webpage}</option></select></label>
    <button onclick={() => load()} disabled={loading || !settingsReady}>{loading ? text.loading : text.refresh}</button>
  </section>
  <p class="notice">{mode === 'offline' ? text.offlineNotice : text.liveNotice}</p>
  {#if activeConnection && !loading && !error}<p class="notice connection-status" data-connection={activeConnection}>{text.activeConnection}：{activeConnection === 'offline' ? text.offline : text[activeConnection]}{fallbackReason ? ` · ${text.fallback}` : ''}</p>{/if}
  {#if error}<p role="alert" class="error">{error}</p>{/if}
  {#if settingsError}<p role="alert" class="error">{settingsError}</p>{/if}
  <VirtualGrid {posts} {loading} />
  {#if !loading && !error && posts.length === 0}<p>{text.empty}</p>{/if}
  <footer><span>第 {page} 页 · {posts.length} {text.count}</span><div><button disabled={loading || page === 1} onclick={() => { page--; void load(); }}>{text.previous}</button><button disabled={loading || hasNext === false || (posts.length === 0 && hasNext !== true) || mode === 'offline'} onclick={() => { page++; void load(); }}>{text.next}</button></div></footer>
</main>
