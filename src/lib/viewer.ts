import type { ImageVariant, ViewerVariant } from './contracts.ts';
export function canViewSample(variants: readonly ImageVariant[]): boolean {
  return canViewImage(variants, 'sample');
}
export function canViewImage(variants: readonly ImageVariant[], kind: ViewerVariant): boolean {
  return variants.some(image => {
    const {width,height,sizeBytes} = image;
    return image.kind === kind && image.downloadAvailable === true
      && (kind === 'original' ? ['jpg','jpeg','png'] : ['jpg','jpeg']).includes(image.format ?? '')
      && typeof width === 'number' && typeof height === 'number' && typeof sizeBytes === 'number'
      && [width,height,sizeBytes].every(Number.isSafeInteger) && width > 0 && height > 0 && width <= 4096 && height <= 4096
      && width * height <= 16 * 1024 * 1024 && sizeBytes > 0 && sizeBytes <= 8 * 1024 * 1024;
  });
}
export interface Size { width: number; height: number }
export interface Point { x: number; y: number }
export interface ViewTransform extends Point { zoom: number }
export const MAX_ZOOM = 4;
export const fitView = (): ViewTransform => ({ zoom: 1, x: 0, y: 0 });

export function fittedSize(image: Size, viewport: Size): Size {
  if (![image.width, image.height, viewport.width, viewport.height].every((v) => Number.isFinite(v) && v > 0)) {
    return { width: 0, height: 0 };
  }
  const scale = Math.min(viewport.width / image.width, viewport.height / image.height);
  return { width: image.width * scale, height: image.height * scale };
}

export function clampView(view: ViewTransform, fitted: Size, viewport: Size): ViewTransform {
  if (fitted.width <= 0 || fitted.height <= 0) return fitView();
  const zoom = Number.isFinite(view.zoom) ? Math.min(MAX_ZOOM, Math.max(1, view.zoom)) : 1;
  const boundX = Math.max(0, (fitted.width * zoom - viewport.width) / 2);
  const boundY = Math.max(0, (fitted.height * zoom - viewport.height) / 2);
  const clamp = (value: number, bound: number) => Number.isFinite(value) ? Math.min(bound, Math.max(-bound, value)) : 0;
  return { zoom, x: clamp(view.x, boundX), y: clamp(view.y, boundY) };
}

// 指针坐标相对视口中心；边界允许时，缩放前后的同一点保持在指针下。
export function zoomAt(view: ViewTransform, zoom: number, point: Point, fitted: Size, viewport: Size): ViewTransform {
  const current = clampView(view, fitted, viewport);
  const next = clampView({ ...current, zoom }, fitted, viewport);
  const ratio = next.zoom / current.zoom;
  return clampView({ zoom: next.zoom, x: point.x - (point.x - current.x) * ratio,
    y: point.y - (point.y - current.y) * ratio }, fitted, viewport);
}

export function panBy(view: ViewTransform, delta: Point, fitted: Size, viewport: Size): ViewTransform {
  return clampView({ ...view, x: view.x + delta.x, y: view.y + delta.y }, fitted, viewport);
}

export function wheelZoom(zoom: number, delta: number, mode: number, viewportHeight: number): number {
  if (!Number.isFinite(delta)) return zoom;
  const pixels = delta * (mode === 1 ? 16 : mode === 2 ? viewportHeight : 1);
  return Math.min(MAX_ZOOM, Math.max(1, zoom * Math.exp(-Math.max(-200, Math.min(200, pixels)) / 300)));
}
