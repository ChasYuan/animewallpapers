<script lang="ts">
  let { kind = 'busy', label, announce = false, stretch = false, showLabel = false }: {
    kind?: 'busy' | 'success' | 'warning' | 'paused' | 'info' | 'transfer';
    label: string;
    announce?: boolean;
    stretch?: boolean;
    showLabel?: boolean;
  } = $props();
</script>

<span class="status-tone" class:stretch class:status-message={kind === 'warning' || showLabel} data-ui-status={kind} title={label} role={announce ? 'status' : undefined}>
  {#if kind === 'warning' || showLabel}<span aria-hidden="true">{kind === 'warning' ? '!' : kind === 'success' ? '✓' : kind === 'paused' ? 'Ⅱ' : '·'}</span> <span>{label}</span>
  {:else}<span class="visually-hidden">{label}</span>{/if}
</span>
