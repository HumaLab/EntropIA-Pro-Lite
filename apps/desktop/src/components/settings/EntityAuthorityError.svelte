<script lang="ts">
  /** Why a change to the reference names was refused, in the app's language. */
  import { AuthorityError } from '$lib/entity-authorities'
  import { t } from '$lib/i18n'

  let { error }: { error: unknown } = $props()

  const text = $derived(
    error instanceof AuthorityError
      ? t(`entityAuthorities.error.${error.code}`)
      : t('entityAuthorities.error.generic', {
          error: error instanceof Error ? error.message : String(error),
        })
  )
</script>

<p class="surface-message surface-message--error" role="alert">{text}</p>

<style>
  p {
    margin: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    overflow-wrap: anywhere;
  }
</style>
