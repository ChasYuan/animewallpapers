import type { ConnectionPath, ConnectionPreference, Mode, Post, SearchSpec, Site } from './contracts.ts';

export interface GridPosition {scrollTop: number; activeIndex: number; containerScrollTop?: number}
export interface BrowsingState {
  fetchedAt?: number;
  cacheEpoch?: number;
  id?: number; spec: SearchSpec; mode: Mode; connection: ConnectionPreference;
  path: ConnectionPath | null; fallback: string | null; windows: {page: number; ids: number[]}[];
  canNext: boolean; visiblePage: number; position: GridPosition; selectedIndex: number | null;
}
/** 一次导航只属于一个站点；拒绝跨站同ID回执，且不依赖返回数组的顺序。 */
export function restorePageWindows(windows: BrowsingState['windows'], posts: Post[], site: Site) {
  if (posts.some(post => post.site !== site)) throw new Error('navigation_site_mismatch');
  const byId = new Map(posts.map(post => [post.postId, post]));
  if (byId.size !== posts.length) throw new Error('navigation_duplicate_post');
  return windows.map(window => ({page:window.page, posts:window.ids.flatMap(id => {
    const post = byId.get(id); return post ? [post] : [];
  })}));
}
