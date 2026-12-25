<script lang="ts">
  /**
   * The owner's answer to paid work an external assistant asked for (D3).
   *
   * An assistant can only ask; this dialog is the one place where the request
   * runs, and only on "Aprobar" (or "Borrar" for the two delete kinds). The
   * initial focus is on "Rechazar", Escape rejects and a click outside does
   * nothing, so a stray key never spends or deletes. The backend binds each
   * request to the job revision (or the exact corpus set) the assistant saw and
   * runs it at most once; this component only shows the queue and sends the
   * answer.
   */
  import { onMount } from 'svelte'
  import { listen, type UnlistenFn } from '@tauri-apps/api/event'
  import { Button, ConfirmDialog, portal } from '@entropia/ui'
  import { formatDateTime, formatNumber } from '$lib/i18n'
  import {
    AGENT_APPROVALS_CHANGED_EVENT,
    agentApprovalDecide,
    agentApprovalsPending,
    type AgentApproval,
    type AgentDeleteImpact,
  } from '$lib/agent-access'

  let pending = $state<AgentApproval[]>([])
  let busy = $state(false)
  let notice = $state<string | null>(null)
  let destroyed = false

  const current = $derived(pending[0] ?? null)
  /** Requests from the in-app help (client `in-app-help`, D12) are the owner's
   * own assistant, not an external one: the copy says so. */
  const isInAppHelp = $derived(current?.clientId === 'in-app-help')
  const deleting = $derived(
    current?.action.kind === 'delete_items' || current?.action.kind === 'delete_collection'
  )
  const opening = $derived(current?.action.kind === 'open_page' ? current.action : null)
  const researching = $derived(current?.action.kind === 'research_start' ? current.action : null)

  const OPERATION_LABELS: Record<string, string> = {
    ocr: 'OCR',
    embeddings: 'Embeddings',
    ner: 'Entidades',
    triples: 'Tripletas',
    replace_text: 'Reemplazar texto',
    import_files: 'Importar archivos',
    delete_items: 'Borrar documentos',
    delete_collection: 'Borrar una colección',
    navegador_open: 'Abrir en el Navegador',
    research_start: 'Investigación',
  }

  function operationLabel(operation: string): string {
    if (operation.startsWith('schema:')) return `Esquema ${operation.slice('schema:'.length)}`
    return OPERATION_LABELS[operation] ?? operation
  }

  function actionVerb(approval: AgentApproval): string {
    switch (approval.action.kind) {
      case 'start':
        return 'empezar un procesamiento'
      case 'resume':
        return 'reanudar un procesamiento'
      case 'retry':
        return approval.action.failed_only
          ? 'reintentar las tareas fallidas de un procesamiento'
          : 'reintentar una tarea de un procesamiento'
      case 'replace_text':
        return 'reemplazar el texto de una página'
      case 'import_files':
        return 'importar archivos a una colección'
      case 'delete_items':
        return `borrar ${approval.files} ${approval.files === 1 ? 'documento' : 'documentos'}`
      case 'delete_collection':
        return 'borrar una colección'
      case 'open_page':
        return approval.action.url ? 'abrir una página en el Navegador' : 'buscar en el Navegador'
      case 'research_start':
        return 'iniciar una investigación'
    }
  }

  /** What the person loses, in one sentence, without the zero counts. */
  function impactSentence(impact: AgentDeleteImpact | null): string {
    if (!impact) return ''
    const counts: string[] = []
    const add = (count: number, one: string, many: string) => {
      if (count > 0) counts.push(`${count} ${count === 1 ? one : many}`)
    }
    add(impact.documents, 'documento', 'documentos')
    add(impact.pages, 'página', 'páginas')
    add(impact.notes, 'nota', 'notas')
    add(impact.annotations, 'anotación', 'anotaciones')
    if (counts.length === 0) return 'No se pierde contenido: la colección está vacía.'
    const recognized = impact.documentsWithText > 0 ? ' y su texto reconocido' : ''
    return `Se pierden: ${counts.join(', ')}${recognized}.`
  }

  /** Titles the backend did not list because the request was larger. */
  function hiddenTitles(approval: AgentApproval): number {
    return Math.max(0, approval.files - (approval.documentTitles?.length ?? 0))
  }

  /** A file size the way people read it. */
  function sizeLabel(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`
    if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)} KB`
    return `${formatNumber(bytes / (1024 * 1024), { maximumFractionDigits: 1 })} MB`
  }

  function expiresLabel(approval: AgentApproval): string {
    const time = formatDateTime(approval.expiresAt, {
      hour: '2-digit',
      minute: '2-digit',
    })
    return `Si no respondés, el pedido vence a las ${time} y no se ejecuta.`
  }

  /** One sentence for an answer the backend refused. */
  function refusal(error: unknown): string {
    const text = String(error)
    if (text.includes('approval_expired')) {
      return 'El pedido venció antes de que respondieras; no se ejecutó nada.'
    }
    if (text.includes('approval_used')) return 'Ese pedido ya estaba respondido.'
    return `No se pudo responder el pedido: ${text}`
  }

  async function refresh() {
    try {
      const next = await agentApprovalsPending()
      if (!destroyed) pending = Array.isArray(next) ? next : []
    } catch (error) {
      console.error('[AgentApprovalDialog] could not read approvals:', error)
    }
  }

  async function decide(approve: boolean) {
    const approval = current
    if (!approval || busy) return
    busy = true
    notice = null
    try {
      const decided = await agentApprovalDecide(approval.id, approve)
      if (decided?.status === 'failed') {
        notice = decided.failure ?? 'La acción aprobada no se pudo ejecutar; no se ejecutó nada.'
      }
    } catch (error) {
      notice = refusal(error)
    } finally {
      busy = false
      await refresh()
    }
  }

  // A request nobody answers expires in the backend; read again at that moment
  // so the dialog never offers one that can no longer run.
  $effect(() => {
    const approval = current
    if (!approval) return
    const timer = setTimeout(
      () => void refresh(),
      Math.max(0, approval.expiresAt - Date.now()) + 500
    )
    return () => clearTimeout(timer)
  })

  onMount(() => {
    let unlisten: UnlistenFn | null = null
    void listen(AGENT_APPROVALS_CHANGED_EVENT, () => void refresh()).then((stop) => {
      if (destroyed) stop()
      else unlisten = stop
    })
    void refresh()
    return () => {
      destroyed = true
      unlisten?.()
    }
  })
</script>

{#if current}
  <ConfirmDialog
    title="{current.clientName} pide {actionVerb(current)}"
    titleId="agent-approval-title"
    message={opening
      ? isInAppHelp
        ? 'La ayuda dentro de EntropIA lo pidió. Revisá la dirección antes de abrirla.'
        : 'Lo pidió un asistente externo conectado a EntropIA. Revisá la dirección antes de abrirla.'
      : researching
        ? isInAppHelp
          ? 'La ayuda dentro de EntropIA lo pidió. Revisá la pregunta y el presupuesto antes de aprobar.'
          : 'Lo pidió un asistente externo conectado a EntropIA. Revisá la pregunta y el presupuesto antes de aprobar.'
        : deleting
          ? isInAppHelp
            ? 'La ayuda dentro de EntropIA lo pidió. Revisá qué se va a borrar antes de aprobar.'
            : 'Lo pidió un asistente externo conectado a EntropIA. Revisá qué se va a borrar antes de aprobar.'
          : isInAppHelp
            ? 'La ayuda dentro de EntropIA lo pidió. Revisá qué va a procesar antes de aprobar.'
            : 'Lo pidió un asistente externo conectado a EntropIA. Revisá qué va a procesar antes de aprobar.'}
    cancelLabel="Rechazar"
    confirmLabel={deleting ? 'Borrar' : opening ? 'Abrir' : 'Aprobar'}
    variant={deleting ? 'destructive' : 'default'}
    confirming={busy}
    cancelDisabled={busy}
    dismissOnOverlay={false}
    oncancel={() => void decide(false)}
    onconfirm={() => void decide(true)}
  >
    {#if opening}
      <dl class="agent-approval__facts">
        {#if opening.url}
          <dt>Dirección</dt>
          <dd>{opening.url}</dd>
        {:else}
          <dt>Búsqueda</dt>
          <dd>{opening.query ?? ''}</dd>
        {/if}
        <dt>Dónde</dt>
        <dd>{opening.new_tab ? 'En una solapa nueva' : 'En la solapa activa'}</dd>
      </dl>
      <p class="agent-approval__note">
        No cambia nada de tu archivo: el Navegador la abre como si escribieras la dirección.
      </p>
    {:else if researching}
      <dl class="agent-approval__facts">
        <dt>Pregunta</dt>
        <dd>{researching.question}</dd>
        <dt>{researching.alcance === 'biblioteca' ? 'Bibliotecas' : 'Colecciones'}</dt>
        <dd>{current.collections.length > 0 ? current.collections.join(', ') : '—'}</dd>
        <dt>Presupuesto</dt>
        <dd>
          hasta {researching.max_llm_calls} llamadas LLM{#if researching.max_cost_cents !== null}
            · máx. USD {formatNumber(researching.max_cost_cents / 100, {
              minimumFractionDigits: 2,
              maximumFractionDigits: 2,
            })}{/if}
        </dd>
        <dt>Modalidad</dt>
        <dd>{researching.modalidad}</dd>
      </dl>
      <p class="agent-approval__note">
        La investigación hace llamadas pagas a tu proveedor de IA y se detiene para que respondas
        preguntas y apruebes el plan antes de redactar el informe.
      </p>
    {:else if deleting}
      <dl class="agent-approval__facts">
        <dt>Colecciones</dt>
        <dd>{current.collections.length > 0 ? current.collections.join(', ') : '—'}</dd>
        <dt>Documentos</dt>
        <dd>{current.files} {current.files === 1 ? 'documento' : 'documentos'}</dd>
      </dl>
      {#if current.documentTitles && current.documentTitles.length > 0}
        <p class="agent-approval__label">Se van a borrar</p>
        <ul class="agent-approval__files">
          {#each current.documentTitles as title, index (index)}
            <li>{title}</li>
          {/each}
          {#if hiddenTitles(current) > 0}
            <li class="agent-approval__size">y {hiddenTitles(current)} más</li>
          {/if}
        </ul>
      {/if}
      <p class="agent-approval__note">{impactSentence(current.deleteImpact)}</p>
      <p class="agent-approval__note agent-approval__danger">
        No se puede deshacer y se borra en todos tus equipos.
      </p>
    {:else}
      <dl class="agent-approval__facts">
        <dt>Operaciones</dt>
        <dd>{current.operations.map(operationLabel).join(', ')}</dd>
        <dt>Colecciones</dt>
        <dd>{current.collections.length > 0 ? current.collections.join(', ') : '—'}</dd>
        <dt>Alcance</dt>
        <dd>{current.files} {current.files === 1 ? 'archivo' : 'archivos'}</dd>
      </dl>
    {/if}
    {#if current.action.kind === 'import_files'}
      {#if current.importFiles && current.importFiles.length > 0}
        <p class="agent-approval__label">Archivos</p>
        <ul class="agent-approval__files">
          {#each current.importFiles as file (file.relativePath ?? file.name)}
            <li>
              {file.relativePath ?? file.name}
              <span class="agent-approval__size">{sizeLabel(file.sizeBytes)}</span>
            </li>
          {/each}
        </ul>
      {/if}
      <p class="agent-approval__note">
        No gasta. Cada archivo pasa a ser un documento de la colección; los PDF se dividen en
        páginas. Un archivo que cambie o que ya esté en la colección se saltea.
      </p>
    {:else if current.action.kind === 'replace_text'}
      {#if current.preview}
        <p class="agent-approval__label">Texto propuesto (comienzo)</p>
        <blockquote class="agent-approval__preview">{current.preview}</blockquote>
      {/if}
      <p class="agent-approval__note">
        No gasta. El texto actual queda guardado y «Restaurar original», en la vista del documento,
        lo deshace. Si la página cambia antes de que respondas, no se aplica.
      </p>
    {:else if !deleting && !opening && !researching}
      <p class="agent-approval__note">
        Este procesamiento puede usar proveedores pagos. Lo que ya está procesado, o compartido
        desde otro equipo, no se vuelve a pagar.
      </p>
      {#if current.operations.includes('ocr') && !current.operations.includes('embeddings')}
        <!-- Every committed OCR admits a repair embedding (lib.rs processing_commit_observer). -->
        <p class="agent-approval__note">
          Después del OCR, EntropIA calcula los embeddings de cada página reconocida con el
          proveedor configurado, lo que también puede tener costo.
        </p>
      {/if}
    {/if}
    <p class="agent-approval__note">{expiresLabel(current)}</p>
    {#if pending.length > 1}
      <p class="agent-approval__note">
        {pending.length - 1}
        {pending.length - 1 === 1 ? 'pedido más esperando' : 'pedidos más esperando'}.
      </p>
    {/if}
  </ConfirmDialog>
{/if}

{#if notice}
  <div class="agent-approval__notice" role="alert" {@attach portal}>
    <span>{notice}</span>
    <Button variant="link" onclick={() => (notice = null)}>Cerrar</Button>
  </div>
{/if}

<style>
  .agent-approval__facts {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: var(--space-1) var(--space-3);
    margin: var(--space-2) 0;
    font-size: var(--font-size-sm);
  }

  .agent-approval__facts dt {
    color: var(--color-text-secondary);
  }

  .agent-approval__facts dd {
    margin: 0;
    color: var(--color-text-primary);
    overflow-wrap: anywhere;
  }

  .agent-approval__note {
    margin: var(--space-1) 0 0;
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .agent-approval__danger {
    color: var(--color-danger);
  }

  .agent-approval__label {
    margin: var(--space-2) 0 var(--space-1);
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .agent-approval__preview {
    max-height: 9em;
    margin: 0;
    padding: var(--space-2) var(--space-3);
    overflow: auto;
    border-left: 2px solid var(--color-hairline);
    color: var(--color-text-primary);
    font-size: var(--font-size-sm);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .agent-approval__files {
    max-height: 9em;
    margin: 0;
    padding-left: var(--space-4);
    overflow: auto;
    color: var(--color-text-primary);
    font-size: var(--font-size-sm);
    overflow-wrap: anywhere;
  }

  .agent-approval__size {
    color: var(--color-text-secondary);
    font-size: var(--font-size-xs);
  }

  .agent-approval__notice {
    position: fixed;
    right: var(--space-4);
    bottom: var(--space-4);
    z-index: var(--z-dialog-nested);
    display: flex;
    align-items: center;
    gap: var(--space-3);
    max-width: 420px;
    padding: var(--space-2) var(--space-3);
    border: 1px solid color-mix(in srgb, var(--color-danger) 32%, var(--color-hairline));
    border-radius: var(--radius-md);
    background: var(--color-surface-elevated);
    color: var(--color-text-primary);
    font-size: var(--font-size-sm);
    box-shadow: var(--shadow-surface);
  }
</style>
