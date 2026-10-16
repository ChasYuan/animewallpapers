import type { RecoverySelectionReview, RecoverySelectionStatus } from './contracts';
import { text } from './text.ts';
import { validSummary } from './snapshots.ts';

const validId = (id: unknown): boolean => id === null || typeof id === 'string' && /^recovered-\d{1,16}-\d{1,20}$/.test(id);
export const validSelectionToken = (token: unknown): token is string => typeof token === 'string' && /^[0-9a-f]{1,32}-[0-9a-f]{1,20}$/.test(token);
export function validSelectionStatus(value: RecoverySelectionStatus): boolean {
  return typeof value === 'object' && value !== null
    && ['supported','nextKnown','blocked','pending'].every(key => typeof value[key as keyof RecoverySelectionStatus] === 'boolean')
    && validId(value.currentProfileId) && validId(value.nextProfileId)
    && (value.nextKnown || value.nextProfileId === null)
    && (!value.blocked || value.currentProfileId === null)
    && (value.selectionError === null || typeof value.selectionError === 'string' && /^[a-z_]{1,64}$/.test(value.selectionError))
    && (value.supported || !value.blocked && !value.pending && value.nextKnown && value.currentProfileId === null && value.nextProfileId === null && value.selectionError === null);
}
export function validSelectionReview(value: RecoverySelectionReview, id: string|null, discardPending: boolean, status:RecoverySelectionStatus): boolean {
  if (!(typeof value === 'object' && value !== null && validSelectionToken(value.token)
    && validId(value.profileId) && value.profileId === id && value.discardPending === discardPending
    && typeof value.preservesInvalidSelection === 'boolean' && value.expiresInSeconds === 300
    && (!discardPending || id === null && !value.preservesInvalidSelection)
    && typeof value.target==='object'&&value.target!==null)) return false;
  if(discardPending)return value.target.kind==='pending';
  if(!status.blocked&&status.currentProfileId===id)return value.target.kind==='current';
  switch(value.target.kind){
    case 'existing':return validSummary(value.target.summary);
    case 'empty':return id===null;
    default:return false;
  }
}
export function selectionError(cause: unknown): string {
  const code = typeof cause === 'object' && cause !== null && 'code' in cause ? cause.code : '';
  switch (code) {
    case 'recovery_selection_changed':return text.selectionChanged;
    case 'recovery_selection_stale':return text.selectionStale;
    case 'recovery_selection_busy':case 'recovery_profile_busy':case 'busy':return text.selectionBusy;
    case 'recovery_selection_unknown':return text.selectionUnknownResult;
    case 'recovery_selection_current':return text.selectionCurrentChoice;
    default:return text.selectionFailed;
  }
}

// 确认只发送一次；回执失败后只读核对，不能据此判断提交未发生。
export async function confirmSelection(
  review: RecoverySelectionReview,
  submit: (token: string) => Promise<unknown>,
  read: () => Promise<RecoverySelectionStatus>,
): Promise<{ status: RecoverySelectionStatus|null; message: string; error: string }> {
  let acknowledged = false;
  try { await submit(review.token); acknowledged = true; } catch { /* 继续只读核对。 */ }
  let status: RecoverySelectionStatus|null = null;
  try {
    const value = await read();
    if (validSelectionStatus(value)) status = value;
  } catch { /* 刷新成功前保持下次选择未知。 */ }
  return {
    status,
    message: acknowledged ? review.discardPending ? text.selectionDiscarded : text.selectionSaved : status ? text.selectionReadBack : '',
    error: acknowledged ? status ? '' : text.selectionRefreshFailed : text.selectionUnknownResult,
  };
}
