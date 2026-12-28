import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import { expect, it, vi } from 'vitest'
import { createAliasGuard } from '$lib/entity-typed-ui'
import { locale } from '$lib/i18n'
import EntityTypedGroup from './EntityTypedGroup.svelte'

vi.mock('$lib/entity-typed-store', () => ({
  loadCollisionCheck: async () => (name: string) => name === 'Empresa 238',
}))

it('counts only mergeable names for bulk acceptance and reveals every individual action', async () => {
  locale.set('es')
  const canonical = 'Empresa'
  const variants = Array.from({ length: 239 }, (_, i) => `Empresa ${i + 1}`)
  const onaccept = vi.fn()
  render(EntityTypedGroup, {
    kind: 'organization',
    group: { canonical, variants, mentions: 1, totalMentions: 240 },
    guard: createAliasGuard([]),
    busy: false,
    accepting: false,
    onaccept,
    ondiscard: vi.fn(),
    ondiscardname: vi.fn(),
  })
  expect(screen.getAllByRole('listitem')).toHaveLength(10)
  const accept = await screen.findByRole('button', {
    name: /Aceptar la sugerencia Empresa.*238 variantes/,
  })
  await waitFor(() => expect(accept).toBeEnabled())
  expect(accept).toHaveTextContent('238 variantes')
  await fireEvent.click(accept)
  expect(onaccept).toHaveBeenCalledExactlyOnceWith(
    canonical,
    variants.filter((n) => n !== 'Empresa 238')
  )
  for (let i = 10; i < variants.length; i += 10) {
    await fireEvent.click(screen.getByText(/^Mostrar más/))
  }
  expect(screen.queryByText(/^Mostrar más/)).toBeNull()
  expect(document.activeElement).toHaveAccessibleName('Unir Empresa 231 a Empresa')
  await fireEvent.click(screen.getByRole('button', { name: 'Unir Empresa 239 a Empresa' }))
  expect(onaccept).toHaveBeenLastCalledWith(canonical, ['Empresa 239'])
})
