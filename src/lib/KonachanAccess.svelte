<script lang="ts">
  import { onMount } from 'svelte';
  import { onSiteApiReady } from './desktop';
  import { invoke } from './desktop';
  import { isElectron, supportsDesktopAction } from './desktop';
  import { text } from './text';
  let { titleId = 'konachan-access-title', disabled = false, allowClose = true, onready }: {
    titleId?: string; disabled?: boolean; allowClose?: boolean; onready?: () => void;
  } = $props();
  let message = $state('');
  let error = $state('');
  let busy = $state(false);
  onMount(() => onSiteApiReady(() => { message = text.konachanApiResumed; onready?.(); }));
  async function verify(action:'open'|'resume') {
    if (busy || disabled) return;
    busy=true;message='';error='';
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
<section aria-labelledby={titleId}>
  <h3 id={titleId}>{text.konachanAccessTitle}</h3>
  <p>{isElectron() ? text.webpageWindowHint : text.konachanBrowserHint}</p>
  {#if isElectron() && supportsDesktopAction('prepare_site_api')}
    <p>{text.konachanApiVerifyHint}</p>
    <button data-action="open-konachan-api-verification" disabled={busy || disabled} onclick={()=>verify('open')}>{text.konachanApiVerifyOpen}</button>
    <button data-action="resume-konachan-api" disabled={busy || disabled} onclick={()=>verify('resume')}>{text.konachanApiVerifyResume}</button>
  {/if}
  {#if allowClose && isElectron()}<button data-action="konachan-access-clear" disabled={busy || disabled || !supportsDesktopAction('close_webpage_window')} onclick={close}>{text.webpageWindowClose}</button>{/if}
  {#if message}<p role="status">{message}</p>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</section>
<style>p {font-size:.85rem;line-height:1.5;}</style>
