// 仅由显式测量构建安装；load事件就绪不是完整解码验收。
export type ImageReadyMode = 'decode' | 'load';
export interface ImageReadyStats {
  mode: ImageReadyMode;
  decodeCalls: number;
  loadCalls: number;
  completed: number;
  failed: number;
  cancelled: number;
  active: number;
}
interface DiagnosticImage extends EventTarget {
  src: string;
  readonly complete: boolean;
  readonly naturalWidth: number;
  readonly naturalHeight: number;
  decode(): Promise<void>;
  dataset: { [key: string]: string | undefined };
}

export class ImageLoadingDiagnostic {
  private stats: ImageReadyStats = { mode: 'decode', decodeCalls: 0, loadCalls: 0, completed: 0, failed: 0, cancelled: 0, active: 0 };
  snapshot(): ImageReadyStats { return { ...this.stats }; }
  configure(mode: ImageReadyMode): ImageReadyStats {
    if (mode !== 'decode' && mode !== 'load') throw new Error('图片就绪测量模式无效');
    if (this.stats.active !== 0) throw new Error('图片就绪测量仍有活动加载');
    this.stats.mode = mode;
    return this.snapshot();
  }
  async run(image: DiagnosticImage, source: string, signal: AbortSignal): Promise<void> {
    if (signal.aborted) throw new Error('图片测量已取消');
    const mode = this.stats.mode;
    ++this.stats.active;
    image.dataset.readyMethod = mode;
    try {
      if (mode === 'decode') {
        ++this.stats.decodeCalls;
        image.src = source;
        // 保持生产decode路径语义：取消不提前归还尚未结束的原生decode任务。
        await image.decode();
      } else {
        ++this.stats.loadCalls;
        await new Promise<void>((resolve, reject) => {
          const cleanup = () => {
            image.removeEventListener('load', loaded);
            image.removeEventListener('error', failed);
            signal.removeEventListener('abort', cancelled);
          };
          const loaded = () => {
            cleanup();
            if (image.complete && image.naturalWidth > 0 && image.naturalHeight > 0) resolve();
            else reject(new Error('图片测量加载失败'));
          };
          const failed = () => { cleanup(); reject(new Error('图片测量加载失败')); };
          const cancelled = () => { cleanup(); reject(new Error('图片测量已取消')); };
          image.addEventListener('load', loaded);
          image.addEventListener('error', failed);
          signal.addEventListener('abort', cancelled, { once: true });
          try { image.src = source; }
          catch { failed(); }
        });
      }
      if (signal.aborted) ++this.stats.cancelled;
      else ++this.stats.completed;
    } catch (cause) {
      if (signal.aborted) ++this.stats.cancelled;
      else ++this.stats.failed;
      throw cause;
    } finally { --this.stats.active; }
  }
}
