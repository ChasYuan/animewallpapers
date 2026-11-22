<script lang="ts">
  import StatusTone from './StatusTone.svelte';
  import { onMount } from 'svelte';
  import { onSiteApiReady } from './desktop';
  import { invoke } from './desktop';
  import { isElectron, supportsDesktopAction } from './desktop';
  import { text } from './text';
  let { titleId = 'konachan-access-title', disabled = false, allowClose = true, compact = false, onready }: {
    titleId?: string; disabled?: boolean; allowClose?: boolean; compact?: boolean; onready?: () => void;
  } = $props();
  let message = $state('');
  let error = $state('');
  let busy = $state(false);
  let verificationOpened = $state(false);
  onMount(() => onSiteApiReady(() => { error = ''; message = compact ? '' : text.konachanApiResumed; onready?.(); }));
  async function verify(action:'open'|'resume') {
    if (busy || disabled) return;
    busy=true;message='';error='';
    if (action === 'open') verificationOpened = true;
    try { await invoke('prepare_site_api',{site:'konachan',action}); message=action==='resume'?text.konachanApiResumed:''; if(action==='resume')onready?.(); }
    catch(cause) { error=typeof cause==='object'&&cause!==null&&'message' in cause?String(cause.message):text.konachanAccessFailed; }
    finally {busy=false;}
  }
  async function close() {
    if (busy || disabled || !allowClose || !isElectron()) return;
    busy = true; message = ''; error = '';
    try { await invoke('close_webpage_window', {site:'konachan'}); message = text.webpageWindowClosed; }
    catch (cause) { error = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.konachanAccessFailed; }
    finally { busy = false; }
  }
</script>
<section class:compact aria-labelledby={compact ? undefined : titleId} aria-label={compact ? text.konachanApiVerifyOpen : undefined}>
  {#if !compact}
    <h3 id={titleId}>{text.konachanAccessTitle}</h3>
    <p>{isElectron() ? text.webpageWindowHint : text.konachanBrowserHint}</p>
  {/if}
  {#if isElectron() && supportsDesktopAction('prepare_site_api')}
    {#if !compact}<p>{text.konachanApiVerifyHint}</p>{/if}
    <button data-action="open-konachan-api-verification" title={text.konachanVerifyAutoHint} disabled={busy || disabled} onclick={()=>verify('open')}>{text.konachanApiVerifyOpen}</button>
    {#if compact}
      {#if verificationOpened || error}
        <details class="verification-recovery">
          <summary>{text.konachanVerifyRecovery}</summary>
          <p class="notice">{text.konachanVerifyRecoveryHint}</p>
          <button data-action="resume-konachan-api" disabled={busy || disabled} onclick={()=>verify('resume')}>{text.konachanApiVerifyResume}</button>
        </details>
      {/if}
    {:else}
      <button data-action="resume-konachan-api" disabled={busy || disabled} onclick={()=>verify('resume')}>{text.konachanApiVerifyResume}</button>
    {/if}
  {/if}
  {#if !compact && allowClose && isElectron()}<button data-action="konachan-access-clear" disabled={busy || disabled || !supportsDesktopAction('close_webpage_window')} onclick={close}>{text.webpageWindowClose}</button>{/if}
  {#if message && !compact}<p role="status"><StatusTone showLabel kind="success" label={message} /></p>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</section>
<style>
  p {font-size:.85rem;line-height:1.5;}
  .compact { display: flex; flex-direction: column; align-items: flex-start; gap: 6px; min-width: 0; max-width: 100%; }
  .compact > button { font-size: 12px; white-space: nowrap; }
  .compact > p { margin: 0; }
  .verification-recovery { max-width: 320px; font-size: 12px; }
  .verification-recovery summary { cursor: pointer; color: var(--muted); padding: 4px 0; }
  .verification-recovery p { margin: 6px 0; }
</style>
