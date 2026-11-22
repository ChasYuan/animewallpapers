<script lang="ts">
  import StatusTone from './StatusTone.svelte';
  import BusyLabel from './BusyLabel.svelte';
  import { onDestroy, untrack } from 'svelte';
  import type { Site } from './contracts';
  import { invoke } from './desktop';
  import { webpageSecurityReason, webpageRecoveryStatus, type WebpageRecovery } from './account-session';
  import { text } from './text';
  let { site, refresh = 0, onchange }: {site: Site; refresh?: number; onchange: (value: WebpageRecovery | null) => void} = $props();
  let busy = $state(false), message = $state(''), recovery = $state('');
  let closed = false, revision = 0, timer: ReturnType<typeof setTimeout> | undefined;
  const labels = {
    not_saved: text.webpageRecoveryNotSaved, unavailable: text.webpageRecoveryUnavailable,
    blocked: text.webpageRecoveryBlocked, waiting: text.webpageRecoveryWaiting,
    checking: text.webpageRecoveryChecking, restored: text.webpageRecoveryRestored,
    network: text.webpageRecoveryNetwork, challenge: text.webpageRecoveryChallenge,
    login_required: text.webpageRecoveryLoginRequired, identity_mismatch: text.webpageRecoveryMismatch,
    cancelled: text.webpageRecoveryCancelled, failed: text.webpageRecoveryFailed,
  };
  async function check(remaining = 16) {
    if (closed) return;
    const current = ++revision, requestedSite = site;
    clearTimeout(timer); busy = true;
    onchange(null);
    const results = await Promise.allSettled([
      invoke('get_webpage_session_security').then(webpageSecurityReason),
      invoke('get_webpage_account_recovery', {site: requestedSite}).then(value => webpageRecoveryStatus(value, requestedSite)),
    ]);
    if (closed || current !== revision) return;
    const [security, status] = results;
    message = security.status === 'fulfilled' ? text[security.value] : text.webpageStorageCheckFailed;
    recovery = status.status === 'fulfilled' ? labels[status.value.state] : text.webpageRecoveryUnknown;
    onchange(status.status === 'fulfilled' ? status.value : null);
    busy = false;
    // 仅查询宿主本地状态；不触发官网读取或恢复重试，关闭面板即停止。
    if (remaining > 0 && status.status === 'fulfilled' && ['waiting','checking'].includes(status.value.state))
      timer = setTimeout(() => { void check(remaining - 1); }, 1000);
  }
  $effect(() => { void refresh; void site; untrack(() => { void check(); }); });
  onDestroy(() => { closed = true; ++revision; clearTimeout(timer); });
</script>
<div data-webpage-session-security>
  {#if message}<p class="notice" role="status"><StatusTone showLabel kind="info" label={message} /></p>{/if}
  {#if recovery}<p class="notice" data-webpage-account-recovery role="status"><StatusTone showLabel kind={recovery === labels.checking ? 'busy' : recovery === labels.waiting ? 'paused' : recovery === labels.restored ? 'success' : 'info'} label={recovery} /></p>{/if}
  <button type="button" data-action="check-login-storage" disabled={busy} onclick={() => { void check(); }}><BusyLabel label={text.webpageStorageCheck} busy={busy} message={text.loading} /></button>
</div>
