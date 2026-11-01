import type { AccountReadStatus, Site } from './contracts.ts';

export type Invoke = (command: string, args?: Record<string, unknown>) => Promise<unknown>;
const record = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value);
const positive = (value: unknown): value is number => typeof value === 'number' && Number.isSafeInteger(value) && value > 0;
export function validAccountStatus(value: unknown, site: Site): value is AccountReadStatus {
  if (!record(value) || typeof value.pending !== 'boolean' || typeof value.canContinue !== 'boolean' || !record(value.limits)
    || !positive(value.limits.mirrorItems) || !positive(value.limits.scanPages)) return false;
  const identity = value.identity;
  if (identity === null) { if (value.sessionGeneration !== null) return false; }
  else if (!record(identity) || identity.site !== site || !positive(identity.remoteUserId) || identity.applicationLogin !== true
    || !positive(value.sessionGeneration) || typeof identity.username !== 'string' || !identity.username || identity.username.length > 128
    || /[\u0000-\u001f\u007f]/.test(identity.username)) return false;
  const progress = value.progress;
  return progress === null || record(progress) && positive(progress.scanId) && positive(progress.nextPage)
    && typeof progress.seen === 'number' && Number.isSafeInteger(progress.seen) && progress.seen >= 0
    && ['scanning','paused','complete','limited'].includes(String(progress.state))
    && ['filtered','unfiltered'].includes(String(progress.coverage));
}
/** 公共账号动作只处理IPC与回执校验；组件保留焦点和代次，Rust保留会话权威。 */
export function createAccountSession(call: Invoke) {
  const statusResult = (command: string, site: Site, args: Record<string, unknown>): Promise<AccountReadStatus> => {
    // 回执回调只捕获站点；不在跨await的动作帧中保留登录输入对象。
    return call(command, args).then(value => {
      if (!validAccountStatus(value, site)) throw {code:'contract',message:'账号状态回执无效'};
      return value;
    });
  };
  return {
    status: (site: Site) => statusResult('get_account_read_status', site, {site}),
    connect: (args: {input: {site: Site; username: string; password: string}; generation: number; remember: boolean}) =>
      statusResult('connect_account_read', args.input.site, args),
    disconnect: (site: Site, generation: number) => call('disconnect_account_read', {site,generation}).then(() => undefined),
    cancel: (site: Site, generation: number) => call('cancel_account_read', {site,generation}).then(() => undefined),
    notice: async (site: Site): Promise<string> => {
      const value = await call('get_login_persistence_notice', {site});
      if (typeof value !== 'string') throw {code:'contract',message:'账号提示回执无效'};
      return value;
    },
  };
}
