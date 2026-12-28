import { afterEach, describe, expect, it } from 'vitest'
import { execFileSync, spawnSync } from 'node:child_process'
import {
  cpSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const desktopRoot = resolve(here, '../..')
const script = resolve(desktopRoot, 'scripts/build-help-screen-map.mjs')
const mapPath = resolve(desktopRoot, '../../manual/manual-usuario/mapa-de-pantallas.md')

const readMap = (): string => readFileSync(mapPath, 'utf-8')

describe('mapa de pantallas (S11, D8)', () => {
  it('el mapa comprometido está al día con el generador (--check)', () => {
    // D8: como version:check, el mapa se genera desde el código y el test
    // falla cuando está desactualizado. El script sale 1 si difiere.
    execFileSync(process.execPath, [script, '--check'], { stdio: 'pipe' })
  })

  it('contiene etiquetas conocidas por su nombre real en español', () => {
    const map = readMap()
    // nav.help
    expect(map).toContain('«Ayuda»')
    // settings.save + item.*SaveTitle
    expect(map).toContain('«Guardar cambios»')
    // nav.settings / settings.title
    expect(map).toContain('«Configuración»')
    // Nombres de las pestañas de Configuración (SettingsView.svelte).
    for (const tab of ['APIs remotas', 'Sincronización', 'Asistentes', 'Lotes', 'Copias']) {
      expect(map).toContain(`«${tab}»`)
    }
  })

  it('no deja escapar etiquetas solo-inglesas', () => {
    const map = readMap()
    // help.openSettings y help.placeholder en inglés: el mapa solo lee el
    // bloque español de i18n.ts, así que estas cadenas no pueden aparecer.
    expect(map).not.toContain('Open Settings')
    expect(map).not.toContain('Type your question…')
  })

  it('avisa que es generado y cómo regenerarlo', () => {
    const map = readMap()
    expect(map).toContain('build-help-screen-map.mjs')
    expect(map).toContain('pnpm help:screen-map')
  })

  it('cada sección ### es lo bastante chica para indexarla (< 3 KB)', () => {
    const map = readMap()
    const sections = map.split(/^### /m).slice(1)
    expect(sections.length).toBeGreaterThan(10)
    for (const section of sections) {
      const title = section.split('\n', 1)[0]
      expect(section.length, `### ${title}`).toBeLessThan(3072)
    }
  })
})

describe('pestañas por vista', () => {
  const repoRoot = resolve(desktopRoot, '../..')
  const settingsKeys = [
    'remoteApisTab',
    'localModelsTab',
    'promptsTab',
    'modelParamsTab',
    'ragParamsTab',
    'agentParamsTab',
    'syncTab',
    'assistantsTab',
    'helpTab',
    'logsTab',
  ]
  const roots: string[] = []

  afterEach(() => {
    for (const root of roots.splice(0)) rmSync(root, { recursive: true, force: true })
  })

  const tabMarkup = (keys: string[]): string =>
    keys.map((key) => `<Tab>{t('settings.${key}')}</Tab>`).join('\n')

  /** Raíz temporal: cadenas y vistas reales, con el marcado de pestañas dado. */
  const makeRoot = (laboratoryKeys: string[]): string => {
    const root = mkdtempSync(join(tmpdir(), 'entropia-screen-map-'))
    roots.push(root)
    for (const dir of ['apps/desktop/src/lib', 'apps/desktop/src/views', 'manual/manual-usuario']) {
      mkdirSync(join(root, dir), { recursive: true })
    }
    for (const file of ['i18n.ts', 'navigation.ts']) {
      cpSync(join(repoRoot, 'apps/desktop/src/lib', file), join(root, 'apps/desktop/src/lib', file))
    }
    const views = join(root, 'apps/desktop/src/views')
    writeFileSync(join(views, 'SettingsView.svelte'), tabMarkup(settingsKeys))
    writeFileSync(join(views, 'LaboratoryView.svelte'), tabMarkup(laboratoryKeys))
    return root
  }

  const run = (root: string, ...args: string[]) =>
    spawnSync(process.execPath, [script, ...args, '--root', root], { encoding: 'utf-8' })

  const section = (map: string, title: string): string[] => {
    const found = map.split(/^#{2,3} /m).find((part) => part.startsWith(`${title}\n`))
    return (found ?? '').split('\n').filter((line) => line.startsWith('- '))
  }

  it('lista Lotes y Alias, en ese orden, en Laboratorio y no en Configuración', () => {
    const root = makeRoot(['batchTab', 'aliasesTab'])
    const generated = run(root)
    expect(generated.stderr).toBe('')
    expect(generated.status).toBe(0)

    const map = readFileSync(join(root, 'manual/manual-usuario/mapa-de-pantallas.md'), 'utf-8')
    expect(section(map, 'Pestañas de Laboratorio')).toEqual([
      '- «Lotes» `settings.batchTab`',
      '- «Alias» `settings.aliasesTab`',
    ])
    const settings = section(map, 'Pestañas de Configuración')
    expect(settings).toHaveLength(settingsKeys.length)
    expect(settings.join('\n')).not.toMatch(/batchTab|aliasesTab/)
    expect(map).toContain('`apps/desktop/src/views/LaboratoryView.svelte`')
    expect(run(root, '--check').status).toBe(0)
  })

  it('falla sin escribir el mapa si Laboratorio no declara pestañas', () => {
    const root = makeRoot([])
    const generated = run(root)
    expect(generated.status).toBe(1)
    expect(generated.stderr).toContain('LaboratoryView.svelte: solo 0 pestañas')
    expect(existsSync(join(root, 'manual/manual-usuario/mapa-de-pantallas.md'))).toBe(false)
  })
})
