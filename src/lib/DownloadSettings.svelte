<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { invoke } from './desktop';
  import { validDownloadPreference, downloadPreferenceLabel } from './download-preference';
  import type { DownloadPreference } from './contracts';
  import { text } from './text';
  let { onmanage }: { onmanage: () => void } = $props();
  let value = $state<DownloadPreference | null>(null), busy = $state(false), error = $state('');
  let disposed = false;
  async function read() {
    busy = true; error = '';
    try {
      const saved = await invoke<unknown>('get_download_preference');
      if (!validDownloadPreference(saved)) throw new Error('invalid');
      if (!disposed) value = saved;
    } catch { if (!disposed) error = text.downloadPreferenceReadFailed; }
    finally { if (!disposed) busy = false; }
  }
  async function change(event: Event) {
    const target = event.currentTarget;
    if (!(target instanceof HTMLSelectElement) || busy || !validDownloadPreference(target.value)) return;
    const requested = target.value;
    busy = true; error = '';
    try {
      const saved = await invoke<unknown>('save_download_preference', { variant: requested });
      if (saved !== requested) throw new Error('invalid');
      if (!disposed) value = requested;
    } catch { if (!disposed) { value = null; error = text.downloadPreferenceSaveFailed; } }
    finally { if (!disposed) busy = false; }
  }
  onMount(() => { void read(); });
  onDestroy(() => { disposed = true; });
</script>
<label>{text.downloadPreference}<select value={value ?? ''} disabled={busy || value === null} onchange={change}>
  {#if value === null}<option value="">{text.downloadPreferenceLoading}</option>{/if}
  {#each ['preview', 'sample', 'jpeg', 'original'] as variant}<option value={variant}>{downloadPreferenceLabel(variant === 'original' ? 'original' : variant === 'jpeg' ? 'jpeg' : variant === 'sample' ? 'sample' : 'preview')}</option>{/each}
</select></label>
<p class="notice">{text.downloadPreferenceHint}</p>
{#if error}<p class="error" role="alert">{error}</p><button disabled={busy} onclick={read}>{text.retry}</button>{/if}
<button onclick={onmanage}>{text.downloadDirectory} · {text.downloads} →</button>
