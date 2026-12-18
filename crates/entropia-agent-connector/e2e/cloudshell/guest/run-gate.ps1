# SYSTEM-side: run the unchanged run-msix-lifecycle.ps1 as the disposable standard user, then check
# the evidence independently. Platform lifecycle only: no app relay, config migration, real agent
# client, or Store delivery is exercised, and a PASS here claims none of them.
param([Parameter(Mandatory = $true)][ValidatePattern('^[0-9a-f]{64}$')][string]$RunnerSha256)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'gate-common.ps1')
Assert-GateSystem

$runner = Join-Path $script:GateRoot 'bin\run-msix-lifecycle.ps1'
$work = Join-Path $script:GateRoot 'work'
foreach ($required in $runner, (Join-Path $work 'v1.msix'), (Join-Path $work 'v2.msix'), (Join-Path $work 'entropia-agent-connector.exe')) {
  if (-not (Test-Path -LiteralPath $required)) { throw "GATE-RESULT: FAIL - missing $required (run prepare-fixtures first)" }
}
if ((Get-Sha256 $runner) -ne $RunnerSha256) { throw 'GATE-RESULT: FAIL - runner differs from the reviewed bundle copy' }

$userName = Initialize-GateUser
Initialize-GateAcl $userName
$code = Invoke-GateUserTask -UserName $userName -Mode lifecycle -TimeoutSec 1200
$logPath = Join-Path $script:GateRoot 'out\lifecycle.log'
$log = ''
if (Test-Path -LiteralPath $logPath) { $log = Get-Content -LiteralPath $logPath -Raw }
$tail = $log
if ($tail.Length -gt 7000) { $tail = $tail.Substring($tail.Length - 7000) }
Write-Output '--- run-msix-lifecycle.ps1 output (as the gate user) ---'
Write-Output $tail
Write-Output '--- end ---'
if ($code -ne 0) { throw "GATE-RESULT: FAIL - the lifecycle runner exited $code (see output above; no claim is made)" }

# Positive evidence parsed from the runner's own lines, then cross-checked from the SYSTEM side.
$before = [regex]::Match($log, 'Before installation: PID=(\d+) startTicks=(\d+) initialize/ping OK; unpackaged')
$v1line = [regex]::Match($log, 'Installed (\S+_1\.0\.0\.0_x64__\S+); family=(\S+); same PID/start and ping OK')
$pass = [regex]::Match($log, 'PASS: (\S+_1\.0\.1\.0_x64__\S+); family=(\S+); PID=(\d+) startTicks=(\d+); ping and tools/list OK')
if (-not $before.Success -or -not $v1line.Success -or -not $pass.Success) { throw 'GATE-RESULT: FAIL - the runner did not print every positive evidence line' }
if ($before.Groups[1].Value -ne $pass.Groups[3].Value -or $before.Groups[2].Value -ne $pass.Groups[4].Value) { throw 'GATE-RESULT: FAIL - connector PID/start ticks changed across the update' }
if ($v1line.Groups[2].Value -ne $pass.Groups[2].Value) { throw 'GATE-RESULT: FAIL - package family changed between v1 and v2' }
if ($log -notmatch 'Platform lifecycle only:') { throw 'GATE-RESULT: FAIL - the runner scope statement is missing' }

$installed = @(Get-AppxPackage -Name $script:FixtureName -User $userName)
if ($installed.Count -ne 1 -or $installed[0].Version.ToString() -ne '1.0.1.0' -or $installed[0].PackageFamilyName -ne $pass.Groups[2].Value -or
    $installed[0].PackageFullName -ne $pass.Groups[1].Value) {
  throw "GATE-RESULT: FAIL - independent Appx query disagrees with the runner ($($installed.Count) package(s))"
}
$allUsers = @(Get-AppxPackage -AllUsers -Name $script:FixtureName | ForEach-Object { $_.PackageUserInformation } |
  ForEach-Object { "$($_.UserSecurityId.UserName):$($_.InstallState)" }) -join ','
Write-Output "EVIDENCE connector PID=$($pass.Groups[3].Value) startTicks=$($pass.Groups[4].Value) unchanged across 1.0.0.0 -> 1.0.1.0"
Write-Output "EVIDENCE package family=$($pass.Groups[2].Value) v1=$($v1line.Groups[1].Value) v2=$($pass.Groups[1].Value)"
Write-Output "EVIDENCE independent Get-AppxPackage -User ${userName}: $($installed[0].PackageFullName) status=$($installed[0].Status) allUsers=[$allUsers]"
Write-Output "EVIDENCE runner sha256=$RunnerSha256 user-context=standard, non-elevated, interactive-logon scheduled task"
Write-Output 'GATE-RESULT: PASS platform lifecycle only (unpackaged connector process survived two sideloaded same-family MSIX deployments with -ForceTargetApplicationShutdown). Not tested: app relay, config migration, real agent clients, Microsoft Store delivery.'
