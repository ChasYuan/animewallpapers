import type { ConnectionPath, Mode, Page, Post, Site } from './contracts';

export const MAX_PAGE = 1000;

export function parsePageInput(value: string, last: number | null = null): number | null {
  const input = value.trim();
  if (!/^\d{1,4}$/.test(input)) return null;
  const page = Number(input);
  return page >= 1 && page <= Math.min(last ?? MAX_PAGE, MAX_PAGE) ? page : null;
}

export interface WindowPage { page: number; posts: Post[] }

/** 以可见图片占比确定浏览页；触底时让末尾不足一屏的页也能成为当前页。 */
export function pageAtPosition(pages: readonly WindowPage[], start: number, end = start + 1, atEnd = false): number | null {
  let offset = 0, best: number | null = null, largest = 0;
  for (const item of pages) {
    const next = offset + item.posts.length;
    const overlap = Math.max(0, Math.min(end, next) - Math.max(start, offset));
    if (overlap > largest || atEnd && overlap > 0) { best = item.page; largest = overlap; }
    offset = next;
  }
  return best;
}

export function pageLinks(current: number, last: number | null): (number | 'gap')[] {
  const upper = last ?? MAX_PAGE;
  const selected = new Set([1]);
  const start = current <= 4 ? 1 : current - 2;
  const end = Math.min(upper, Math.max(5, current + 2));
  for (let value = start; value <= end; value++) if (value >= 1) selected.add(value);
  if (last !== null) selected.add(last);
  const result: (number | 'gap')[] = [];
  for (const value of [...selected].filter(value => value >= 1 && value <= MAX_PAGE).sort((a, b) => a - b)) {
    const previous = result.at(-1);
    if (typeof previous === 'number' && value > previous + 1) {
      if (value === previous + 2) result.push(previous + 1);
      else result.push('gap');
    }
    result.push(value);
  }
  return result;
}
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
    const earlierPages: Set<string>[] = [];
    for (const [page, keys] of this.pages) {
      if (page < request.page) earlierPages.push(keys);
    }
    const keys = new Set<string>();
    const posts = result.posts.filter((post) => {
      const key = `${post.site}:${post.postId}`;
      const duplicate = keys.has(key) || earlierPages.some((seen) => seen.has(key));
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
