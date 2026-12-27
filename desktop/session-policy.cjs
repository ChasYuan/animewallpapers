const SITES = new Set(['yandere', 'konachan']);
const BACKENDS = new Set(['gnome_libsecret', 'kwallet', 'kwallet5', 'kwallet6']);
const PROBE_TEXT = 'animewallpapers-storage-probe';

function memoryPartition(site) {
  if (!SITES.has(site)) throw new Error('invalid_site');
  // 内存分区名统一由此处生成，拒绝未知站点。
  return `desktop-webpage-${site}`;
}
function sessionSecurity(safeStorage, cookieEncryption = 'unknown') {
  if (cookieEncryption === 'disabled') return {mode:'memory',reason:'runtime_unprotected'};
  if (cookieEncryption !== 'enabled') return {mode:'memory',reason:'runtime_unverified'};
  let backend;
  try { backend = safeStorage?.getSelectedStorageBackend?.(); }
  catch { return { mode: 'memory', reason: 'storage_unavailable' }; }
  if (backend === 'basic_text') return { mode: 'memory', reason: 'weak_backend' };
  if (!BACKENDS.has(backend)) return { mode: 'memory', reason: 'backend_unknown' };
  // 同步检查不触发可能阻塞的密钥环交互，仅用于未提供异步加密核验接口时的只读分类。
  return { mode: 'memory', reason: 'profile_unverified' };
}
async function withTimeout(promise, timeoutMs) {
  let timer;
  try {
    return await Promise.race([
      promise,
      new Promise((_, reject) => {
        timer = setTimeout(() => reject(new Error('storage_probe_timeout')), timeoutMs);
        timer.unref?.();
      }),
    ]);
  } finally {
    clearTimeout(timer);
  }
}
// 通过与 Chromium Network Service Cookie 加密同源的异步 os_crypt_async 核验真实加密后端前缀：
// - Linux：仅在 EnableCookieEncryption=enabled 且异步密文以 v11（Secret Service/KWallet 真密钥环）开头时放行；
//   v10（硬编码 peanuts 弱密钥）、不可用、超时或异常均安全降级为内存模式。
// - Windows：Chromium os_crypt_async 原生使用 DPAPI（v10）或 App-Bound（v20），不存在 peanuts 弱后端；
//   在 EnableCookieEncryption=enabled、异步加密可用、密文前缀为 v10/v20 且解密回环匹配探针时放行持久模式。
async function resolveSessionSecurity(safeStorage, cookieEncryption = 'unknown', { timeoutMs = 5000, platform = process.platform } = {}) {
  if (cookieEncryption === 'disabled') return { mode: 'memory', reason: 'runtime_unprotected' };
  if (cookieEncryption !== 'enabled') return { mode: 'memory', reason: 'runtime_unverified' };
  if (typeof safeStorage?.isAsyncEncryptionAvailable === 'function'
    && typeof safeStorage?.encryptStringAsync === 'function') {
    let encrypted;
    try {
      const available = await withTimeout(Promise.resolve(safeStorage.isAsyncEncryptionAvailable()), timeoutMs);
      if (available !== true) {
        if (platform === 'win32') return { mode: 'memory', reason: 'storage_unavailable' };
        const fallback = sessionSecurity(safeStorage, cookieEncryption);
        return fallback.reason === 'profile_unverified'
          ? { mode: 'memory', reason: 'storage_unavailable' }
          : fallback;
      }
      encrypted = await withTimeout(Promise.resolve(safeStorage.encryptStringAsync(PROBE_TEXT)), timeoutMs);
      if (!Buffer.isBuffer(encrypted) && !(encrypted instanceof Uint8Array)) {
        return { mode: 'memory', reason: 'storage_unavailable' };
      }
      const view = Buffer.isBuffer(encrypted) ? encrypted : Buffer.from(encrypted.buffer, encrypted.byteOffset, encrypted.byteLength);
      const prefix = view.length >= 3 ? view.subarray(0, 3).toString('ascii') : '';
      if (platform === 'win32') {
        if (prefix !== 'v10' && prefix !== 'v20') return { mode: 'memory', reason: 'backend_unknown' };
        if (typeof safeStorage.decryptStringAsync === 'function') {
          const roundtrip = await withTimeout(Promise.resolve(safeStorage.decryptStringAsync(view)), timeoutMs);
          if (roundtrip !== PROBE_TEXT) return { mode: 'memory', reason: 'storage_unavailable' };
        } else if (typeof safeStorage.decryptString === 'function') {
          if (safeStorage.decryptString(view) !== PROBE_TEXT) return { mode: 'memory', reason: 'storage_unavailable' };
        }
        return { mode: 'persistent', reason: 'verified' };
      }
      if (prefix === 'v11') return { mode: 'persistent', reason: 'verified' };
      if (prefix === 'v10') return { mode: 'memory', reason: 'weak_backend' };
      return { mode: 'memory', reason: 'backend_unknown' };
    } catch {
      return { mode: 'memory', reason: 'storage_unavailable' };
    } finally {
      if (encrypted && typeof encrypted.fill === 'function') encrypted.fill(0);
    }
  }
  if (platform === 'win32') return { mode: 'memory', reason: 'storage_unavailable' };
  return sessionSecurity(safeStorage, cookieEncryption);
}
module.exports = { memoryPartition, sessionSecurity, resolveSessionSecurity };
