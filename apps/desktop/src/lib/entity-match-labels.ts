/**
 * Strings of the scored suggestions in Configuración → Alias, in every language
 * of the app. Read through the locale rune, so a template that calls
 * {@link matchLabel} follows a change of language.
 */
import type { Locale } from './i18n'
import { localeState } from './locale-state.svelte'

const es = {
  score: 'Puntaje {score}',
  scoreAria: 'Puntaje {score}: {name} como variante de {canonical}',
  veto: 'Queda fuera: sus épocas son incompatibles.',
  manualVeto:
    '«{name}» no puede ser {canonical}: hay {years} años entre sus actividades conocidas.',
  rivals: 'Queda fuera por ahora: también podría ser {names}.',
  conflict: 'Queda fuera: no parece la misma persona que {names}.',
  confirm: 'Es {canonical}',
  confirmAria: 'Incluir {name}: es {canonical}',
  homonymVariant: 'Queda fuera: en los nombres de referencia hay {count} personas con este nombre.',
  homonymCanonical:
    'No se puede aceptar: en los nombres de referencia hay {count} personas llamadas «{name}». Cambiá sus nombres para distinguirlas o elegí otro canónico.',
  crossType:
    'No se puede aceptar: alguna variante también figura en el archivo como otro tipo de entidad, y el alias la cambiaría también ahí, o el nombre canónico solo figura como otro tipo. Quitá esa variante, elegí otro canónico o corregí el tipo.',
  saveError: 'No se pudo guardar el cambio. La sugerencia sigue como estaba: {error}',
  stateError:
    'No se pudieron leer los nombres de referencia ni los descartes, así que no se muestran sugerencias: {error}',
  settingsError:
    'No se pudieron leer tus criterios de coincidencia. Se usan los iniciales hasta que los guardes de nuevo: {error}',
  contextError:
    'No se pudo leer el contexto de los nombres. El puntaje no tiene en cuenta relaciones, lugares ni documentos.',
  retry: 'Reintentar',
}

export type MatchLabelKey = keyof typeof es

const en: Record<MatchLabelKey, string> = {
  score: 'Score {score}',
  scoreAria: 'Score {score}: {name} as a variant of {canonical}',
  veto: 'Left out: their periods are incompatible.',
  manualVeto:
    '“{name}” cannot be {canonical}: there are {years} years between their known activity.',
  rivals: 'Left out for now: it could also be {names}.',
  conflict: 'Left out: it does not seem to be the same person as {names}.',
  confirm: 'It is {canonical}',
  confirmAria: 'Include {name}: it is {canonical}',
  homonymVariant: 'Left out: the reference names have {count} people with this name.',
  homonymCanonical:
    'It cannot be accepted: the reference names have {count} people called “{name}”. Change their names to tell them apart, or choose another canonical name.',
  crossType:
    'It cannot be accepted: a variant is also in the archive as another type of entity, and the alias would change it there too, or the canonical name is there only as another type. Remove that variant, choose another canonical name or correct the type.',
  saveError: 'Could not save the change. The suggestion stays as it was: {error}',
  stateError:
    'Could not read the reference names and discarded matches, so no suggestions are shown: {error}',
  settingsError:
    'Could not read your matching criteria. The initial ones are used until you save them again: {error}',
  contextError:
    'Could not read the context of the names. The score ignores relationships, places and documents.',
  retry: 'Retry',
}

const fr: Record<MatchLabelKey, string> = {
  score: 'Score {score}',
  scoreAria: 'Score {score} : {name} comme variante de {canonical}',
  veto: 'Exclu : leurs époques sont incompatibles.',
  manualVeto:
    '« {name} » ne peut pas être {canonical} : {years} ans séparent leurs activités connues.',
  rivals: 'Exclu pour l’instant : il pourrait aussi s’agir de {names}.',
  conflict: 'Exclu : il ne semble pas s’agir de la même personne que {names}.',
  confirm: 'C’est {canonical}',
  confirmAria: 'Inclure {name} : c’est {canonical}',
  homonymVariant: 'Exclu : les noms de référence comptent {count} personnes portant ce nom.',
  homonymCanonical:
    'Impossible d’accepter : les noms de référence comptent {count} personnes appelées « {name} ». Modifiez leurs noms pour les distinguer ou choisissez un autre nom canonique.',
  crossType:
    'Impossible d’accepter : une variante figure aussi dans l’archive comme un autre type d’entité, et l’alias la modifierait là aussi, ou le nom canonique n’y figure que comme un autre type. Retirez cette variante, choisissez un autre nom canonique ou corrigez le type.',
  saveError: 'Impossible d’enregistrer la modification. La suggestion reste inchangée : {error}',
  stateError:
    'Impossible de lire les noms de référence et les associations écartées ; aucune suggestion n’est affichée : {error}',
  settingsError:
    'Impossible de lire vos critères de correspondance. Les critères initiaux sont utilisés jusqu’au prochain enregistrement : {error}',
  contextError:
    'Impossible de lire le contexte des noms. Le score ignore les relations, les lieux et les documents.',
  retry: 'Réessayer',
}

const pt: Record<MatchLabelKey, string> = {
  score: 'Pontuação {score}',
  scoreAria: 'Pontuação {score}: {name} como variante de {canonical}',
  veto: 'Fica de fora: as épocas são incompatíveis.',
  manualVeto: '“{name}” não pode ser {canonical}: há {years} anos entre as atividades conhecidas.',
  rivals: 'Fica de fora por enquanto: também poderia ser {names}.',
  conflict: 'Fica de fora: não parece ser a mesma pessoa que {names}.',
  confirm: 'É {canonical}',
  confirmAria: 'Incluir {name}: é {canonical}',
  homonymVariant: 'Fica de fora: há {count} pessoas com este nome nos nomes de referência.',
  homonymCanonical:
    'Não é possível aceitar: há {count} pessoas chamadas “{name}” nos nomes de referência. Altere os nomes para diferenciá-las ou escolha outro nome canônico.',
  crossType:
    'Não é possível aceitar: uma variante também está no arquivo como outro tipo de entidade, e o alias a alteraria ali também, ou o nome canônico só aparece como outro tipo. Retire essa variante, escolha outro nome canônico ou corrija o tipo.',
  saveError: 'Não foi possível salvar a alteração. A sugestão continua como estava: {error}',
  stateError:
    'Não foi possível ler os nomes de referência nem os descartes, por isso não há sugestões: {error}',
  settingsError:
    'Não foi possível ler seus critérios de correspondência. Os iniciais são usados até você salvá-los de novo: {error}',
  contextError:
    'Não foi possível ler o contexto dos nomes. A pontuação ignora relações, lugares e documentos.',
  retry: 'Tentar novamente',
}

const LABELS: Record<Locale, Record<MatchLabelKey, string>> = { es, en, fr, pt }

export function matchLabel(
  key: MatchLabelKey,
  params: Record<string, string | number> = {}
): string {
  const labels = LABELS[localeState.current as Locale] ?? es
  return labels[key].replace(/\{(\w+)\}/g, (hole, name: string) => String(params[name] ?? hole))
}
