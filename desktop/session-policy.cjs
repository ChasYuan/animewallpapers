const SITES = new Set(['yandere', 'konachan']);
const BACKENDS = new Set(['gnome_libsecret', 'kwallet', 'kwallet5', 'kwallet6']);

function memoryPartition(site) {
  if (!SITES.has(site)) throw new Error('invalid_site');
  // 在实际运行时／钱包／profile落盘范围验收前，只允许隔离内存分区。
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
  // 选中安全后端不证明密钥可用、Cookie加密或整个profile受到保护。
  // 不调用可能等待钱包交互的同步加解密接口，也不创建测试凭据。
  return { mode: 'memory', reason: 'profile_unverified' };
}
module.exports = { memoryPartition, sessionSecurity };
