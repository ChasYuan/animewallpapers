const { open } = require('node:fs/promises');
const { constants } = require('node:fs');

const SENTINEL = Buffer.from('dL7pKGdnNz796PbbjQWNKmHXBZaB9tsX');
const WIRE_BYTES = SENTINEL.length + 11;
const MAX_BYTES = 512 * 1024 * 1024;

// Linux proc句柄绑定正在执行的文件，不由环境变量、构建清单或IPC指定路径。
// 只读fuse，不将CookieEncryption开关当作钱包或整个profile保护的证明。
async function inspectCookieEncryption(executable = '/proc/self/exe') {
  let expired = false, timer;
  const inspection = (async () => {
    let file;
    try {
      file = await open(executable, constants.O_RDONLY | constants.O_NONBLOCK);
      if (expired) return 'unknown';
      const before = await file.stat({bigint:true});
      if (!before.isFile() || before.size < BigInt(WIRE_BYTES) || before.size > BigInt(MAX_BYTES)) return 'unknown';
      const size = Number(before.size), buffer = Buffer.alloc(64 * 1024);
      let position = 0, tail = Buffer.alloc(0), count = 0, last = -1, result = 'unknown';
      while (position < size) {
        if (expired) return 'unknown';
        const {bytesRead} = await file.read(buffer, 0, Math.min(buffer.length, size - position), position);
        if (!bytesRead || expired) return 'unknown';
        const window = Buffer.concat([tail, buffer.subarray(0, bytesRead)]), base = position - tail.length;
        position += bytesRead;
        for (let index = window.indexOf(SENTINEL); index !== -1; index = window.indexOf(SENTINEL, index + 1)) {
          const absolute = base + index;
          if (absolute <= last) continue;
          if (index + WIRE_BYTES > window.length) {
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
        tail = Buffer.from(window.subarray(Math.max(0, window.length - WIRE_BYTES + 1)));
      }
      const after = await file.stat({bigint:true});
      if (expired || before.size !== after.size || before.mtimeNs !== after.mtimeNs || before.ctimeNs !== after.ctimeNs) return 'unknown';
      return count === 1 ? result : 'unknown';
    } finally { await file?.close(); }
  })().catch(() => 'unknown');
  try {
    return await Promise.race([inspection, new Promise(resolve => {
      timer = setTimeout(() => { expired = true; resolve('unknown'); }, 3000);
    })]);
  } finally { clearTimeout(timer); }
}
module.exports = {inspectCookieEncryption};
