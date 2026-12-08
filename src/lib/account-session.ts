import type { AccountReadStatus, Site } from './contracts.ts';
import { nextIdentityCheck } from './account-check.ts';

export type Invoke = (command: string, args?: Record<string, unknown>) => Promise<unknown>;
const recoveryStates = ['not_saved','unavailable','blocked','waiting','checking','restored','network','challenge','login_required','identity_mismatch','cancelled','failed'] as const;
export type WebpageRecovery = {site: Site; remembered: boolean; canRemember: boolean; state: typeof recoveryStates[number]};
export function webpageRecoveryStatus(value: unknown, site: Site): WebpageRecovery {
  if (!record(value) || Object.keys(value).sort().join() !== 'canRemember,remembered,site,state'
    || value.site !== site || typeof value.remembered !== 'boolean' || typeof value.canRemember !== 'boolean'
    || !recoveryStates.some(state => state === value.state)
    || (value.state === 'not_saved' && value.remembered)
    || (value.state !== 'not_saved' && value.state !== 'blocked' && !value.remembered)
    || (value.state === 'blocked' && (value.canRemember || value.remembered))
    || (!['not_saved','unavailable','blocked'].includes(String(value.state)) && !value.canRemember)
    || (value.state === 'unavailable' && value.canRemember)) throw new Error('session_recovery_contract');
  const state = recoveryStates.find(state => state === value.state);
  if (state === undefined) throw new Error('session_recovery_contract');
  return {site, remembered:value.remembered, canRemember:value.canRemember, state};
}
export function webpageSecurityReason(value: unknown): 'webpageStorageVerified' | 'webpageRuntimeUnprotected' | 'webpageRuntimeUnverified' | 'webpageStorageWeak' | 'webpageStorageUnknown' | 'webpageStorageUnavailable' | 'webpageStorageUnverified' {
  if (!record(value) || Object.keys(value).sort().join() !== 'mode,reason') throw new Error('session_security_contract');
  if (value.mode === 'persistent') {
    if (value.reason === 'verified') return 'webpageStorageVerified';
    throw new Error('session_security_contract');
  }
  if (value.mode !== 'memory') throw new Error('session_security_contract');
  switch (value.reason) {
    case 'runtime_unprotected': return 'webpageRuntimeUnprotected';
    case 'runtime_unverified': return 'webpageRuntimeUnverified';
    case 'weak_backend': return 'webpageStorageWeak';
    case 'backend_unknown': return 'webpageStorageUnknown';
    case 'storage_unavailable': return 'webpageStorageUnavailable';
    case 'profile_unverified': return 'webpageStorageUnverified';
    default: throw new Error('session_security_contract');
  }
}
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
  const disconnect = (site: Site, generation: number) => call('disconnect_account_read', {site,generation}).then(() => undefined);
  const cancel = (site: Site, generation: number) => call('cancel_account_read', {site,generation}).then(() => undefined);
  return {
    status: (site: Site) => statusResult('get_account_read_status', site, {site}),
    saved: async (site: Site): Promise<boolean> => {
      const value = await call('has_saved_account_login', {site});
      if (typeof value !== 'boolean') throw {code:'contract',message:'保存登录状态回执无效'};
      return value;
    },
    restore: (site: Site, generation: number) => statusResult('restore_account_login', site, {site,generation}),
    connect: (args: {input: {site: Site; username: string; password: string}; generation: number; remember: boolean}) =>
      statusResult('connect_account_read', args.input.site, args),
    connectKonachan: (generation: number) => statusResult('connect_konachan_account', 'konachan', {generation}),
    disconnect, cancel,
    // 宿主先核对原登录代次，再以更新代次复用退出；迟到旧弹窗不能退出新账号。
    cancelWebpageLogin: (site: Site, generation: number, remember: boolean) => remember
      ? call('cancel_account_read', {site,generation,cleanupGeneration:nextIdentityCheck()}).then(() => undefined)
      : cancel(site, generation),
    notice: async (site: Site): Promise<string> => {
      const value = await call('get_login_persistence_notice', {site});
      if (typeof value !== 'string') throw {code:'contract',message:'账号提示回执无效'};
      return value;
    },
  };
}
