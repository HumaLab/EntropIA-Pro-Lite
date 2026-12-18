# Disposable MSIX lifecycle platform gate (T12 / S13 partial)

This is an **independent Windows servicing experiment**, not the S13 end-to-end
app test. It uses a scripted MCP client, not Claude Code, OpenCode or Codex.
It does not start the app or test the app relay, config migration, new pairing,
S11 scenarios, or Microsoft Store delivery. A pass does not establish any of
those claims.

## VM and artifacts

Use a disposable Windows VM and a disposable Windows user, never a production
machine or user. Supply a real connector executable and two locally deployable,
prebuilt MSIX files, with their dependencies already present and their publisher
already trusted by that VM. The runner does not build, sign, establish trust,
install dependencies, launch the app, or access real agent configs/credentials.
Discard the VM afterwards; the fixture package and the printed fixture directory
are intentionally left behind, including on failure.

Both package manifests must have exactly the same Name, Publisher and processor
architecture, with a strictly higher four-part version for v2. Name must start
`Entropia.E2E.` and contain only ASCII letters, numbers, periods and hyphens.
Use a unique name per VM, and a disposable publisher: **never use a production
package identity**. Fixture packages should contain no production execution
aliases, background tasks or other production registrations. The runner refuses
an already installed package with that name. It checks the actual installed
version, architecture and family after both deployments. Local deployment is
not Store servicing.

`apps/desktop/src-tauri/scripts/build-pro-store-msix.ps1` accepts identity,
publisher and version parameters, but produces unsigned Store artifacts and
requires a Pro MSI and build tools; `repack-store-msix.ps1` hardcodes the Lite
production identity and must not be used unchanged for this fixture. Prepare
and trust suitable fixture artifacts separately in the disposable VM; the runner
never performs those steps.

To build the unsigned fixture pair from an already compiled connector on Windows
with the SDK installed (outputs go to a fresh OS-temp directory):

```powershell
powershell -NoProfile -File crates/entropia-agent-connector/e2e/build-msix-fixtures.ps1 `
  -Connector crates/entropia-agent-connector/target/debug/entropia-agent-connector.exe
```

The builder checks the packed manifests, image bytes, connector hash and package
hashes. Its test-only publisher requires separate signing and trust setup in a
disposable VM before deployment; neither is performed by this builder. The
runner copies the supplied connector itself: it does not prove that a packaged
app produced or refreshed that copy.

## Run inside the VM

```powershell
powershell -NoProfile -File crates/entropia-agent-connector/e2e/run-msix-lifecycle.ps1 `
  -PackageV1 'C:\fixture\v1.msix' `
  -PackageV2 'C:\fixture\v2.msix' `
  -Connector 'C:\fixture\entropia-agent-connector.exe'
```

The PowerShell host and connector must both be unpackaged (checked with the
Windows package identity API). The runner copies the connector into a newly
created `%USERPROFILE%\.entropia\connector-e2e-<guid>` directory and points
`ENTROPIA_DATA_DIR` at an empty directory there. No discovery file or paired
client is supplied, so initialize, ping and tools/list exercise the real
connector's app-absent protocol only. One process and its stdio stay open across
both `Add-AppxPackage -ForceTargetApplicationShutdown` calls. Output records
package full names/family, PID and process start ticks; a changed identity,
version, PID, start time, failed protocol response or deployment fails the run.
The connector is stopped on exit; the package is not uninstalled.

## Running it on a disposable AWS guest

`cloudshell/` holds an SSM-only CloudShell orchestration bundle (launch, chunked transfer, in-guest signing and
trust, standard-user deployment, deadline and verified teardown) for this same runner; see `cloudshell/README.md`.
It is not executed by anything in this repository, and its pass carries the same limits as above.

## Local syntax-only preflight (no package or connector required)

```powershell
powershell -NoProfile -Command '$tokens = $null; $errors = $null; [System.Management.Automation.Language.Parser]::ParseFile("crates/entropia-agent-connector/e2e/run-msix-lifecycle.ps1", [ref]$tokens, [ref]$errors) | Out-Null; if ($errors.Count) { $errors | ForEach-Object { Write-Error $_ }; exit 1 }; Write-Output "PowerShell syntax OK"'
```
