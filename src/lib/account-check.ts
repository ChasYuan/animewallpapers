import { text } from './text.ts';

let revision = 0;
// 所有弹窗实例共用递增代次，旧实例的取消不会撤销新检查。
export function nextIdentityCheck(): number {
  revision = Math.max(revision + 1, Date.now() * 1024);
  if (!Number.isSafeInteger(revision)) throw new Error('identity_check_generation_exhausted');
  return revision;
}
export function identityError(cause: unknown): string {
  const code = typeof cause === 'object' && cause !== null && 'code' in cause ? cause.code : '';
  switch (code) {
    case 'collection_changed': return text.accountPaginationChanged;
    case 'collection_restart_required': return text.accountReadRestart;
    case 'collection_unvoted_unverified': return text.accountUnvotedUnverified;
    case 'credentials_rejected': return text.accountRejected;
    case 'invalid_credentials_input': return text.accountInputInvalid;
    case 'auth_unverified': return text.accountSiteUnavailable;
    case 'collection_contract': case 'collection_session_unverified': return text.accountCollectionUnverified;
    case 'collection_username_unverified': return text.accountCollectionUsernameUnverified;
    case 'identity_unverified': case 'identity_mismatch': case 'contract': return text.accountUnverified;
    case 'network': return text.accountNetworkFailed;
    case 'challenge': return text.accountWebpageChallenge;
    case 'login_required': return text.accountWebpageLoginRequired;
    case 'html_layout_changed': return text.accountWebpageLayout;
    case 'load_timeout': return text.accountWebpageTimeout;
    case 'access_session_closed': return text.accountWebpageClosed;
    case 'migration_pending': return text.desktopActionPending;
    case 'session_persistence_unavailable': return text.webpageStorageCheckFailed;
    case 'login_not_saved': return text.accountLoginNotSaved;
    case 'secure_storage_unavailable': return text.accountWalletUnavailable;
    case 'access_restricted': case 'unexpected_response': return text.accountAccessRestricted;
    case 'rate_limited': return text.accountRateLimited;
    case 'cancelled': return text.accountCancelled;
    case 'busy': case 'collection_busy': return text.accountBusy;
    default: return text.accountCheckFailed;
  }
}
