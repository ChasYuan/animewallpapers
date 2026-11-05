export interface RunningBuild { version: string; sha256: string; bytes: number }

/** 只接受有限摘要，原生错误／用户路径不作为标识显示。 */
export function runningBuild(value: unknown): RunningBuild | null {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return null;
  const result = value as Record<string, unknown>;
  if (Object.keys(result).sort().join() !== 'bytes,sha256,version'
    || typeof result.version !== 'string' || !result.version.trim() || result.version.length > 128
    || typeof result.sha256 !== 'string' || !/^[0-9a-f]{64}$/.test(result.sha256)
    || typeof result.bytes !== 'number' || !Number.isSafeInteger(result.bytes) || result.bytes < 1 || result.bytes > 512 * 1024 * 1024) return null;
  return { version: result.version, sha256: result.sha256, bytes: result.bytes };
}
