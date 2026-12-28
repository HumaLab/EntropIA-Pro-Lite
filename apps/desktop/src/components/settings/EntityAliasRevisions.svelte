<script lang="ts">
  import { ActionIcon, Button, IconButton, PageJump } from '@entropia/ui'
  import { invoke } from '@tauri-apps/api/core'
  import type { AliasRevisionScope, loadAliasRevisions } from '$lib/alias-revisions'
  import { locale, t } from '$lib/i18n'

  type Preview = { provider: string; endpoint: string; model: string; endpointId: string }
  type Request = { scope: AliasRevisionScope } & (
    { phase: 'reading' | 'sending' | 'failed' | 'changed' } | { phase: 'ready'; preview: Preview }
  )
  let { snapshot }: { snapshot: Awaited<ReturnType<typeof loadAliasRevisions>> } = $props()

  const streams = ['entities', 'triples'] as const
  const list = $derived(t('aliasRevisions.title'))
  const total = $derived(Math.max(1, Math.ceil(snapshot.changes.length / 10)))
  let selected = $state(1)
  const page = $derived(Math.min(selected, total))
  const rows = $derived(
    snapshot.changes.slice((page - 1) * 10, page * 10).map((change) => {
      const item = change.title || change.itemId
      const source = `${t('aliasRevisions.page')} ${change.page ?? change.assetId}`
      const date = new Date(change.changedAt)
      const actions = streams.map((stream) => {
        const label = t(`aliasRevisions.${stream}`)
        const scope = change.pending.find((entry) => entry.stream === stream)
        const target = `${item} · ${scope?.assetId === null ? t('aliasRevisions.document') : source} · ${label}`
        const active = request?.scope === scope ? request : null
        return { stream, label, scope, target, active }
      })
      return { change, item, source, date, actions }
    })
  )
  let expanded = $state(false)

  // Overrides last only for this snapshot. Leaving the page also revokes consent.
  let request = $derived.by((): Request | null => {
    void snapshot
    void page
    void expanded
    return null
  })
  let completed = $derived.by((): AliasRevisionScope[] => {
    void snapshot
    return []
  })
  let sending = $state(false)

  function reasonLabel(reason: string | null) {
    const known =
      /^(extraction_(insert|update|delete)|transcription_(insert|update|delete)|asset_delete)$/
    return t(`aliasRevisions.${reason && known.test(reason) ? reason : 'unknown'}`)
  }

  async function review(scope: AliasRevisionScope) {
    if (sending || request?.phase === 'reading' || request?.phase === 'ready') return
    const reading = { scope, phase: 'reading' } as const
    request = reading
    try {
      const preview = await invoke<Preview>('alias_revision_preview', { scope })
      if (request === reading) request = { scope, phase: 'ready', preview }
    } catch {
      if (request === reading) request = { scope, phase: 'failed' }
    }
  }

  async function confirm(scope: AliasRevisionScope) {
    if (sending || request?.phase !== 'ready' || request.scope !== scope) return
    const confirmed = request.preview
    const current = snapshot
    const pending = { scope, phase: 'sending' } as const
    request = pending
    sending = true
    try {
      const done = await invoke<boolean>('alias_revision_confirm', { scope, confirmed })
      if (done && snapshot === current) completed = [...completed, scope]
      if (request === pending) request = done ? null : { scope, phase: 'changed' }
    } catch {
      if (request === pending) request = { scope, phase: 'failed' }
    } finally {
      sending = false
    }
  }
</script>

{#if snapshot.unverified}
  <p class="notice" role="status">{t('aliasRevisions.unverified')}</p>
{/if}
<details bind:open={expanded}>
  <summary>{list}</summary>
  {#if rows.length === 0}
    <p>{t('aliasRevisions.empty')}</p>
  {:else}
    <ol>
      {#each rows as { change, item, source, date, actions } (change.changeId)}
        <li>
          <strong>{item} · {source}</strong>
          <p>
            <time datetime={date.toISOString()}>{date.toLocaleString($locale)}</time> · {reasonLabel(
              change.reason
            )}
          </p>
          {#each actions as { stream, label, scope, target, active } (stream)}
            {#if scope && !completed.includes(scope)}
              <div class="row">
                <span>{label} · {t('aliasRevisions.pending')}</span>
                {#if active?.phase !== 'ready'}
                  <Button
                    variant="secondary"
                    size="sm"
                    aria-label={`${t('aliasRevisions.preview')}: ${target}`}
                    loading={active?.phase === 'reading' || active?.phase === 'sending'}
                    disabled={sending || request?.phase === 'reading' || request?.phase === 'ready'}
                    onclick={() => review(scope)}
                  >
                    {t('aliasRevisions.preview')}
                  </Button>
                {/if}
                {#if active?.phase === 'reading'}
                  <Button variant="secondary" size="sm" onclick={() => (request = null)}>
                    {t('aliasRevisions.cancel')}
                  </Button>
                {/if}
              </div>
              {#if active?.phase === 'ready'}
                <fieldset class="notice">
                  <legend>{target}</legend>
                  <p aria-live="polite">{t('aliasRevisions.disclosure')}</p>
                  <div class="row">
                    <strong>{active.preview.provider}</strong>
                    <bdi>{active.preview.endpoint}</bdi>
                    <bdi>{active.preview.model}</bdi>
                  </div>
                  <div class="row">
                    <Button size="sm" variant="secondary" onclick={() => (request = null)}>
                      {t('aliasRevisions.cancel')}
                    </Button>
                    <Button size="sm" onclick={() => confirm(scope)}>
                      {t('aliasRevisions.confirm')}
                    </Button>
                  </div>
                </fieldset>
              {:else if active?.phase === 'failed' || active?.phase === 'changed'}
                <p role="alert">{t(`aliasRevisions.${active.phase}`)}</p>
              {/if}
            {:else}
              <p>
                {label} · {scope || change.completed.includes(stream)
                  ? t('aliasRevisions.completed')
                  : t('aliasRevisions.superseded')}
              </p>
            {/if}
          {/each}
        </li>
      {/each}
    </ol>
    {#if total > 1}
      <nav class="row" aria-label={t('entityAliases.list.pages', { list })}>
        <IconButton
          size="sm"
          label={t('entityAliases.list.previous', { list })}
          disabled={page === 1}
          onclick={() => (selected = page - 1)}
        >
          <ActionIcon name="chevron-left" size={14} />
        </IconButton>
        <PageJump
          {page}
          {total}
          label={t('entityAliases.list.page', { list })}
          onNavigate={(next) => (selected = next)}
        />
        <IconButton
          size="sm"
          label={t('entityAliases.list.next', { list })}
          disabled={page === total}
          onclick={() => (selected = page + 1)}
        >
          <ActionIcon name="chevron-right" size={14} />
        </IconButton>
      </nav>
    {/if}
  {/if}
</details>

<style>
  details,
  .notice {
    min-width: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    overflow-wrap: anywhere;
  }
  summary,
  legend {
    font-weight: 600;
  }
  summary {
    cursor: pointer;
  }
  ol,
  p,
  .notice {
    margin: 0;
  }
  ol {
    padding: 0;
    list-style: none;
  }
  li,
  .notice {
    display: grid;
    gap: var(--space-2);
    padding-block: var(--space-3);
  }
  li + li {
    border-top: 1px solid var(--color-hairline);
  }
  p {
    color: var(--color-text-secondary);
  }
  .notice {
    padding: var(--space-3);
    border: 1px solid var(--color-hairline);
    border-inline-start: 3px solid var(--color-text-secondary);
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
  }
  nav {
    justify-content: flex-end;
  }
</style>
