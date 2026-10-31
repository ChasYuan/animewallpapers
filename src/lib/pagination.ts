import type { ConnectionPath, Mode, Page, Post, Site } from './contracts';

export const MAX_PAGE = 1000;

export interface WindowPage { page: number; posts: Post[] }
export function mergePageWindow(previous: readonly WindowPage[], incoming: WindowPage, prepend = false): WindowPage[] {
  const retained = new Set(previous.flatMap(item => item.posts.map(post => `${post.site}:${post.postId}`)));
  const seen = new Set<string>();
  const posts = incoming.posts.filter(post => {
    const key = `${post.site}:${post.postId}`;
    if (retained.has(key) || seen.has(key)) return false;
    seen.add(key); return true;
  });
  const next = { page: incoming.page, posts };
  return prepend ? [next, ...previous].slice(0, 5) : [...previous, next].slice(-5);
}

interface Request {
  generation: number;
  page: number;
  site: Site;
  mode: Mode;
  path: ConnectionPath | null;
  finite?: boolean;
}
export interface AcceptedPage {
  posts: Post[];
  received: number;
  duplicates: number;
  canNext: boolean;
}

/** 只保留已访问页的身份，不保存正文、预览租约或旧代次资源。 */
export class Pagination {
  private pending: Request | null = null;
  private pages = new Map<number, Set<string>>();

  reset() { this.pending = null; this.pages.clear(); }

  begin(request: Request) {
    if (!Number.isInteger(request.page) || request.page < 1 || request.page > MAX_PAGE) throw new Error('pagination_contract');
    this.pending = request;
  }

  accept(generation: number, result: Page): AcceptedPage | null {
    const request = this.pending;
    if (!request || request.generation !== generation) return null;
    if (result.page !== request.page || result.mode !== request.mode
      || (request.path !== null && result.connection !== request.path)
      || (request.mode === 'offline') !== (result.connection === 'offline')
      // 离线性能夹具最多千条；真实列表沿用 Rust 的 48 条上限。
      || result.posts.length > (request.mode === 'offline' ? 1000 : 48)
      || (request.finite && (result.posts.length > 40 || result.hasNext !== false))
      || result.posts.some((post) => post.site !== request.site || !Number.isSafeInteger(post.postId) || post.postId <= 0)) {
      throw new Error('pagination_contract');
    }
    const earlier = new Set<string>();
    for (const [page, keys] of this.pages) {
      if (page < request.page) for (const key of keys) earlier.add(key);
    }
    const keys = new Set<string>();
    const posts = result.posts.filter((post) => {
      const key = `${post.site}:${post.postId}`;
      const duplicate = keys.has(key) || earlier.has(key);
      keys.add(key);
      return !duplicate;
    });
    // 回看／刷新成功后使更晚页的旧快照失效；失败不能更改历史。
    for (const page of this.pages.keys()) if (page >= request.page) this.pages.delete(page);
    if (request.mode === 'live') this.pages.set(request.page, keys);
    this.pending = null;
    return {
      posts, received: result.posts.length, duplicates: result.posts.length - posts.length,
      // 重复页不等于末页，API 未提供末页标志时允许用户继续。
      canNext: !request.finite && request.mode === 'live' && request.page < MAX_PAGE
        && result.hasNext !== false && (result.hasNext === true || result.posts.length > 0),
    };
  }
}
