<script lang="ts">
  let { message, error = false }: { message: string; error?: boolean } = $props()
</script>

<p class={{ error }} role="status" aria-atomic="true">{message}</p>

<style>
  p {
    min-block-size: 1lh;
    margin: 0;
    font-size: var(--font-size-xs);
    line-height: var(--line-height-base);
    color: var(--color-text-muted);
    overflow-wrap: anywhere;
  }

  .error {
    color: var(--color-danger);
  }
</style>
