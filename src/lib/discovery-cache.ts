import type { BrowsingState } from './navigation.ts';
import type { ConnectionPreference, Mode, SearchSpec, Site } from './contracts.ts';
import { copyDiscovery } from './discovery.ts';

export const DISCOVERY_CACHE_MS = 5 * 60 * 1000;
const MAX_ENTRIES = 4;

/** 仅复用无附加筛选的公开热门／最新；快照不保存旧图片租约或个人评分。 */
export function discoveryCacheKey(spec: SearchSpec, mode: Mode, connection: ConnectionPreference): string | null {
  const kind = spec.discovery?.kind ?? 'latest';
  if (mode !== 'live' || spec.limit !== 24 || spec.uploader || spec.tags?.length || spec.excludedTags?.length
    || spec.aggregateScore || spec.width || spec.height || spec.aspectRatio || spec.dateRange
    || kind !== 'latest' && kind !== 'rankedPeriod' || spec.direction && spec.direction !== 'desc'
    || kind === 'latest' && spec.sort !== 'latest' || kind === 'rankedPeriod' && spec.sort !== 'score') return null;
  const d = spec.discovery;
  return JSON.stringify([spec.site, spec.rating, connection, kind,
    d?.kind === 'rankedPeriod' ? [d.period, d.date.year, d.date.month, d.date.day] : null]);
}

export class DiscoveryCache {
  private entries = new Map<string, BrowsingState>();
  private epochs: Record<Site, number> = {yandere: 0, konachan: 0};
  private now: () => number;
  constructor(now: () => number = Date.now) { this.now = now; }
  private copy(value: BrowsingState): BrowsingState {
    // 导航栈可能由Svelte代理包装，逐项复制有界DTO，不对Proxy调用structuredClone。
    return {...value, spec:{...value.spec, discovery:copyDiscovery(value.spec.discovery),
      tags:value.spec.tags ? [...value.spec.tags] : undefined,
      excludedTags:value.spec.excludedTags ? [...value.spec.excludedTags] : undefined},
      windows:value.windows.map(window=>({page:window.page,ids:[...window.ids]})),position:{...value.position}};
  }
  epoch(site: Site): number { return this.epochs[site]; }
  private fresh(value: BrowsingState): boolean {
    const age = this.now() - (value.fetchedAt ?? -Infinity);
    return age >= 0 && age < DISCOVERY_CACHE_MS && (value.cacheEpoch ?? 0) === this.epoch(value.spec.site);
  }
  matches(value: BrowsingState, spec: SearchSpec, mode: Mode, connection: ConnectionPreference): boolean {
    const key = discoveryCacheKey(spec, mode, connection);
    return key !== null && value.path === 'api' && !value.fallback && value.windows.some(window => window.ids.length > 0)
      && key === discoveryCacheKey(value.spec, value.mode, value.connection) && this.fresh(value);
  }
  remember(value: BrowsingState): void {
    const key = discoveryCacheKey(value.spec, value.mode, value.connection);
    if (!key || value.path !== 'api' || value.fallback || !this.fresh(value) || !value.id || !value.windows.some(window => window.ids.length > 0)) return;
    this.entries.delete(key);
    this.entries.set(key, this.copy(value));
    while (this.entries.size > MAX_ENTRIES) {
      const oldest = this.entries.keys().next().value;
      if (oldest === undefined) break;
      this.entries.delete(oldest);
    }
  }
  get(spec: SearchSpec, mode: Mode, connection: ConnectionPreference): BrowsingState | null {
    const key = discoveryCacheKey(spec, mode, connection);
    const value = key ? this.entries.get(key) : undefined;
    if (!key || !value) return null;
    this.entries.delete(key);
    if (!this.fresh(value)) return null;
    this.entries.set(key, value);
    return this.copy(value);
  }
  delete(spec: SearchSpec, mode: Mode, connection: ConnectionPreference): void {
    const key = discoveryCacheKey(spec, mode, connection);
    if (key) this.entries.delete(key);
  }
  clear(site?: Site): void {
    for (const key of ['yandere', 'konachan'] as const) if (!site || key === site) ++this.epochs[key];
    for (const [key, value] of this.entries) if (!site || value.spec.site === site) this.entries.delete(key);
  }
  /** 优先保留原导航历史，额外缓存只使用其20项保留预算的空位。 */
  keepIds(navigation: number[]): number[] {
    const ids = [...new Set(navigation)].slice(-20);
    for (const [key, value] of [...this.entries].reverse()) {
      if (!this.fresh(value)) { this.entries.delete(key); continue; }
      if (value.id && !ids.includes(value.id)) {
        if (ids.length === 20) { this.entries.delete(key); continue; }
        ids.push(value.id);
      }
    }
    return ids;
  }
}
