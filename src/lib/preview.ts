import type { PreviewPriority } from './contracts';

export type PreviewFailure = 'network' | 'response' | 'busy' | 'resource_denied' | 'display' | 'unknown';

// 每个挂载只绑定一次申请；记住已经发出的目标，保留后续改变的递增版本。
export class PreviewPriorityDispatch {
  private requested: PreviewPriority | null = null;
  private revision = 0;

  acquired(priority: PreviewPriority): void {
    if (this.requested !== null) throw new Error('优先级状态已绑定预览申请');
    this.requested = priority;
  }

  next(priority: PreviewPriority): number | null {
    if (this.requested === null || this.requested === priority) return null;
    this.requested = priority;
    return ++this.revision;
  }
}

export class PreviewLoadError extends Error {
  readonly kind: PreviewFailure;
  constructor(kind: PreviewFailure) { super('Preview loading failed'); this.kind = kind; }
}

export function previewFailure(cause: unknown): PreviewFailure {
  if (cause instanceof PreviewLoadError) return cause.kind;
  if (typeof cause !== 'object' || cause === null || !('code' in cause)) return 'unknown';
  switch (cause.code) {
    case 'network': return 'network';
    case 'preview_failed': case 'contract': case 'response_too_large': return 'response';
    case 'busy': return 'busy';
    case 'resource_denied': case 'cancelled': return 'resource_denied';
    default: return 'unknown';
  }
}

export function previewReadFailure(value: unknown): PreviewFailure {
  if (value === null) return 'display';
  return value === 'network' || value === 'response' || value === 'busy'
    || value === 'resource_denied' || value === 'unknown' ? value : 'unknown';
}

export function createPreviewLoader(
  acquire: () => Promise<string>,
  release: (resource: string) => void,
  load: (resource: string, signal: AbortSignal) => Promise<void>,
) {
  let disposed = false;
  let resource: string | null = null;
  const dispose = () => {
    if (disposed) return;
    disposed = true;
    if (resource !== null) release(resource);
  };
  return {
    dispose,
    async run(signal: AbortSignal) {
      if (disposed || signal.aborted) return;
      signal.addEventListener('abort', dispose, { once: true });
      try {
        const value = await acquire();
        // 卡片可能在 IPC 返回前卸载，仍须归还这次挂载的租约。
        if (disposed || signal.aborted) { release(value); return; }
        resource = value;
        await load(value, signal);
      } catch (error) {
        dispose();
        throw error;
      } finally {
        signal.removeEventListener('abort', dispose);
      }
    },
  };
}
