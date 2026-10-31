import { text } from './text.ts';

let generation = 0;
// 收藏、历史、账号查看与下载重试共用单调代次，跨组件旧取消不会命中新请求。
export function nextSavedPostRequest(): number {
  generation = Math.max(generation + 1, Date.now() * 1024);
  if (!Number.isSafeInteger(generation)) throw new Error(text.reopenFailed);
  return generation;
}
