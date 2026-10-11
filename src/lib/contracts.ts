export type Site = 'yandere' | 'konachan';
export type Rating = 'all' | 'safe' | 'questionable' | 'explicit';
export type Theme = 'system' | 'light' | 'dark';
export type Density = 'compact' | 'standard' | 'spacious';
export interface DisplayPreferences { showInfo: boolean; theme: Theme; density: Density }
export interface Settings { rating: Rating; display: DisplayPreferences }
export type Mode = 'offline' | 'live';
export type ConnectionPreference = 'auto' | 'api' | 'webpage';
export type ConnectionPath = 'offline' | 'api' | 'webpage';
export type PreviewPriority = 'visible' | 'prefetch';
export interface QueryRange { min?: number | null; max?: number | null }
export type Discovery = { kind: 'latest' } | { kind: 'random' } | { kind: 'recent'; hours: 24 }
  | { kind: 'calendar'; period: 'day' | 'week' | 'month'; date: { year: number; month: number; day: number } };
export interface SearchSpec {
  site: Site; rating: Rating; page: number; limit: number;
  tags?: string[]; excludedTags?: string[];
  width?: QueryRange | null; height?: QueryRange | null;
  aspectRatio?: QueryRange | null; aggregateScore?: QueryRange | null;
  sort?: 'latest' | 'score' | 'area' | 'ratio'; direction?: 'asc' | 'desc'; discovery?: Discovery;
}
export interface Post {
  site: Site;
  postId: number;
  width: number;
  height: number;
  uploader: string;
  contentRating: 'safe' | 'questionable' | 'explicit' | 'unknown';
  aggregateScore: number;
  tags: string[];
  previewToken: string;
}
export interface Page { posts: Post[]; page: number; mode: Mode; connection: ConnectionPath; fallbackReason: string | null; hasNext: boolean | null }
export interface AppError { code: string; message: string; apiError?: string }
