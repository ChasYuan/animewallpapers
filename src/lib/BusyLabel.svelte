<script lang="ts">
  let { label, busy = false, message }: { label: string; busy?: boolean; message: string } = $props();
</script>

<span class="busy-label" data-ui-status={busy ? 'busy' : undefined} title={busy ? message : undefined}>{label}</span>
<span class="visually-hidden" role="status">{busy ? message : ''}</span>
