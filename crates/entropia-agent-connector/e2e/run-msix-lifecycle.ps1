# Disposable-VM platform gate only; see MSIX-LIFECYCLE.md.
param(
  [Parameter(Mandatory = $true)][string]$PackageV1,
  [Parameter(Mandatory = $true)][string]$PackageV2,
  [Parameter(Mandatory = $true)][string]$Connector
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

Add-Type -AssemblyName System.IO.Compression.FileSystem
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class E2ePackageIdentity {
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    public static extern int GetPackageFullName(IntPtr process, ref int length, StringBuilder name);
}
'@

function Assert-Unpackaged([System.Diagnostics.Process]$Process) {
  $length = 0
  $result = [E2ePackageIdentity]::GetPackageFullName($Process.Handle, [ref]$length, $null)
  if ($result -ne 15700) { throw "Process $($Process.Id) is packaged or identity check failed: $result" }
}

function Read-Identity([string]$File) {
  $zip = [System.IO.Compression.ZipFile]::OpenRead($File)
  try {
    $entry = $zip.GetEntry('AppxManifest.xml')
    if (-not $entry) { throw "Missing AppxManifest.xml: $File" }
    $reader = [System.IO.StreamReader]::new($entry.Open())
    try { [xml]$manifest = $reader.ReadToEnd() } finally { $reader.Dispose() }
    $identity = $manifest.SelectSingleNode("/*[local-name()='Package']/*[local-name()='Identity']")
    if (-not $identity) { throw "Missing package identity: $File" }
    $name = $identity.GetAttribute('Name')
    $publisher = $identity.GetAttribute('Publisher')
    $version = $identity.GetAttribute('Version')
    $architecture = $identity.GetAttribute('ProcessorArchitecture')
    if ($name -notmatch '^Entropia\.E2E\.[A-Za-z0-9][A-Za-z0-9.-]*$' -or !$publisher -or
        $version -notmatch '^\d+\.\d+\.\d+\.\d+$' -or !$architecture) {
      throw "Invalid disposable fixture identity in $File"
    }
    [pscustomobject]@{ Name = $name; Publisher = $publisher; Version = [version]$version; Architecture = $architecture }
  } finally { $zip.Dispose() }
}

function Assert-Installed($Expected, [string]$Family = '') {
  $packages = @(Get-AppxPackage -Name $Expected.Name | Where-Object { $_.Publisher -eq $Expected.Publisher })
  if ($packages.Count -ne 1) { throw "Expected exactly one installed fixture package, found $($packages.Count)" }
  $package = $packages[0]
  if ($package.Version.ToString() -ne $Expected.Version.ToString() -or
      $package.Architecture.ToString() -ne $Expected.Architecture -or
      ($Family -and $package.PackageFamilyName -ne $Family)) {
    throw "Installed identity/version/architecture mismatch: $($package.PackageFullName)"
  }
  return $package
}

function Request($Process, [int]$Id, [string]$Method, $Params) {
  $line = @{ jsonrpc = '2.0'; id = $Id; method = $Method; params = $Params } | ConvertTo-Json -Depth 10 -Compress
  $Process.StandardInput.WriteLine($line)
  $task = $Process.StandardOutput.ReadLineAsync()
  if (-not $task.Wait(15000)) { throw "$Method timed out" }
  if ($null -eq $task.Result) { throw "Connector stdout closed during $Method" }
  $reply = $task.Result | ConvertFrom-Json
  if ($reply.jsonrpc -ne '2.0' -or $reply.id -ne $Id -or
      $null -ne $reply.PSObject.Properties['error'] -or $null -eq $reply.PSObject.Properties['result']) {
    throw "Unexpected $Method response: $($task.Result)"
  }
  return $reply.result
}

# Validate both inputs before any installation or fixture creation.
$v1Path = (Resolve-Path -LiteralPath $PackageV1).Path
$v2Path = (Resolve-Path -LiteralPath $PackageV2).Path
$connectorPath = (Resolve-Path -LiteralPath $Connector).Path
$v1 = Read-Identity $v1Path
$v2 = Read-Identity $v2Path
if ($v1.Name -cne $v2.Name -or $v1.Publisher -cne $v2.Publisher -or
    $v1.Architecture -ine $v2.Architecture -or $v2.Version -le $v1.Version) {
  throw 'Packages must have identical fixture name, publisher and architecture, with v2 strictly newer.'
}
Assert-Unpackaged ([System.Diagnostics.Process]::GetCurrentProcess())
if (@(Get-AppxPackage -Name $v1.Name).Count -ne 0) { throw 'Fixture name already installed; use a fresh disposable VM and unique identity.' }
Write-Host "Validated fixture $($v1.Name), $($v1.Publisher), $($v1.Architecture): $($v1.Version) -> $($v2.Version)"

$root = Join-Path $env:USERPROFILE ('.entropia\connector-e2e-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $root | Out-Null
$data = Join-Path $root 'data'
New-Item -ItemType Directory -Path $data | Out-Null
$copy = Join-Path $root 'entropia-agent-connector.exe'
Copy-Item -LiteralPath $connectorPath -Destination $copy
Write-Host "Fixture root: $root (retained; discard VM after the test)"

$start = [System.Diagnostics.ProcessStartInfo]::new()
$start.FileName = $copy
$start.Arguments = '--client cl_e2e_msix_fixture --profile msix_e2e_fixture'
$start.UseShellExecute = $false
$start.RedirectStandardInput = $true
$start.RedirectStandardOutput = $true
$start.RedirectStandardError = $true
$start.CreateNoWindow = $true
$start.EnvironmentVariables['ENTROPIA_DATA_DIR'] = $data
$process = [System.Diagnostics.Process]::Start($start)
try {
  Assert-Unpackaged $process
  $pidValue = $process.Id
  $started = $process.StartTime.ToUniversalTime().Ticks
  $init = Request $process 1 'initialize' @{ protocolVersion = '2025-06-18'; capabilities = @{}; clientInfo = @{ name = 'msix-lifecycle-e2e'; version = '1' } }
  if (-not $init.protocolVersion -or -not $init.serverInfo) { throw 'Invalid initialize result' }
  $process.StandardInput.WriteLine('{"jsonrpc":"2.0","method":"notifications/initialized"}')
  $null = Request $process 2 'ping' @{}
  Write-Host "Before installation: PID=$pidValue startTicks=$started initialize/ping OK; unpackaged"

  Add-AppxPackage -Path $v1Path -ForceTargetApplicationShutdown
  $installed = Assert-Installed $v1
  $family = $installed.PackageFamilyName
  $null = Request $process 3 'ping' @{}
  if ($process.HasExited -or $process.Id -ne $pidValue -or $process.StartTime.ToUniversalTime().Ticks -ne $started) { throw 'Connector changed or exited after v1' }
  Write-Host "Installed $($installed.PackageFullName); family=$family; same PID/start and ping OK"

  Add-AppxPackage -Path $v2Path -ForceTargetApplicationShutdown
  $installed = Assert-Installed $v2 $family
  $null = Request $process 4 'ping' @{}
  $tools = Request $process 5 'tools/list' @{}
  if ($null -eq $tools.PSObject.Properties['tools'] -or $process.HasExited -or
      $process.Id -ne $pidValue -or $process.StartTime.ToUniversalTime().Ticks -ne $started) { throw 'Connector or protocol did not survive v2' }
  Assert-Unpackaged $process
  Write-Host "PASS: $($installed.PackageFullName); family=$family; PID=$pidValue startTicks=$started; ping and tools/list OK"
  Write-Host 'Platform lifecycle only: no app relay, config migration, real agent, or Store delivery was tested.'
} finally {
  if (-not $process.HasExited) {
    $process.StandardInput.Close()
    if (-not $process.WaitForExit(5000)) { $process.Kill(); $process.WaitForExit() }
  }
  $process.Dispose()
}
