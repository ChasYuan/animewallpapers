import { sitePolicy } from './capabilities.ts';
export interface TagQuery { tags: string[]; excludedTags: string[] }

// 图片标签是单个字面值，不能把远端文本当作用户组合查询。
export function imageTagQuery(site: string, tag: string): TagQuery {
  if ((site !== 'yandere' && site !== 'konachan') || !sitePolicy(site).browsing || sitePolicy(site).query.maxTags < 1) throw new Error('unverified_site');
  return literalImageTag(tag);
}

export function literalImageTag(tag: string): TagQuery {
  const query = parseTagSearch(tag, 1);
  if (query.tags.length !== 1 || query.excludedTags.length !== 0 || query.tags[0] !== tag) throw new Error('invalid');
  return query;
}

export function parseTagSearch(input: string, maxTags = 2): TagQuery {
  const query: TagQuery = { tags: [], excludedTags: [] };
  for (const token of input.trim().split(/\s+/).filter(Boolean)) {
    const excluded = token.startsWith('-');
    const tag = excluded ? token.slice(1) : token;
    if (!tag || new TextEncoder().encode(tag).length > 128 || tag.startsWith('-') || tag.startsWith('~')
      || /[\s\x00-\x1f\x7f:*~"\\]/u.test(tag)) throw new Error('invalid');
    const target = excluded ? query.excludedTags : query.tags;
    if (!target.includes(tag)) target.push(tag);
  }
  if (query.tags.length + query.excludedTags.length > maxTags) throw new Error('limit');
  if (query.tags.some((tag) => query.excludedTags.includes(tag))) throw new Error('conflict');
  query.tags.sort(); query.excludedTags.sort();
  return query;
}

export function formatTagSearch(query: TagQuery): string {
  return [...query.tags, ...query.excludedTags.map((tag) => `-${tag}`)].join(' ');
}
