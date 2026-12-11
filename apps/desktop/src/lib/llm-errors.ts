/**
 * Remote-LLM routing failures (ENT-004b). The backend resolver
 * (`src-tauri/src/llm/route.rs`) fails loudly instead of silently falling
 * back to another provider, and every code travels up front in the message
 * (`"<code>: <detail>"`), so the frontend matches on the code and shows a
 * translated sentence. Identity is the code string, never the detail text.
 */

/** The flow points at a provider that was switched off in settings. */
export const PROVIDER_DISABLED = 'provider_disabled'
/** The flow points at a provider that cannot run here: an explicit `custom`
 * pin with no usable URL, or `local` without the local-ml engine. */
export const PROVIDER_UNAVAILABLE = 'provider_unavailable'
/** The provider is up but the flow names no model in its slot. */
export const NO_MODEL_FOR_PROVIDER = 'no_model_for_provider'
/** The custom-server URL is set but unusable. */
export const INVALID_CUSTOM_SERVER = 'invalid_custom_server'
/** The OpenRouter route needs the API key and none is stored. */
export const OPENROUTER_KEY_MISSING = 'openrouter_key_missing'

const KNOWN_CODES = [
  PROVIDER_DISABLED,
  PROVIDER_UNAVAILABLE,
  NO_MODEL_FOR_PROVIDER,
  INVALID_CUSTOM_SERVER,
  OPENROUTER_KEY_MISSING,
] as const

/** The routing code carried by a backend rejection, if it carries one. */
export function llmErrorCode(error: unknown): string | null {
  const text = error instanceof Error ? error.message : typeof error === 'string' ? error : null
  if (!text) return null
  for (const code of KNOWN_CODES) {
    if (text.includes(code)) return code
  }
  return null
}

/**
 * What to show for a remote-LLM failure: the translated sentence for a
 * known routing code, the backend message otherwise (the same contract as
 * `describeBackendError` in `$lib/research`). `translate` is the `t`
 * function from `$lib/i18n`.
 */
export function describeLlmError(
  error: unknown,
  translate: (key: string) => string,
  fallback: () => string
): string {
  const code = llmErrorCode(error)
  if (code) return translate(`settings.providerError.${code}`)
  if (error instanceof Error && error.message.trim()) return error.message
  if (typeof error === 'string' && error.trim()) return error
  return fallback()
}
