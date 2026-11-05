import type { Site } from './contracts';
import { text } from './text.ts';

// 这里只配置展示差异，不以旧截图推断源站已支持某种查询。
export const siteProfiles = {
  yandere: { name: 'Yande.re', title: 'Yande.re Anime Wallpaper', entries: [text.popular] },
  konachan: { name: 'Konachan', title: 'Konachan Anime Wallpaper', entries: [text.scoreRanking, text.random, text.transparent, text.longHair] },
} satisfies Record<Site, { name: string; title: string; entries: string[] }>;
