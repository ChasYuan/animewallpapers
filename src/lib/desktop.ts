declare global {
  interface Window {
    animeDesktop?: { version: 1; supports?(command: string): boolean; onSiteApiReady?(callback: (site: 'konachan') => void): () => void; invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> };
  }
}
export function isElectron(): boolean { return typeof window !== 'undefined' && window.animeDesktop?.version === 1; }
export function isDesktop(): boolean { return isElectron(); }
export function onSiteApiReady(callback: (site: 'konachan') => void): () => void {
  return window.animeDesktop?.onSiteApiReady?.(callback) ?? (() => {});
}
export function supportsDesktopAction(command: string): boolean {
  return isElectron() && window.animeDesktop?.supports?.(command) === true;
}
export function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!window.animeDesktop) return Promise.reject({code: 'desktop_unavailable', message: '请使用桌面程序打开'});
  // Svelte状态含Proxy，不能直接跨contextBridge；业务DTO按既有有界JSON协议快照。
  // 在进入桥之前完成转换，preload／主进程的发送者、命令和字段校验保持不变。
  try {
    if (args === undefined) return window.animeDesktop.invoke<T>(command);
    const wire = JSON.stringify({v: 1, id: Number.MAX_SAFE_INTEGER, command, args});
    if (new TextEncoder().encode(wire).byteLength > 16 * 1024) throw new Error('request_limit');
    const value: unknown = JSON.parse(wire);
    const record = (item: unknown): item is Record<string, unknown> => typeof item === 'object' && item !== null && !Array.isArray(item);
    if (!record(value) || !record(value.args)) throw new Error('request_contract');
    return window.animeDesktop.invoke<T>(command, value.args);
  } catch {
    return Promise.reject({code: 'invalid_input', message: '桌面请求参数无效或超过大小上限'});
  }
}
export function convertFileSrc(resource: string): string {
  return `preview://image/${encodeURIComponent(resource)}`;
}
