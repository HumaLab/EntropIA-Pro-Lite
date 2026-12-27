import { beforeEach, describe, expect, it } from 'vitest'
import { parseTemporal } from './entity-temporal'
import { TEMPORAL_EXAMPLES, createAliasGuard } from './entity-typed-ui'
import { locale } from './i18n'

beforeEach(() => locale.set('es'))

describe('createAliasGuard', () => {
  const guard = createAliasGuard([
    { aliasKey: 'ypf s.a.', canonical: 'YPF' },
    { aliasKey: 'capital', canonical: 'Buenos Aires' },
  ])

  it('accepts names no alias uses', () => {
    expect(guard.canonicalProblem('Rosario')).toBeNull()
    expect(guard.variantProblem('Rosario S.F.', 'Rosario')).toBeNull()
  })

  it('accepts more variants for a name that already has some', () => {
    expect(guard.canonicalProblem('YPF')).toBeNull()
    expect(guard.variantProblem('Y.P.F.', 'YPF')).toBeNull()
  })

  it('refuses a canonical name that is an alias, whatever its case and spaces', () => {
    expect(guard.canonicalProblem(' ypf  S.A. ')).toMatch(/ya es un alias de otro nombre/)
  })

  it('refuses a variant that is an alias of another name or has aliases of its own', () => {
    expect(guard.variantProblem('Capital', 'CABA')).toMatch(/ya es un alias de Buenos Aires/)
    expect(guard.variantProblem('ypf', 'Petrolera')).toMatch(/ya se usa como nombre canónico/)
  })

  it('knows the merges already made', () => {
    expect(guard.isMerged('Capital', 'Buenos Aires')).toBe(true)
    expect(guard.variantProblem('Capital', 'Buenos Aires')).toBeNull()
    expect(guard.isMerged('Capital', 'CABA')).toBe(false)
  })
})

describe('TEMPORAL_EXAMPLES', () => {
  it.each(Object.entries(TEMPORAL_EXAMPLES))(
    'the forms of %s are read as such, and the ambiguous one is not',
    (kind, { forms, ambiguous }) => {
      for (const form of forms) expect(parseTemporal(form)?.kind, form).toBe(kind)
      expect(parseTemporal(ambiguous)).toBeNull()
    }
  )
})
