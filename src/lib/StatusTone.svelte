<script lang="ts">
  let { kind = 'busy', label, announce = false, stretch = false }: {
    kind?: 'busy' | 'success' | 'warning' | 'paused' | 'info' | 'transfer';
    label: string;
    announce?: boolean;
    stretch?: boolean;
  } = $props();
</script>

<span class="status-tone" class:stretch data-ui-status={kind} title={label} role={announce ? 'status' : undefined}>
  <span class="visually-hidden">{label}</span>
</span>
