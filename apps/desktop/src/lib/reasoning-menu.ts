/**
 * The reasoning picker shared by Model Params, the research chat (RAG Params)
 * and the research agent tab: which choices it offers for what the model
 * supports, how the current value reads, and the hint under it.
 */
import type { ToolbarMenuItem } from '@entropia/ui'
import { t } from './i18n'
import type { ReasoningChoice, ReasoningSupport } from './settings'

const REASONING_LEVELS: ReasoningChoice[] = ['low', 'medium', 'high']

function reasoningChoiceLabel(choice: ReasoningChoice, support: ReasoningSupport | null) {
  if (support === 'toggle' && REASONING_LEVELS.includes(choice)) {
    return t('settings.modelParams.reasoning.on')
  }
  const labels: Record<ReasoningChoice, string> = {
    model: t('settings.modelParams.reasoning.model'),
    none: t('settings.modelParams.reasoning.none'),
    low: t('settings.modelParams.reasoning.low'),
    medium: t('settings.modelParams.reasoning.medium'),
    high: t('settings.modelParams.reasoning.high'),
  }
  return labels[choice]
}

export function reasoningMenuItems(
  support: ReasoningSupport | null,
  current: ReasoningChoice,
  choose: (choice: ReasoningChoice) => void
): ToolbarMenuItem[] {
  // An on/off model is turned on with any level; `medium` stands for "on".
  const choices: ReasoningChoice[] =
    support === 'toggle' ? ['model', 'none', 'medium'] : ['model', 'none', ...REASONING_LEVELS]
  return choices.map((choice) => ({
    kind: 'radio',
    id: choice,
    label: reasoningChoiceLabel(choice, support),
    checked:
      support === 'toggle' && choice === 'medium'
        ? REASONING_LEVELS.includes(current)
        : current === choice,
    onselect: () => choose(choice),
  }))
}

export function reasoningValueText(support: ReasoningSupport | null, current: ReasoningChoice) {
  if (support === 'none') return t('settings.modelParams.reasoning.unsupported')
  return reasoningChoiceLabel(current, support)
}

export function reasoningHintText(support: ReasoningSupport | null) {
  switch (support) {
    case null:
      return t('settings.modelParams.reasoning.checking')
    case 'none':
      return t('settings.modelParams.reasoning.hintNone')
    case 'toggle':
      return t('settings.modelParams.reasoning.hintToggle')
    case 'unknown':
      return t('settings.modelParams.reasoning.hintUnknown')
    default:
      return t('settings.modelParams.reasoning.hintLevels')
  }
}
