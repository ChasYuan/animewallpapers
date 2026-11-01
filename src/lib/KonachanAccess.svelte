<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { isTauri } from '@tauri-apps/api/core';
  import { text } from './text';
  let message = $state('');
  let error = $state('');
  async function close() {
    message = ''; error = '';
    try { await invoke('clear_konachan_access'); message = text.konachanAccessCleared; }
    catch (cause) { error = typeof cause === 'object' && cause !== null && 'message' in cause ? String(cause.message) : text.konachanAccessFailed; }
  }
</script>
<section aria-labelledby="konachan-access-title">
  <h3 id="konachan-access-title">{text.konachanAccessTitle}</h3>
  <p>{text.konachanBrowserHint}</p>
  <button data-action="konachan-access-clear" disabled={!isTauri()} onclick={close}>{text.konachanBrowserClose}</button>
  {#if message}<p role="status">{message}</p>{/if}
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</section>
<style>p {font-size:.85rem;line-height:1.5;}</style>
