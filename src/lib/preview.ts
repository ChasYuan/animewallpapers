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
