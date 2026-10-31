import type { AccountReadStatus } from './contracts.ts';

function invalid(): Error & { code: string } {
  return Object.assign(new Error('collection_continuation_invalid'), { code: 'collection_contract' });
}
function cancelled(): Error & { code: string } {
  return Object.assign(new Error('cancelled'), { code: 'cancelled' });
}

// 每批仍走Rust原有两页请求；批间退让，停止时移除计时器和监听。
export function waitAccountBatch(signal: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    if (signal.aborted) { reject(cancelled()); return; }
    const stop = () => { clearTimeout(timer); signal.removeEventListener('abort', stop); reject(cancelled()); };
    const timer = setTimeout(() => { signal.removeEventListener('abort', stop); resolve(); }, 1000);
    signal.addEventListener('abort', stop, { once: true });
  });
}

export async function readAccountContinuously(options: {
  initial: AccountReadStatus;
  continuing: boolean;
  signal: AbortSignal;
  current: () => boolean;
  read: (continuing: boolean) => Promise<AccountReadStatus>;
  publish: (status: AccountReadStatus) => void;
  wait?: (signal: AbortSignal) => Promise<void>;
}): Promise<void> {
  const { initial, signal } = options;
  const limits = initial.limits;
  if (!limits || !Number.isSafeInteger(limits.mirrorItems) || limits.mirrorItems < 1 || limits.mirrorItems > 1_000_000
    || !Number.isSafeInteger(limits.scanPages) || limits.scanPages < 1 || limits.scanPages > 1000) throw invalid();
  if (!initial.identity || initial.identity.applicationLogin !== true
    || !Number.isSafeInteger(initial.sessionGeneration) || !initial.sessionGeneration || initial.sessionGeneration < 1
    || initial.pending !== false
    || options.continuing && !initial.canContinue) throw invalid();
  let previous = options.continuing ? initial.progress : null;
  if (options.continuing && !previous) throw invalid();
  for (let batch = 0; batch <= Math.ceil(limits.scanPages / 2); batch++) {
    if (signal.aborted || !options.current()) throw cancelled();
    const result = await options.read(options.continuing || batch > 0);
    if (signal.aborted || !options.current()) throw cancelled();
    const progress = result?.progress;
    const limitedStop = !result?.canContinue && progress?.state === 'limited'
      && (progress.nextPage > limits.scanPages || progress.seen >= limits.mirrorItems);
    if (!result || result.pending !== false || typeof result.canContinue !== 'boolean'
      || result.sessionGeneration !== initial.sessionGeneration
      || result.identity?.site !== initial.identity.site
      || result.identity?.remoteUserId !== initial.identity.remoteUserId
      || result.identity.applicationLogin !== true
      || result.limits?.mirrorItems !== limits.mirrorItems || result.limits?.scanPages !== limits.scanPages
      || !progress || !Number.isSafeInteger(progress.scanId) || progress.scanId < 1
      || !Number.isSafeInteger(progress.nextPage) || progress.nextPage < 2 || progress.nextPage > limits.scanPages + 1
      || !Number.isSafeInteger(progress.seen) || progress.seen < 0 || progress.seen > limits.mirrorItems
      || progress.coverage !== 'filtered'
      || (result.canContinue ? progress.state !== 'limited' : progress.state !== 'complete' && !limitedStop)
      || previous && (progress.scanId !== previous.scanId
        || progress.nextPage <= previous.nextPage || progress.nextPage > previous.nextPage + 2
        || progress.seen < previous.seen || progress.seen > previous.seen + 48
        || result.canContinue && progress.seen === previous.seen)
      || !previous && (progress.nextPage > 3 || progress.seen > 48)) throw invalid();
    options.publish(result);
    if (!result.canContinue) return;
    if (progress.nextPage > limits.scanPages) throw invalid();
    previous = progress;
    await (options.wait ?? waitAccountBatch)(signal);
  }
  throw invalid();
}
