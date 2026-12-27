import type { ImageVariant, ViewerVariant } from './contracts.ts';
export function canViewSample(variants: readonly ImageVariant[]): boolean {
  return canViewImage(variants, 'sample');
}
export function canViewImage(variants: readonly ImageVariant[], kind: ViewerVariant): boolean {
  return imageViewIssue(variants, kind) === null;
}
export type ImageViewIssue = 'missing' | 'metadata' | 'format' | 'budget' | 'unavailable';

/** 与查看按钮共用判定；元数据只说明可请求，不代表正文已经通过校验。 */
export function imageViewIssue(variants: readonly ImageVariant[], kind: ViewerVariant): ImageViewIssue | null {
  const candidates = variants.filter(image => image.kind === kind);
  if (!candidates.length) return 'missing';
  const issue = (image: ImageVariant): ImageViewIssue | null => {
    // 新后端提供权威查看能力；旧元数据／离线夹具保留原判定兼容。
    if (image.view !== undefined) return image.view.available && image.view.reason === null ? null : image.view.reason ?? 'unavailable';
    const {width,height,sizeBytes,format} = image;
    if (format === null) return 'metadata';
    if (!(kind === 'original' ? ['jpg','jpeg','png'] : ['jpg','jpeg']).includes(format)) return 'format';
    if (typeof width !== 'number' || typeof height !== 'number' || typeof sizeBytes !== 'number'
      || ![width,height,sizeBytes].every(Number.isSafeInteger) || width <= 0 || height <= 0 || sizeBytes <= 0) return 'metadata';
    const largeOriginal = kind === 'original';
    const bytes = (largeOriginal ? 100 : kind === 'jpeg' ? 20 : 8) * 1024 * 1024;
    const dimension = largeOriginal ? 16384 : 4096;
    const pixels = (largeOriginal ? 32 : 16) * 1024 * 1024;
    if (width > dimension || height > dimension || width * height > pixels || sizeBytes > bytes) return 'budget';
    return image.downloadAvailable === true ? null : 'unavailable';
  };
  const issues = candidates.map(issue);
  return issues.includes(null) ? null : issues[0];
}
export interface Size { width: number; height: number }
export interface Point { x: number; y: number }
export interface ViewTransform extends Point { zoom: number }
export const MAX_ZOOM = 4;
export const MAX_DYNAMIC_ZOOM = 16;
export const fitView = (): ViewTransform => ({ zoom: 1, x: 0, y: 0 });

export function fittedSize(image: Size, viewport: Size): Size {
  if (![image.width, image.height, viewport.width, viewport.height].every((v) => Number.isFinite(v) && v > 0)) {
    return { width: 0, height: 0 };
  }
  const scale = Math.min(viewport.width / image.width, viewport.height / image.height);
  return { width: image.width * scale, height: image.height * scale };
}

/** 按原图与适应视口尺寸计算动态最大缩放倍率（支持 1:1 像素观察长图/4K 原图，上限 16x）。 */
export function maxZoomFor(image: Size, fitted: Size): number {
  if (![image.width, image.height, fitted.width, fitted.height].every((v) => Number.isFinite(v) && v > 0)) {
    return MAX_ZOOM;
  }
  const nativeRatio = Math.max(image.width / fitted.width, image.height / fitted.height);
  return Math.min(MAX_DYNAMIC_ZOOM, Math.max(MAX_ZOOM, Math.ceil(nativeRatio)));
}

export function clampView(view: ViewTransform, fitted: Size, viewport: Size, maxZoom = MAX_ZOOM): ViewTransform {
  if (fitted.width <= 0 || fitted.height <= 0) return fitView();
  const limit = Number.isFinite(maxZoom) ? Math.min(MAX_DYNAMIC_ZOOM, Math.max(1, maxZoom)) : MAX_ZOOM;
  const zoom = Number.isFinite(view.zoom) ? Math.min(limit, Math.max(1, view.zoom)) : 1;
  const boundX = Math.max(0, (fitted.width * zoom - viewport.width) / 2);
  const boundY = Math.max(0, (fitted.height * zoom - viewport.height) / 2);
  const clamp = (value: number, bound: number) => Number.isFinite(value) ? Math.min(bound, Math.max(-bound, value)) : 0;
  return { zoom, x: clamp(view.x, boundX), y: clamp(view.y, boundY) };
}

// 指针坐标相对视口中心；边界允许时，缩放前后的同一点保持在指针下。
export function zoomAt(view: ViewTransform, zoom: number, point: Point, fitted: Size, viewport: Size, maxZoom = MAX_ZOOM): ViewTransform {
  const current = clampView(view, fitted, viewport, maxZoom);
  const next = clampView({ ...current, zoom }, fitted, viewport, maxZoom);
  const ratio = next.zoom / current.zoom;
  return clampView({ zoom: next.zoom, x: point.x - (point.x - current.x) * ratio,
    y: point.y - (point.y - current.y) * ratio }, fitted, viewport, maxZoom);
}

export function panBy(view: ViewTransform, delta: Point, fitted: Size, viewport: Size, maxZoom = MAX_ZOOM): ViewTransform {
  return clampView({ ...view, x: view.x + delta.x, y: view.y + delta.y }, fitted, viewport, maxZoom);
}

export function wheelZoom(zoom: number, delta: number, mode: number, viewportHeight: number, maxZoom = MAX_ZOOM): number {
  if (!Number.isFinite(delta)) return zoom;
  const limit = Number.isFinite(maxZoom) ? Math.min(MAX_DYNAMIC_ZOOM, Math.max(1, maxZoom)) : MAX_ZOOM;
  const pixels = delta * (mode === 1 ? 16 : mode === 2 ? viewportHeight : 1);
  return Math.min(limit, Math.max(1, zoom * Math.exp(-Math.max(-200, Math.min(200, pixels)) / 300)));
}
