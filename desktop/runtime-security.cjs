const { open } = require('node:fs/promises');
const { openReadOnlyFlags, defaultExecutablePath } = require('./platform.cjs');

const SENTINEL = Buffer.from('dL7pKGdnNz796PbbjQWNKmHXBZaB9tsX');
const WIRE_BYTES = SENTINEL.length + 11;
const MAX_BYTES = 512 * 1024 * 1024;

// Linux 使用 /proc/self/exe，Windows 使用内核锁定的当前可执行映像 process.execPath，均不由外部输入指定。
// 只读fuse，不将CookieEncryption开关当作钱包或整个profile保护的证明。
async function inspectCookieEncryption(executable = defaultExecutablePath()) {
  let expired = false, timer;
  const inspection = (async () => {
    let file;
    try {
      // Linux /proc/self/exe 本身为 procfs 魔术符号链接，禁止加 O_NOFOLLOW。
      file = await open(executable, openReadOnlyFlags({ nofollow: false, nonblock: true }));
      if (expired) return 'unknown';
      const before = await file.stat({bigint:true});
      if (!before.isFile() || before.size < BigInt(WIRE_BYTES) || before.size > BigInt(MAX_BYTES)) return 'unknown';
      const size = Number(before.size), chunkBytes = 1024 * 1024, overlap = WIRE_BYTES - 1;
      const buffer = Buffer.alloc(overlap + chunkBytes);
      let position = 0, tailLength = 0, count = 0, last = -1, result = 'unknown';
      while (position < size) {
        if (expired) return 'unknown';
        const target = buffer.subarray(tailLength);
        const {bytesRead} = await file.read(target, 0, Math.min(chunkBytes, size - position), position);
        if (!bytesRead || expired) return 'unknown';
        const total = tailLength + bytesRead, window = buffer.subarray(0, total), base = position - tailLength;
        position += bytesRead;
        for (let index = window.indexOf(SENTINEL); index !== -1; index = window.indexOf(SENTINEL, index + 1)) {
          const absolute = base + index;
          if (absolute <= last) continue;
          if (index + WIRE_BYTES > total) {
            if (position === size) return 'unknown';
            break;
          }
          last = absolute;
          if (++count !== 1) return 'unknown';
          const header = index + SENTINEL.length;
          // 仅识别锁定43运行时的v1九项结构；未知版本／长度／状态拒绝猜测。
          if (window[header] !== 1 || window[header + 1] !== 9
            || !/^[01]{9}$/.test(window.subarray(header + 2, header + 11).toString('latin1'))) return 'unknown';
          result = window[header + 3] === 49 ? 'enabled' : 'disabled';
        }
        tailLength = Math.min(overlap, total);
        if (tailLength > 0) buffer.copy(buffer, 0, total - tailLength, total);
      }
      const after = await file.stat({bigint:true});
      if (expired || before.size !== after.size || before.mtimeNs !== after.mtimeNs || before.ctimeNs !== after.ctimeNs) return 'unknown';
      return count === 1 ? result : 'unknown';
    } finally { await file?.close(); }
  })().catch(() => 'unknown');
  try {
    return await Promise.race([inspection, new Promise(resolve => {
      timer = setTimeout(() => { expired = true; resolve('unknown'); }, 3000);
      timer.unref?.();
    })]);
  } finally { clearTimeout(timer); }
}
module.exports = {inspectCookieEncryption};
