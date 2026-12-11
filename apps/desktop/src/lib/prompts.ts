/**
 * Writing-agent prompts (Escritura › Agente), editable in Configuración › Prompts.
 *
 * Mirrors `src-tauri/src/writing/agent_prompt.rs`: the same settings keys,
 * the same install defaults and the same non-editable output contract. Stored
 * through the same settings API as the OCR/summary/NER/triplets prompts
 * (`settingsGetMany` / `settingsSet` with `prompt_*` keys); empty or
 * whitespace reads as the default, exactly like `non_empty_setting` in
 * `llm::generation`.
 */

export type WritingAgentActionId =
  | 'fix_spelling'
  | 'review_wording'
  | 'improve_clarity'
  | 'improve_argument'
  | 'shorten'
  | 'expand'
  | 'summarise'
  | 'rephrase'
  | 'detect_repetition'
  | 'detect_contradiction'
  | 'recall_notes'
  | 'find_evidence'
  | 'find_counter_evidence'
  | 'find_counterexamples'

/** The 14 actions in agent-tab order (§14.1). */
export const WRITING_AGENT_ACTION_IDS: WritingAgentActionId[] = [
  'fix_spelling',
  'review_wording',
  'improve_clarity',
  'improve_argument',
  'shorten',
  'expand',
  'summarise',
  'rephrase',
  'detect_repetition',
  'detect_contradiction',
  'recall_notes',
  'find_evidence',
  'find_counter_evidence',
  'find_counterexamples',
]

/** Settings key of the editable rules part. Mirrors `RULES_KEY` in Rust. */
export const WRITING_AGENT_RULES_KEY = 'prompt_writing_agent_rules'

/** Settings key per action. Mirrors `action_prompt_key` in Rust. */
export const WRITING_AGENT_ACTION_KEYS: Record<WritingAgentActionId, string> = {
  fix_spelling: 'prompt_writing_agent_fix_spelling',
  review_wording: 'prompt_writing_agent_review_wording',
  improve_clarity: 'prompt_writing_agent_improve_clarity',
  improve_argument: 'prompt_writing_agent_improve_argument',
  shorten: 'prompt_writing_agent_shorten',
  expand: 'prompt_writing_agent_expand',
  summarise: 'prompt_writing_agent_summarise',
  rephrase: 'prompt_writing_agent_rephrase',
  detect_repetition: 'prompt_writing_agent_detect_repetition',
  detect_contradiction: 'prompt_writing_agent_detect_contradiction',
  recall_notes: 'prompt_writing_agent_recall_notes',
  find_evidence: 'prompt_writing_agent_find_evidence',
  find_counter_evidence: 'prompt_writing_agent_find_counter_evidence',
  find_counterexamples: 'prompt_writing_agent_find_counterexamples',
}

/** Every writing-agent prompt key (rules + 14 actions). */
export const WRITING_AGENT_PROMPT_KEYS: string[] = [
  WRITING_AGENT_RULES_KEY,
  ...WRITING_AGENT_ACTION_IDS.map((id) => WRITING_AGENT_ACTION_KEYS[id]),
]

/** The editable rules default. Mirrors `DEFAULT_RULES` in Rust. */
export const DEFAULT_WRITING_AGENT_RULES =
  'Sos un asistente de escritura académica. Escribís una PROPUESTA que una persona va a leer y aceptar o rechazar: nunca reemplazás el texto por tu cuenta.\n\nReglas:\n- Trabajá solo sobre el pasaje señalado. El resto del artículo no te fue dado.\n- No inventes citas, fuentes, datos ni fechas. Si una afirmación necesita una fuente que no recibiste, decilo en la justificación en vez de suponerla.\n- Respondé en el mismo idioma del pasaje.'

/** The NON-editable output contract, always appended by code. */
export const WRITING_AGENT_OUTPUT_FORMAT =
  '- Devolvé JSON con esta forma exacta, sin texto alrededor:\n  {"texto": "<el texto propuesto>", "justificacion": "<una o dos oraciones>"}'

/** Install defaults per action. Mirrors `default_instruction` in Rust. */
export const DEFAULT_WRITING_AGENT_INSTRUCTIONS: Record<WritingAgentActionId, string> = {
  fix_spelling: 'Corregí la ortografía y la gramática. No cambies el estilo ni el contenido.',
  review_wording: 'Revisá la redacción: mejorá lo que suene torpe, sin alterar lo que se afirma.',
  improve_clarity: 'Hacé el texto más claro. No agregues información que no esté.',
  improve_argument:
    'Mejorá la articulación del argumento con lo que ya se dice. No agregues afirmaciones nuevas.',
  shorten: 'Acortá el texto conservando todo lo que afirma.',
  expand:
    'Desarrollá el texto a partir de lo que ya dice y de la evidencia dada. No inventes datos.',
  summarise: 'Resumí el texto.',
  rephrase: 'Reformulá el texto diciendo lo mismo de otra manera.',
  detect_repetition: 'Señalá las reiteraciones y proponé una versión sin ellas.',
  detect_contradiction:
    'Señalá contradicciones internas y proponé una versión que las resuelva, o explicá por qué no se puede sin más información.',
  recall_notes: 'Relacioná este pasaje con las notas dadas.',
  find_evidence: 'Proponé cómo sostener esta afirmación con la evidencia dada, citándola.',
  find_counter_evidence: 'Señalá qué evidencia dada tensiona esta afirmación.',
  find_counterexamples: 'Señalá contraejemplos presentes en la evidencia dada.',
}

/** Settings key for one writing-agent prompt (rules or action). */
export function writingAgentPromptKey(id: WritingAgentActionId | 'rules'): string {
  if (id === 'rules') return WRITING_AGENT_RULES_KEY
  return WRITING_AGENT_ACTION_KEYS[id]
}

/** Default text for one writing-agent prompt (rules or action). */
export function defaultWritingAgentPrompt(id: WritingAgentActionId | 'rules'): string {
  if (id === 'rules') return DEFAULT_WRITING_AGENT_RULES
  return DEFAULT_WRITING_AGENT_INSTRUCTIONS[id]
}
