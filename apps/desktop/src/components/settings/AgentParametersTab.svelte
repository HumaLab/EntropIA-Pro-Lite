<script lang="ts">
  /**
   * Solapa «Agente» de Configuración: edita todos los parámetros del motor de
   * investigación (`ParametrosAgente`).
   *
   * Los campos, el orden y los valores por defecto salen de la respuesta del
   * motor (`research_parameters_defaults`): acá no se repite ningún número ni
   * ningún rango. La validación también es del motor: el mensaje que se muestra
   * es el suyo, palabra por palabra, y lo pone `error`.
   */
  import { t } from '$lib/i18n'
  import { agentParameterText, type AgentParametersForm } from '$lib/research'
  import { reasoningHintText, reasoningMenuItems, reasoningValueText } from '$lib/reasoning-menu'
  import { isReasoningChoice, type ReasoningSupport } from '$lib/settings'
  import {
    Button,
    Card,
    Input,
    NumberField,
    SelectTrigger,
    Switch,
    ToolbarMenu,
  } from '@entropia/ui'

  type Props = {
    /** Valores en edición; el contenedor los guarda y valida al guardar. */
    form: AgentParametersForm
    /** Respuesta del motor: qué campos hay y con qué valores por defecto. */
    defaults: Record<string, unknown>
    /** El mensaje exacto del motor cuando el último guardado no validó. */
    error?: string | null
    /**
     * Si el modelo del agente razona (`null` mientras se consulta): decide qué
     * ofrece el selector de `razonamiento` y si se puede tocar.
     */
    reasoningSupport?: ReasoningSupport | null
    /** Vuelve el formulario a los defaults del motor. */
    onrestore?: () => void
  }

  let {
    form = $bindable(),
    defaults,
    error = null,
    reasoningSupport = null,
    onrestore,
  }: Props = $props()

  /** El campo del contrato que se elige con el selector de razonamiento. */
  const REASONING_FIELD = 'razonamiento'

  /** El default del motor para `razonamiento`. */
  const defaultReasoning = $derived.by(() => {
    const value = agentParameterText(defaults[REASONING_FIELD])
    return isReasoningChoice(value) ? value : 'medium'
  })

  /** El valor en edición, leído como elección; uno ilegible vale el default. */
  const reasoning = $derived.by(() => {
    const value = form.values[REASONING_FIELD]
    return isReasoningChoice(value) ? value : defaultReasoning
  })

  /** El campo del contrato que se edita como un tope por perfil de informe. */
  const QUOTA_FIELD = 'max_consultas'

  /**
   * Los campos booleanos del contrato: se editan con un interruptor. En el
   * formulario siguen siendo texto (`'true'`/`'false'`), como todo valor.
   */
  const BOOLEAN_FIELDS = new Set(['paginas_sin_chunks'])

  /**
   * Las secciones y sus campos, con los nombres del contrato JSON del motor.
   * Todos los campos del contrato están acá una vez.
   */
  const SECTIONS: Array<{ title: string; fields: string[] }> = [
    {
      title: 'settings.agentParams.section.model',
      fields: ['max_tokens_salida', 'temperatura', REASONING_FIELD],
    },
    {
      title: 'settings.agentParams.section.network',
      fields: ['timeout_s', 'esperas_reintento_s'],
    },
    {
      title: 'settings.agentParams.section.archive',
      fields: ['lotes_archivo_bytes', 'fragmento_archivo_bytes'],
    },
    {
      title: 'settings.agentParams.section.retrieval',
      fields: [
        'rerank_depth',
        'leg_k',
        'rrf_k',
        'snippet_max',
        'ventana_cita',
        'paginas_sin_chunks',
      ],
    },
    {
      title: 'settings.agentParams.section.questions',
      fields: ['preguntas_minimas', QUOTA_FIELD],
    },
  ]

  const profiles = $derived(Object.keys(form.maxConsultas))

  /**
   * Los rangos del motor (`rangos` en `EntropIA-Agent/src/parametros.rs`) y
   * el paso de cada campo numérico. El paso solo mueve los botones «−»/«+» y
   * las flechas: lo tipeado se acepta si está en rango aunque no caiga en el
   * paso. Todo campo con entrada acá se dibuja con el `NumberField`
   * compartido; cualquier otro escalar sigue siendo texto.
   */
  const RANGES: Record<string, { min: number; max: number; step: number }> = {
    max_tokens_salida: { min: 1024, max: 131_072, step: 1000 },
    temperatura: { min: 0, max: 2, step: 0.1 },
    timeout_s: { min: 1, max: 3600, step: 10 },
    fragmento_archivo_bytes: { min: 200, max: 1_000_000, step: 1000 },
    ventana_cita: { min: 100, max: 100_000, step: 100 },
    preguntas_minimas: { min: 1, max: 8, step: 1 },
    rerank_depth: { min: 1, max: 200, step: 1 },
    leg_k: { min: 1, max: 1000, step: 1 },
    rrf_k: { min: 1, max: 10_000, step: 1 },
    snippet_max: { min: 100, max: 100_000, step: 100 },
    max_consultas: { min: 1, max: 200, step: 1 },
  }

  /** El valor por defecto del motor para un campo, como se lee en el formulario. */
  function defaultText(key: string, profile?: string): string {
    if (key === QUOTA_FIELD) {
      const quotas = defaults[QUOTA_FIELD] as Record<string, unknown> | undefined
      return agentParameterText(profile ? quotas?.[profile] : undefined)
    }
    return agentParameterText(defaults[key])
  }

  /** Un default booleano, dicho en palabras y no como `true`/`false`. */
  function booleanText(value: string): string {
    return t(value === 'true' ? 'settings.agentParams.on' : 'settings.agentParams.off')
  }

  function labelOf(key: string): string {
    return t(`settings.agentParams.label.${key}`)
  }

  function hintOf(key: string): string {
    return t(`settings.agentParams.hint.${key}`)
  }
</script>

<Card>
  <section class="agent-params">
    <div class="agent-params__copy">
      <h2>{t('settings.agentParams.title')}</h2>
      <p>{t('settings.agentParams.description')}</p>
    </div>

    {#if error}
      <p class="surface-message surface-message--error" role="alert">{error}</p>
    {/if}

    {#each SECTIONS as section (section.title)}
      <fieldset class="agent-params__section">
        <legend class="agent-params__legend">{t(section.title)}</legend>
        <div class="agent-params__grid">
          {#each section.fields as key (key)}
            {const range = $derived(RANGES[key])}
            {#if key === QUOTA_FIELD}
              <div class="agent-params__field agent-params__field--wide">
                <span class="agent-params__label">{labelOf(key)}</span>
                <p class="agent-params__hint">{hintOf(key)}</p>
                <div class="agent-params__quotas">
                  {#each profiles as profile (profile)}
                    {const quotaId = $derived(`agent-param-max-consultas-${profile}`)}
                    <div class="agent-params__quota">
                      <label class="agent-params__label number-field-label" for={quotaId}>
                        {profile}
                      </label>
                      <NumberField
                        id={quotaId}
                        min={RANGES[QUOTA_FIELD]?.min}
                        max={RANGES[QUOTA_FIELD]?.max}
                        step={RANGES[QUOTA_FIELD]?.step}
                        bind:value={
                          () => form.maxConsultas[profile] ?? '',
                          (next) =>
                            (form.maxConsultas[profile] =
                              next === null || next === undefined ? '' : String(next))
                        }
                        decrementLabel={t('numberField.decrease')}
                        incrementLabel={t('numberField.increase')}
                      />
                      <p class="agent-params__hint">
                        {t('settings.agentParams.default', {
                          value: defaultText(QUOTA_FIELD, profile),
                        })}
                      </p>
                    </div>
                  {/each}
                </div>
              </div>
            {:else if key === REASONING_FIELD}
              <!-- An engine without the field never sees it: saving it would be refused. -->
              {#if REASONING_FIELD in defaults}
                <div class="agent-params__field">
                  <span class="agent-params__label" id="agent-reasoning-label">{labelOf(key)}</span>
                  <p class="agent-params__hint">{hintOf(key)}</p>
                  <ToolbarMenu
                    label={labelOf(key)}
                    items={reasoningMenuItems(
                      reasoningSupport,
                      reasoning,
                      (choice) => (form.values[REASONING_FIELD] = choice)
                    )}
                  >
                    {#snippet trigger(props, { open })}
                      <SelectTrigger
                        {...props}
                        id="agent-reasoning-value"
                        size="sm"
                        {open}
                        disabled={reasoningSupport === 'none'}
                        label={reasoningValueText(reasoningSupport, reasoning)}
                        aria-labelledby="agent-reasoning-label agent-reasoning-value"
                      />
                    {/snippet}
                  </ToolbarMenu>
                  <p class="agent-params__default">
                    {t('settings.agentParams.default', {
                      value: reasoningValueText(null, defaultReasoning),
                    })}
                  </p>
                  <!-- The field hint above already says what reasoning does; only a
                       model that cannot reason, or could not be checked, needs more. -->
                  {#if reasoningSupport === 'none' || reasoningSupport === 'unknown'}
                    <p class="agent-params__default">{reasoningHintText(reasoningSupport)}</p>
                  {/if}
                </div>
              {/if}
            {:else if BOOLEAN_FIELDS.has(key)}
              <div class="agent-params__field">
                <Switch
                  label={labelOf(key)}
                  description={hintOf(key)}
                  checked={form.values[key] === 'true'}
                  onchange={(checked) => (form.values[key] = checked ? 'true' : 'false')}
                />
                <p class="agent-params__default">
                  {t('settings.agentParams.default', { value: booleanText(defaultText(key)) })}
                </p>
              </div>
            {:else if range}
              <!-- Un numérico del contrato: el stepper compartido con los
                   rangos del motor. El formulario sigue siendo texto: la
                   conversión número↔texto vive en este borde. -->
              <div class="agent-params__field">
                <label class="agent-params__label number-field-label" for="agent-param-{key}">
                  {labelOf(key)}
                </label>
                <p class="agent-params__hint">{hintOf(key)}</p>
                <NumberField
                  id="agent-param-{key}"
                  min={range.min}
                  max={range.max}
                  step={range.step}
                  bind:value={
                    () => form.values[key] ?? '',
                    (next) =>
                      (form.values[key] = next === null || next === undefined ? '' : String(next))
                  }
                  decrementLabel={t('numberField.decrease')}
                  incrementLabel={t('numberField.increase')}
                />
                <p class="agent-params__default">
                  {t('settings.agentParams.default', { value: defaultText(key) })}
                </p>
              </div>
            {:else}
              <!-- Una lista del contrato: sigue siendo texto separado por comas. -->
              <div class="agent-params__field">
                <Input
                  label={labelOf(key)}
                  hint={hintOf(key)}
                  type="text"
                  bind:value={form.values[key]}
                />
                <p class="agent-params__default">
                  {t('settings.agentParams.default', { value: defaultText(key) })}
                </p>
              </div>
            {/if}
          {/each}
        </div>
      </fieldset>
    {/each}

    <div class="agent-params__actions">
      <Button variant="secondary" size="sm" onclick={() => onrestore?.()}>
        {t('settings.agentParams.restoreDefaults')}
      </Button>
    </div>
  </section>
</Card>

<style>
  .agent-params {
    display: flex;
    flex-direction: column;
    gap: var(--space-5);
    padding: var(--space-5);
  }

  .agent-params__copy {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .agent-params__copy h2 {
    margin: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-lg);
    color: var(--color-text-primary);
  }

  .agent-params__copy p {
    margin: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-sm);
    color: var(--color-text-secondary);
  }

  .agent-params__section {
    margin: 0;
    padding: var(--space-4) 0 0;
    border: 0;
    border-top: 1px solid var(--color-hairline);
  }

  .agent-params__legend {
    padding: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    letter-spacing: var(--letter-spacing-caps);
    text-transform: uppercase;
    color: var(--color-text-muted);
  }

  .agent-params__grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: var(--space-4);
    margin-top: var(--space-4);
    align-items: start;
  }

  .agent-params__field {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .agent-params__field--wide {
    grid-column: 1 / -1;
  }

  .agent-params__label {
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    font-weight: var(--font-weight-medium);
    color: var(--color-text-secondary);
  }

  .agent-params__hint {
    margin: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    color: var(--color-text-secondary);
  }

  .agent-params__default {
    margin: 0;
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    color: var(--color-text-muted);
  }

  .agent-params__quotas {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(180px, 1fr));
    gap: var(--space-3);
  }

  .agent-params__quota {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .agent-params__actions {
    display: flex;
    justify-content: flex-end;
  }
</style>
