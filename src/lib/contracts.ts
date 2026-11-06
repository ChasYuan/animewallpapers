export type Site = 'yandere' | 'konachan';
export type Rating = 'all' | 'safe' | 'questionable' | 'explicit';
export type Theme = 'system' | 'light' | 'dark';
export type Density = 'compact' | 'standard' | 'spacious';
export interface DisplayPreferences { showInfo: boolean; glass: boolean; theme: Theme; density: Density }
export interface Settings { rating: Rating; display: DisplayPreferences; cacheLimitGib: number; lastSearch: SearchSpec | null; homeSearch: SearchSpec | null }
export interface SavedSearch { id: LocalInteger; name: string; spec: SearchSpec; isHome: boolean }
export interface SearchHistory { id: LocalInteger; spec: SearchSpec }
export interface HistoryPage { items: SearchHistory[]; nextBefore: LocalInteger | null }
export interface ViewedPost { site: Site; postId: number; width: number; height: number; uploader: string; contentRating: 'safe' | 'questionable' | 'explicit' | 'unknown'; aggregateScore: number; tags: string[] }
export type HistoryPost = Omit<ViewedPost,'postId'|'aggregateScore'> & { postId: LocalInteger; aggregateScore: LocalInteger };
export interface ViewEntry { id: LocalInteger; post: HistoryPost }
export interface ViewPage { items: ViewEntry[]; nextBefore: LocalInteger | null }
export type LocalInteger = number | string;
export interface LocalFavorite { favoriteId: LocalInteger; site: Site; postId: LocalInteger; width: number; height: number; uploader: string; contentRating: 'safe' | 'questionable' | 'explicit' | 'unknown'; aggregateScore: LocalInteger; tags: string[] }
export interface FavoritePage { items: LocalFavorite[]; nextBefore: LocalInteger | null }
export interface ExportReceipt { path: string; count: number; bytes: number; temporaryCleanupFailed: boolean }
export interface FavoriteExportDirectory { directory: string; external: boolean; canChoose: boolean }
export type SavedSearchAction = { kind: 'create'; name: string; spec: SearchSpec }
  | { kind: 'rename'; id: LocalInteger; name: string } | { kind: 'replace'; id: LocalInteger; spec: SearchSpec }
  | { kind: 'delete'; id: LocalInteger } | { kind: 'move'; id: LocalInteger; direction: 'up' | 'down' }
  | { kind: 'deleteMany'; ids: LocalInteger[] }
  | { kind: 'reorder'; ids: LocalInteger[] }
  | { kind: 'setHome'; id: LocalInteger | null };
export type Mode = 'offline' | 'live';
export type ConnectionPreference = 'auto' | 'api' | 'webpage';
export type ConnectionPath = 'offline' | 'api' | 'webpage';
export type PreviewPriority = 'visible' | 'prefetch';
export type ViewerVariant = 'sample' | 'jpeg' | 'original';
export type DownloadPreference = 'preview' | 'sample' | 'jpeg' | 'original';
export interface DownloadTask {
  taskId: LocalInteger; site: Site; postId: number; destination: string;
  variant: 'preview' | 'sample' | 'jpeg' | 'original';
  format: 'jpeg' | 'png';
  state: 'pending' | 'transferring' | 'paused' | 'completed' | 'failed'; revision: LocalInteger;
  expectedBytes: number; committedBytes: number; sha256: string | null;
  width: number | null; height: number | null; needsVerification: boolean; errorCode: string | null;
}
export interface DownloadPage { items: DownloadTask[]; nextBefore: LocalInteger | null }
export interface DownloadHistoryReview { reviewId: string | null; items: DownloadTask[] }
export interface DownloadActivity {
  taskId: LocalInteger; phase: 'waiting' | 'reading' | 'validating' | 'writing' | 'committing';
  receivedBytes: number; totalBytes: number | null; writtenBytes: number; cancelRequested: boolean;
}
export interface DownloadRecovery { running: boolean; checked: number; verified: number; missing: number; failed: number; skipped: number; incomplete: boolean }
export interface SnapshotSummary { localFavorites:number; searchHistory:number; viewHistory:number; savedSearches:number; mirrorRecords:number; syncRecords:number; downloadRecords:number }
export interface DatabaseSnapshot { formatVersion:number; id:string; createdAt:number; schemaVersion:number; bytes:number; sha256:string; path:string; summary?:SnapshotSummary }
export type SnapshotManifest = Pick<DatabaseSnapshot,'formatVersion'|'id'|'createdAt'|'schemaVersion'|'bytes'|'sha256'>;
export interface DatabaseSnapshots { items:DatabaseSnapshot[]; incompleteCount:number; unreadableCount:number }
export interface SnapshotRehearsal { id:string; sha256:string; sourceSchemaVersion:number; restoredSchemaVersion:number; summary:SnapshotSummary; sessionsRevoked:boolean; workPaused:boolean; temporaryCopyRemoved:boolean }
export interface SnapshotPreviewBackup { id:string; databaseSha256:string; includedCount:number; omittedCount:number; bytes:number; path:string }
export interface SnapshotPreviewRestore { id:string; databaseSha256:string; restoredCount:number; omittedCount:number; bytes:number; summary:SnapshotSummary; sessionsRevoked:boolean; workPaused:boolean; temporaryCopyRemoved:boolean }
export interface RecoveryProfile {includeImages?:boolean;formatVersion:number;id:string;sourceId:string;sourceSha256:string;createdAt:number;appIdentifier:string;schemaVersion:number;databaseBytes:number;databaseSha256:string;restoredCount:number;omittedCount:number;imageBytes:number;summary:SnapshotSummary;sessionsRevoked:boolean;workPaused:boolean;path:string}
export type RecoveryProfileManifest = Omit<RecoveryProfile, 'path'>;
export interface RecoveryProfiles {items:RecoveryProfile[];incompleteCount:number;unreadableCount:number}
export interface RecoverySelectionStatus {supported:boolean;currentProfileId:string|null;nextProfileId:string|null;nextKnown:boolean;blocked:boolean;pending:boolean;selectionError:string|null}
export type RecoverySelectionTarget={kind:'current'}|{kind:'existing';summary:SnapshotSummary}|{kind:'empty'}|{kind:'pending'};
export interface RecoverySelectionReview {token:string;profileId:string|null;discardPending:boolean;preservesInvalidSelection:boolean;expiresInSeconds:number;target:RecoverySelectionTarget}
export interface QueryRange { min?: number | null; max?: number | null }
export type Discovery = { kind: 'latest' } | { kind: 'random' } | { kind: 'recent'; hours: 24 }
  | { kind: 'calendar'; period: 'day' | 'week' | 'month'; date: { year: number; month: number; day: number } }
  | { kind: 'rankedPeriod'; period: 'day' | 'week' | 'month' | 'year'; date: { year: number; month: number; day: number } };
export interface SearchSpec {
  uploader?: string | null;
  site: Site; rating: Rating; page: number; limit: number;
  tags?: string[]; excludedTags?: string[];
  width?: QueryRange | null; height?: QueryRange | null;
  // 站点比例范围：宽÷高四舍五入到三位小数。
  aspectRatio?: QueryRange | null; aggregateScore?: QueryRange | null;
  dateRange?: { min?: { year: number; month: number; day: number } | null; max?: { year: number; month: number; day: number } | null } | null;
  sort?: 'latest' | 'score' | 'area' | 'ratio' | 'random'; direction?: 'asc' | 'desc'; discovery?: Discovery;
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
export interface ImageVariant { kind: 'preview' | 'sample' | 'jpeg' | 'original'; width: number | null; height: number | null; sizeBytes: number | null; format: string | null; downloadAvailable?: boolean; view?: ViewCapability }
export interface Page { posts: Post[]; page: number; mode: Mode; connection: ConnectionPath; fallbackReason: string | null; hasNext: boolean | null }
export interface ReopenedPost { post: Post; connection: ConnectionPath; fallbackReason: string | null }
export interface AppError { code: string; message: string; apiError?: string }
export interface ImportReview { digest: string; total: number; existing: number; added: number; }
export interface AccountVoteReview { sessionGeneration: number; reviewId: number; postId: number; baseVote: 0 | 1 | 2 | 3; targetVote: 0 | 1 | 2 | 3; username: string }
export interface AccountVoteScope { postId: number; targets: (0 | 1 | 2 | 3)[] }
export interface AccountVoteAvailability {
  sessionGeneration: number;
  postId: number;
  availability: 'ready' | 'readbackRequired' | 'contractPending' | 'controlledOnly' | 'outsideControlledScope' | 'anchorProtected' | 'scopeUnavailable';
}
export interface AccountVoteReceipt { sessionGeneration: number; operationId: LocalInteger; postId: number; outcome: 'confirmed' | 'conflict' | 'unknown' | 'retryRequired' }
export interface AccountReadStatus {
  limits: { mirrorItems: number; scanPages: number };
  canContinue: boolean;
  identity: { site: Site; remoteUserId: number; username: string; applicationLogin: boolean } | null;
  sessionGeneration: number | null; pending: boolean;
  progress: { scanId: number; state: 'scanning' | 'paused' | 'complete' | 'limited'; coverage: 'filtered' | 'unfiltered'; nextPage: number; seen: number } | null;
}
export interface AccountMirrorEntry { postId: number; myVote: number | null; favorite: boolean | null; needsVerification: boolean; seenInCurrentScan: boolean; post: ViewedPost | null }
export interface AccountMirrorPage { sessionGeneration: number; page: { items: AccountMirrorEntry[]; nextBefore: number | null } }
export interface AccountVerification {
  sessionGeneration: number; postId: number;
  observation: { outcome: 'highestScoreConfirmed' | 'lowerScoreObserved' | 'noVoteEvidence' | 'postUnavailable' | 'unvotedConfirmed'; score: number | null };
}
export interface AccountPagination {
  sessionGeneration: number;
  report: {
    queryKind: 'score3'; pageSizes: number[]; sampledPosts: number; scoresObserved: number[]; unmappedPosts: number;
    reachedShortPage: boolean; firstPageRechecked: boolean;
  };
}
export interface AccountUnvoted {
  sessionGeneration: number; postId: number;
  report: { queryKind: 'unvotedPost'; targetMatched: true; scoredControlExcluded: true; targetRechecked: true; sessionReconfirmed: true };
}
export type SyncState = 'pending' | 'submitting' | 'unknown' | 'confirmed' | 'failed' | 'conflict' | 'paused';
export interface SyncOperation { operationId: LocalInteger; postId: number; targetVote: number; baseVote: number | null; revision: LocalInteger; state: SyncState }
export interface SyncHistoryPage { sessionGeneration: number; page: { items: SyncOperation[]; nextAfter: LocalInteger | null }; reviewId: number | null }
export interface SyncInspection { sessionGeneration: number; operationId: LocalInteger; observation: AccountVerification['observation']; outcome: 'confirmed' | 'conflict' | 'unknown' | 'retryRequired' }

export interface SiteCapabilities {
  site: Site; browsing: boolean; api: boolean; webpage: boolean; tags: boolean; uploader: boolean;
  accountRead: boolean; accountWrite: boolean; images: boolean;
  query: { maxTags: number; geometry: boolean; score: boolean; dates: boolean; ranking: boolean; random: boolean; ascending: boolean; ratioAscending: boolean };
}
export interface PlatformCapabilities {
  directoryPicker: boolean; persistentDirectory: boolean; secureStorage: boolean; recoverySelection: boolean; systemOpen: boolean;
}
export interface ApplicationCapabilities { version: 1; sites: SiteCapabilities[]; platform: PlatformCapabilities }
export interface ViewCapability { available: boolean; reason: 'metadata' | 'format' | 'budget' | 'unavailable' | null }
