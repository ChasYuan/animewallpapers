export type Site = 'yandere' | 'konachan';
export type Rating = 'all' | 'safe' | 'questionable' | 'explicit';
export type Theme = 'system' | 'light' | 'dark';
export type Density = 'compact' | 'standard' | 'spacious';
export interface DisplayPreferences { showInfo: boolean; theme: Theme; density: Density }
export interface Settings { rating: Rating; display: DisplayPreferences; lastSearch: SearchSpec | null; homeSearch: SearchSpec | null }
export interface SavedSearch { id: number; name: string; spec: SearchSpec; isHome: boolean }
export interface SearchHistory { id: number; spec: SearchSpec }
export interface HistoryPage { items: SearchHistory[]; nextBefore: number | null }
export interface ViewedPost { site: Site; postId: number; width: number; height: number; uploader: string; contentRating: 'safe' | 'questionable' | 'explicit' | 'unknown'; aggregateScore: number; tags: string[] }
export interface ViewEntry { id: number; post: ViewedPost }
export interface ViewPage { items: ViewEntry[]; nextBefore: number | null }
export interface LocalFavorite { favoriteId: number; site: Site; postId: number; width: number; height: number; uploader: string; contentRating: 'safe' | 'questionable' | 'explicit' | 'unknown'; aggregateScore: number; tags: string[] }
export interface FavoritePage { items: LocalFavorite[]; nextBefore: number | null }
export interface ExportReceipt { path: string; count: number; bytes: number; temporaryCleanupFailed: boolean }
export type SavedSearchAction = { kind: 'create'; name: string; spec: SearchSpec }
  | { kind: 'rename'; id: number; name: string } | { kind: 'replace'; id: number; spec: SearchSpec }
  | { kind: 'delete'; id: number } | { kind: 'move'; id: number; direction: 'up' | 'down' }
  | { kind: 'setHome'; id: number | null };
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
  // 站点比例范围：宽÷高四舍五入到三位小数。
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
  tagTypes: Record<string, string>;
  sourceUrl: string | null;
  imageVariants: ImageVariant[];
}
export interface ImageVariant { kind: 'preview' | 'sample' | 'jpeg' | 'original'; width: number | null; height: number | null; sizeBytes: number | null; format: string | null }
export interface Page { posts: Post[]; page: number; mode: Mode; connection: ConnectionPath; fallbackReason: string | null; hasNext: boolean | null }
export interface ReopenedPost { post: Post; connection: ConnectionPath; fallbackReason: string | null }
export interface AppError { code: string; message: string; apiError?: string }
export interface ImportReview { digest: string; total: number; existing: number; added: number; }
