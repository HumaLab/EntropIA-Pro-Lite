# Runs as the disposable STANDARD gate user inside a scheduled task (never as SYSTEM, never elevated).
# Writes its transcript and a final exit-code file under C:\ProgramData\entropia-gate\out.
param([Parameter(Mandatory = $true)][ValidateSet('probe', 'lifecycle')][string]$Mode)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$root = 'C:\ProgramData\entropia-gate'
$out = Join-Path $root 'out'
$log = Join-Path $out "$Mode.log"
$exitFile = Join-Path $out "$Mode.exit"

function Invoke-Probe {
  Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class GateProbeIdentity {
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)]
    public static extern int GetPackageFullName(IntPtr process, ref int length, StringBuilder name);
}
'@
  $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
  $principal = New-Object Security.Principal.WindowsPrincipal($identity)
  $groups = (& "$env:WINDIR\System32\whoami.exe" /groups) -join "`n"
  $proc = [Diagnostics.Process]::GetCurrentProcess()
  $length = 0
  $packageRc = [GateProbeIdentity]::GetPackageFullName($proc.Handle, [ref]$length, $null)
  $appxOk = $false; $appxError = ''; $appxCount = -1
  try { $appxCount = @(Get-AppxPackage).Count; $appxOk = $true } catch { $appxError = $_.Exception.Message }
  $service = Get-Service -Name AppXSvc -ErrorAction SilentlyContinue
  $serviceState = 'missing'
  if ($service) { $serviceState = $service.Status.ToString() }
  $policy = $null
  try { $policy = (Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\Appx' -Name AllowAllTrustedApps -ErrorAction Stop).AllowAllTrustedApps } catch { $policy = $null }
  $result = [ordered]@{
    user = $identity.Name
    sid = $identity.User.Value
    isAdminRole = $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    integrityMedium = [bool]($groups -match 'Mandatory Label\\Medium Mandatory Level')
    integrityHigh = [bool]($groups -match 'Mandatory Label\\High Mandatory Level')
    sessionId = $proc.SessionId
    userProfile = $env:USERPROFILE
    unpackaged = ($packageRc -eq 15700)
    appxCmdletOk = $appxOk
    appxCount = $appxCount
    appxError = $appxError
    appxSvc = $serviceState
    allowAllTrustedApps = $policy
  }
  $result | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $out 'probe.json') -Encoding UTF8
  Write-Output "probe written for $($identity.Name)"
}

function Invoke-Lifecycle {
  $work = Join-Path $root 'work'
  & (Join-Path $root 'bin\run-msix-lifecycle.ps1') `
    -PackageV1 (Join-Path $work 'v1.msix') `
    -PackageV2 (Join-Path $work 'v2.msix') `
    -Connector (Join-Path $work 'entropia-agent-connector.exe')
}

$code = 1
try {
  Remove-Item -LiteralPath $log -ErrorAction SilentlyContinue
  & { if ($Mode -eq 'probe') { Invoke-Probe } else { Invoke-Lifecycle } } *>&1 |
    ForEach-Object { "$_" } | Out-File -FilePath $log -Encoding utf8
  $code = 0
} catch {
  "ERROR: $($_.Exception.Message)" | Out-File -FilePath $log -Encoding utf8 -Append
} finally {
  Set-Content -LiteralPath $exitFile -Value $code -Encoding ASCII
}
exit $code
