import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

// 执行真实测量脚本；扩展资源统计不能污染严格的缓存回执 DTO。
const script = readFileSync(new URL('./webview-cache-smoke.js', import.meta.url), 'utf8');
const fields = ['phase', 'decodeMs', 'width', 'height', 'memoryHits', 'diskHits', 'networkAttempts', 'networkBytes'].sort();
for (const mode of ['cold', 'warm', 'fallback']) {
  const stats = { memoryHits: 0, diskHits: 0, networkAttempts: 0, networkBytes: 0,
    activeLeases: 0, registeredResources: 3, ipcAcquireRequests: 0, viewerValidationActive: 0 };
  let loads = 0, released = 0, restored = false, cleared = false, report;
  const invoke = async (command, args) => {
    switch (command) {
      case 'get_settings': return { rating: 'all' };
      case 'save_rating': restored = args.rating === 'all'; return {};
      case 'clear_preview_cache': cleared = true; return;
      case 'list_posts': return {};
      case 'smoke_stage': case 'cancel_saved_post': return;
      case 'reopen_saved_post': return { post: { postId: args.key.postId, previewToken: 'token' }, connection: 'api' };
      case 'preview_read_stats': return { ...stats };
      case 'acquire_preview': stats.activeLeases++; stats.ipcAcquireRequests++; return `lease-${loads}`;
      case 'release_preview': stats.activeLeases--; released++; return;
      case 'preview_lease_active': return stats.activeLeases !== 0;
      case 'finish_smoke':
        for (const sample of args.report.cache.samples) assert.deepEqual(Object.keys(sample).sort(), fields);
        report = args.report; return;
      default: throw new Error(`unexpected command: ${command}`);
    }
  };
  class Image {
    naturalWidth = 300;
    naturalHeight = 200;
    remove() {}
    async decode() {
      const phase = loads++ < 2 ? (mode === 'warm' ? 'disk' : 'cold') : 'memory';
      stats[phase === 'cold' ? 'networkAttempts' : `${phase}Hits`]++;
      if (phase === 'cold') stats.networkBytes += 100;
    }
  }
  await vm.runInNewContext(script.replace('__CACHE_MODE__', `preview-cache-${mode}`), {
    window: { __TAURI_INTERNALS__: { invoke } }, Image, performance, setTimeout, clearTimeout,
    document: { querySelector: () => ({ src: 'http://preview/first' }), querySelectorAll: () => [1, 2, 3], body: { append() {} } },
  });
  assert.equal(report.passed, true);
  assert.equal(report.posts, 4);
  assert.equal(report.decoded, 4);
  assert.equal(released, 4);
  assert.equal(stats.activeLeases, 0);
  assert.equal(restored, true);
  assert.equal(cleared, mode === 'cold');
}
console.log('cache smoke strict receipt: cold/warm/fallback passed');
