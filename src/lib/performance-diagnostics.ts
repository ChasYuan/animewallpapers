import { previewQueue, type PreviewQueueSnapshot } from './preview-queue.ts';
import type { ConnectionPath, Post } from './contracts';
import type { PreviewFailure } from './preview';
import { ImageLoadingDiagnostic, type ImageReadyMode, type ImageReadyStats } from './image-loading-diagnostics.ts';

// 仅保留固定数据集的身份／代次标识；逐秒DOM扫描可能漏掉短暂解码结果。
export class DecodedGridObservation {
  private expected = new Map<number, string>();
  private decoded = new Set<number>();
  private failure: PreviewFailure | null = null;
  clear(): void { this.expected.clear(); this.decoded.clear(); this.failure = null; }
  begin(posts: Pick<Post, 'site' | 'postId' | 'previewToken'>[]): void {
    this.clear();
    if (posts.length !== 300 || posts.some(post => post.site !== 'yandere' || !Number.isSafeInteger(post.postId)
      || post.postId <= 0 || !post.previewToken || post.previewToken.length > 256)
      || new Set(posts.map(post => post.postId)).size !== 300) throw new Error('测量网格身份无效');
    this.expected = new Map(posts.map(post => [post.postId,post.previewToken]));
  }
  observe(post: Pick<Post, 'site' | 'postId'>, size: {width: number; height: number}, token: string): void {
    if (post.site === 'yandere' && this.expected.has(post.postId) && this.expected.get(post.postId) === token
      && Number.isSafeInteger(size.width) && size.width > 0 && size.width <= 100000
      && Number.isSafeInteger(size.height) && size.height > 0 && size.height <= 100000)
      this.decoded.add(post.postId);
  }
  failed(post: Pick<Post, 'site' | 'postId'>, kind: PreviewFailure, token: string): void {
    if (post.site === 'yandere' && this.expected.has(post.postId) && this.expected.get(post.postId) === token)
      this.failure ??= kind;
  }
  snapshot(): number[] {
    if (this.failure !== null) throw new Error(`preview-${this.failure}`);
    return [...this.decoded].sort((a,b) => a-b);
  }
}

export interface PerformanceGridReceipt {
  posts: number;
  pagesRead: number;
  connection: ConnectionPath;
  postIds: number[];
}

declare global {
  interface Window {
    __ANIMEWALLPAPER_PREVIEW_QUEUE__?: () => PreviewQueueSnapshot & { ipcCallbacks: number | null };
    __ANIMEWALLPAPER_PREPARE_LIVE_GRID__?: () => Promise<PerformanceGridReceipt>;
    __ANIMEWALLPAPER_DECODED_GRID__?: () => number[];
    __ANIMEWALLPAPER_SET_PREVIEW_MODE__?: (mode: MeasurementPreviewMode) => Promise<MeasurementPreviewMode>;
    __ANIMEWALLPAPER_DOM_COHORT__?: (operation: 'begin' | 'read') => DetachedGridSnapshot;
    __ANIMEWALLPAPER_IMAGE_COHORT__?: (operation: 'begin' | 'read') => DetachedGridSnapshot;
    __ANIMEWALLPAPER_SET_RESOURCE_URI_MODE__?: (mode: MeasurementResourceUriMode) => MeasurementResourceUriMode;
    __ANIMEWALLPAPER_RESOURCE_URI__?: (resource: string) => string;
    __ANIMEWALLPAPER_SET_TRANSPORT_ORIGIN__?: (origin: string | null) => void;
    __ANIMEWALLPAPER_TRANSPORT_SOURCE__?: (resource: string, original: string) => string;
    __ANIMEWALLPAPER_SET_IMAGE_READY_MODE__?: (mode: ImageReadyMode) => ImageReadyStats;
    __ANIMEWALLPAPER_IMAGE_READY_STATS__?: () => ImageReadyStats;
    __ANIMEWALLPAPER_LOAD_IMAGE__?: (image: HTMLImageElement, source: string, signal: AbortSignal) => Promise<void>;
  }
}

export type MeasurementPreviewMode = 'normal' | 'placeholder' | 'lease-only';
export type MeasurementResourceUriMode = 'unique' | 'stable-offline';

export function measurementResourceUri(resource: string, mode: MeasurementResourceUriMode): string {
  if (mode === 'unique') return resource;
  if (mode !== 'stable-offline') throw new Error('测量资源地址模式无效');
  const match = /^([a-zA-Z0-9_-]{1,256})~[1-9][0-9]*$/.exec(resource);
  if (!match) throw new Error('测量资源租约无效');
  return `diagnostic-stable-${match[1]}`;
}

export interface DetachedGridSnapshot {
  supported: boolean;
  observed: number;
  alive: number | null;
  connected: number | null;
}

type ObservedNode = Pick<HTMLElement, 'isConnected'>;
type WeakNodeFactory = ((node: ObservedNode) => { deref(): ObservedNode | undefined }) | null;

// 固定首批已卸载卡片，最多256个弱引用；不保留节点/图片/条目数据，不强制GC。
export class DetachedGridObservation {
  private refs: { deref(): ObservedNode | undefined }[] = [];
  private seen = new WeakSet<ObservedNode>();
  private readonly weak: WeakNodeFactory;
  constructor(weak: WeakNodeFactory = typeof WeakRef === 'function' ? node => new WeakRef(node) : null) {
    this.weak = weak;
  }
  observe(node: ObservedNode): void {
    if (this.weak && this.refs.length < 256 && !node.isConnected && !this.seen.has(node)) {
      this.seen.add(node); this.refs.push(this.weak(node));
    }
  }
  get observedCount(): number { return this.refs.length; }
  snapshot(): DetachedGridSnapshot {
    if (!this.weak) return {supported:false,observed:0,alive:null,connected:null};
    let alive = 0, connected = 0;
    for (const ref of this.refs) {
      const node = ref.deref();
      if (node) { ++alive; if (node.isConnected) ++connected; }
    }
    return {supported:true,observed:this.refs.length,alive,connected};
  }
  clear(): void { this.refs = []; this.seen = new WeakSet(); }
}

export function observeDetachedGrid(viewport: HTMLElement, selector: '.post-card'|'img' = '.post-card'): { snapshot(): DetachedGridSnapshot; dispose(): void } {
  const cohort = new DetachedGridObservation();
  const observer = new MutationObserver(records => {
    for (const record of records) for (const node of record.removedNodes) {
      if (!(node instanceof HTMLElement)) continue;
      if (node.matches(selector)) cohort.observe(node);
      for (const card of node.querySelectorAll<HTMLElement>(selector)) cohort.observe(card);
    }
    if (cohort.observedCount === 256) observer.disconnect();
  });
  if (typeof WeakRef === 'function') observer.observe(viewport,{childList:true,subtree:true});
  return {snapshot:() => cohort.snapshot(),dispose:() => {observer.disconnect();cohort.clear();}};
}

// 锁定Tauri 2.12.2的core.js暴露只读调试Map；只取size，不读取回调或参数。
export function ipcCallbackCount(internals: unknown): number | null {
  return typeof internals === 'object' && internals !== null && 'callbacks' in internals
    && internals.callbacks instanceof Map ? internals.callbacks.size : null;
}

// 仅由显式测量前端构建安装；返回固定计数，不暴露任务、资源、URL或账号。
export function installPreviewDiagnostics(prepareLiveGrid: () => Promise<PerformanceGridReceipt>, decodedGrid: () => number[], setPreviewMode?: (mode: MeasurementPreviewMode) => Promise<MeasurementPreviewMode>): () => void {
  Object.defineProperty(window, '__ANIMEWALLPAPER_MEASUREMENT_BRIDGE_V1__', {value:true,configurable:true});
  const imageLoading = new ImageLoadingDiagnostic();
  const configureImageReady = (mode: ImageReadyMode) => imageLoading.configure(mode);
  const imageReadyStats = () => imageLoading.snapshot();
  const loadImage = (image: HTMLImageElement, source: string, signal: AbortSignal) => imageLoading.run(image, source, signal);
  Object.defineProperty(window, '__ANIMEWALLPAPER_SET_IMAGE_READY_MODE__', {value:configureImageReady,configurable:true});
  Object.defineProperty(window, '__ANIMEWALLPAPER_IMAGE_READY_STATS__', {value:imageReadyStats,configurable:true});
  Object.defineProperty(window, '__ANIMEWALLPAPER_LOAD_IMAGE__', {value:loadImage,configurable:true});
  const snapshot = () => ({...previewQueue.snapshot(),
    ipcCallbacks: ipcCallbackCount('__TAURI_INTERNALS__' in window ? window.__TAURI_INTERNALS__ : null),
  });
  Object.defineProperty(window, '__ANIMEWALLPAPER_PREVIEW_QUEUE__', {
    value: snapshot, configurable: true,
  });
  Object.defineProperty(window, '__ANIMEWALLPAPER_PREPARE_LIVE_GRID__', {
    value: prepareLiveGrid, configurable: true,
  });
  Object.defineProperty(window, '__ANIMEWALLPAPER_DECODED_GRID__', {value:decodedGrid,configurable:true});
  const configure = async (mode: MeasurementPreviewMode) => {
    if (!['normal','placeholder','lease-only'].includes(mode) || !setPreviewMode) throw new Error('测量预览模式无效');
    return setPreviewMode(mode);
  };
  Object.defineProperty(window, '__ANIMEWALLPAPER_SET_PREVIEW_MODE__', {value:configure,configurable:true});
  let resourceUriMode: MeasurementResourceUriMode = 'unique';
  const configureUri = (mode: MeasurementResourceUriMode) => {
    if (mode !== 'unique' && mode !== 'stable-offline') throw new Error('测量资源地址模式无效');
    return resourceUriMode = mode;
  };
  const resourceUri = (resource: string) => measurementResourceUri(resource,resourceUriMode);
  let transportOrigin: string | null = null;
  const configureTransport = (origin: string | null) => {
    if (origin !== null && !/^http:\/\/127\.0\.0\.1:[1-9][0-9]{0,4}$/.test(origin)) throw new Error('测量传输地址无效');
    transportOrigin = origin;
  };
  const transportSource = (resource: string, original: string) => transportOrigin === null ? original : `${transportOrigin}/image/${encodeURIComponent(resource)}`;
  Object.defineProperty(window, '__ANIMEWALLPAPER_SET_TRANSPORT_ORIGIN__', {value:configureTransport,configurable:true});
  Object.defineProperty(window, '__ANIMEWALLPAPER_TRANSPORT_SOURCE__', {value:transportSource,configurable:true});
  Object.defineProperty(window, '__ANIMEWALLPAPER_SET_RESOURCE_URI_MODE__', {value:configureUri,configurable:true});
  Object.defineProperty(window, '__ANIMEWALLPAPER_RESOURCE_URI__', {value:resourceUri,configurable:true});
  let detached: ReturnType<typeof observeDetachedGrid> | undefined;
  const domCohort = (operation: 'begin' | 'read') => {
    if (operation === 'begin') {
      const viewport = document.querySelector('.grid-viewport');
      if (!(viewport instanceof HTMLElement)) throw new Error('测量网格未就绪');
      detached?.dispose(); detached = observeDetachedGrid(viewport);
    } else if (operation !== 'read') throw new Error('测量DOM操作无效');
    if (!detached) throw new Error('测量DOM观察未开始');
    return detached.snapshot();
  };
  Object.defineProperty(window, '__ANIMEWALLPAPER_DOM_COHORT__', {value:domCohort,configurable:true});
  let detachedImages: ReturnType<typeof observeDetachedGrid> | undefined;
  const imageCohort = (operation: 'begin' | 'read') => {
    if (operation === 'begin') {
      const viewport = document.querySelector('.grid-viewport');
      if (!(viewport instanceof HTMLElement)) throw new Error('测量网格未就绪');
      detachedImages?.dispose(); detachedImages = observeDetachedGrid(viewport, 'img');
    } else if (operation !== 'read') throw new Error('测量图片DOM操作无效');
    if (!detachedImages) throw new Error('测量图片DOM观察未开始');
    return detachedImages.snapshot();
  };
  Object.defineProperty(window, '__ANIMEWALLPAPER_IMAGE_COHORT__', {value:imageCohort,configurable:true});
  return () => {
    Reflect.deleteProperty(window, '__ANIMEWALLPAPER_MEASUREMENT_BRIDGE_V1__');
    if (window.__ANIMEWALLPAPER_SET_IMAGE_READY_MODE__ === configureImageReady) delete window.__ANIMEWALLPAPER_SET_IMAGE_READY_MODE__;
    if (window.__ANIMEWALLPAPER_IMAGE_READY_STATS__ === imageReadyStats) delete window.__ANIMEWALLPAPER_IMAGE_READY_STATS__;
    if (window.__ANIMEWALLPAPER_LOAD_IMAGE__ === loadImage) delete window.__ANIMEWALLPAPER_LOAD_IMAGE__;
    if (window.__ANIMEWALLPAPER_PREVIEW_QUEUE__ === snapshot)
      delete window.__ANIMEWALLPAPER_PREVIEW_QUEUE__;
    if (window.__ANIMEWALLPAPER_PREPARE_LIVE_GRID__ === prepareLiveGrid)
      delete window.__ANIMEWALLPAPER_PREPARE_LIVE_GRID__;
    if (window.__ANIMEWALLPAPER_DECODED_GRID__ === decodedGrid) delete window.__ANIMEWALLPAPER_DECODED_GRID__;
    if (window.__ANIMEWALLPAPER_SET_PREVIEW_MODE__ === configure) delete window.__ANIMEWALLPAPER_SET_PREVIEW_MODE__;
    if (window.__ANIMEWALLPAPER_SET_RESOURCE_URI_MODE__ === configureUri) delete window.__ANIMEWALLPAPER_SET_RESOURCE_URI_MODE__;
    if (window.__ANIMEWALLPAPER_RESOURCE_URI__ === resourceUri) delete window.__ANIMEWALLPAPER_RESOURCE_URI__;
    if (window.__ANIMEWALLPAPER_SET_TRANSPORT_ORIGIN__ === configureTransport) delete window.__ANIMEWALLPAPER_SET_TRANSPORT_ORIGIN__;
    if (window.__ANIMEWALLPAPER_TRANSPORT_SOURCE__ === transportSource) delete window.__ANIMEWALLPAPER_TRANSPORT_SOURCE__;
    detached?.dispose(); detached = undefined;
    if (window.__ANIMEWALLPAPER_DOM_COHORT__ === domCohort) delete window.__ANIMEWALLPAPER_DOM_COHORT__;
    detachedImages?.dispose(); detachedImages = undefined;
    if (window.__ANIMEWALLPAPER_IMAGE_COHORT__ === imageCohort) delete window.__ANIMEWALLPAPER_IMAGE_COHORT__;
  };
}
