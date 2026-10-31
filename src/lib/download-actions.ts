import type { DownloadPreference, DownloadTask, Site } from './contracts.ts';
import type { Invoke } from './account-session.ts';
import { preferredDownloadCommand } from './download-preference.ts';
import { validDownloadSubmission } from './download-state.ts';

/** 只校验已提交动作的回执，不因未知结果自动重发。 */
export async function submitDownload(call: Invoke, scope: {site: Site; postId: number; variant: DownloadPreference; token: string}): Promise<DownloadTask> {
  const value = await call(preferredDownloadCommand(scope.variant), {token:scope.token});
  if (!validDownloadSubmission(value, scope)) throw new Error('download_submission_receipt');
  return value;
}
