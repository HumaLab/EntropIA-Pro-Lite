import { describe, expect, it } from 'vitest'
import { readFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const repoRoot = resolve(dirname(fileURLToPath(import.meta.url)), '../../../..')
const workflow = readFileSync(resolve(repoRoot, '.github/workflows/sync-e2e.yml'), 'utf8')

describe('sync E2E workflow (T-104)', () => {
  it('runs both multi-device suites, ignored tests included, one at a time', () => {
    for (const suite of ['sync_e2e', 'derived_sync_e2e']) {
      expect(workflow).toContain(`--test ${suite} -- --ignored --test-threads=1`)
    }
    expect(workflow).toContain('ENTROPIA_SYNC_E2E_SERVER: http://127.0.0.1:8787')
  })

  it('builds the server from EntropIA-Cloud with a read-only token', () => {
    expect(workflow).toContain('repository: HumaLab/EntropIA-Cloud')
    expect(workflow).toContain('token: ${{ secrets.CLOUD_READ_TOKEN }}')
    expect(workflow).toContain('persist-credentials: false')
    expect(workflow).toMatch(/permissions:\n {2}contents: read/)
  })

  it('reports instead of failing when the read token is missing', () => {
    expect(workflow).toContain("if: env.HAS_CLOUD_KEY != 'true'")
    expect(workflow).toContain('::notice::CLOUD_READ_TOKEN is not set')
    expect(workflow).not.toMatch(/continue-on-error:\s*true/)
  })

  it('runs on sync and schema changes, daily and by hand', () => {
    for (const path of [
      'apps/desktop/src-tauri/src/sync/**',
      'packages/store/src/migrations/**',
      'apps/desktop/src-tauri/tests/fixtures/schema_full.sql',
    ]) {
      expect(workflow).toContain(`- ${path}`)
    }
    expect(workflow).toMatch(/schedule:\n\s+#[^\n]*\n\s+- cron:/)
    expect(workflow).toContain('workflow_dispatch:')
  })
})
