# SYSTEM-side early probe, run BEFORE the large transfer: is the hard deadline armed in the guest, and
# can a disposable standard user obtain a non-elevated, non-SYSTEM, Appx-capable context at all?
# It does not install anything and needs no package. It fails honestly; it never falls back.
param([Parameter(Mandatory = $true)][long]$DeadlineEpoch)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'gate-common.ps1')
Assert-GateSystem

$os = Get-CimInstance Win32_OperatingSystem
Write-Output "GUEST os='$($os.Caption)' build=$($os.BuildNumber) computer=$env:COMPUTERNAME"

# 1. Guest-side hard deadline (armed by user data) must exist and match the orchestrator's deadline.
$now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
if ($DeadlineEpoch - $now -gt 7200) { throw "DEADLINE-ARMED: no - deadline is more than 2h away ($($DeadlineEpoch - $now)s)" }
$task = Get-ScheduledTask -TaskName 'EntropiaGateDeadline' -ErrorAction SilentlyContinue
if (-not $task) { throw 'DEADLINE-ARMED: no - scheduled task EntropiaGateDeadline is missing' }
$when = [DateTime]::Parse(@($task.Triggers)[0].StartBoundary, [Globalization.CultureInfo]::InvariantCulture)
$expected = [DateTimeOffset]::FromUnixTimeSeconds($DeadlineEpoch).LocalDateTime
if ([Math]::Abs(($when - $expected).TotalSeconds) -gt 60) { throw "DEADLINE-ARMED: no - task fires at $when, expected $expected" }
$record = Join-Path $script:GateRoot 'deadline.txt'
if (-not (Test-Path -LiteralPath $record) -or (Get-Content -LiteralPath $record -Raw) -notmatch 'taskArmed=True') {
  throw 'DEADLINE-ARMED: no - the deadline task record is missing or says the task was not armed'
}
$remaining = [int][Math]::Max(60, $DeadlineEpoch - $now)
& "$env:WINDIR\System32\shutdown.exe" /s /f /t $remaining /c "entropia-gate hard deadline" | Out-Null
if ($LASTEXITCODE -ne 0) { throw "DEADLINE-ARMED: no - shutdown /t failed ($LASTEXITCODE)" }
Write-Output "DEADLINE-ARMED: yes task fires $when (guest local), $($DeadlineEpoch - $now)s from now; shutdown timer armed; EC2 shutdown behavior terminate is verified by the orchestrator"

# 2. Per-user context: standard user, interactive console session, non-elevated scheduled task.
Write-Output 'SYSTEM-CONTEXT: SSM runs as S-1-5-18; Appx deployment is NOT attempted from SYSTEM'
$userName = Initialize-GateUser
Initialize-GateAcl $userName
$code = Invoke-GateUserTask -UserName $userName -Mode probe -TimeoutSec 300
$probeLog = Join-Path $script:GateRoot 'out\probe.log'
if ($code -ne 0) {
  $tail = if (Test-Path -LiteralPath $probeLog) { Get-Content -LiteralPath $probeLog -Tail 30 | Out-String } else { '(no log)' }
  throw "PROBE-RESULT: FAIL - user-side probe exited $code`n$tail"
}
$p = Get-Content -LiteralPath (Join-Path $script:GateRoot 'out\probe.json') -Raw | ConvertFrom-Json
$gateSid = (Get-LocalUser -Name $script:GateUser).SID.Value
$problems = New-Object System.Collections.Generic.List[string]
if ($p.sid -ne $gateSid) { $problems.Add("token SID $($p.sid) is not the gate user $gateSid") }
if ($p.sid -eq 'S-1-5-18') { $problems.Add('token is SYSTEM') }
if ($p.isAdminRole) { $problems.Add('token is in the Administrators role') }
if (-not $p.integrityMedium -or $p.integrityHigh) { $problems.Add('token is not Medium integrity (elevated or unknown)') }
if (-not ($p.userProfile -like 'C:\Users\entgate*')) { $problems.Add("USERPROFILE is $($p.userProfile)") }
if (-not $p.unpackaged) { $problems.Add('probe process is unexpectedly packaged') }
if (-not $p.appxCmdletOk) { $problems.Add("Get-AppxPackage failed in the user context: $($p.appxError)") }
if ($p.appxSvc -eq 'missing') { $problems.Add('AppXSvc service is missing') }
if ($null -ne $p.allowAllTrustedApps -and $p.allowAllTrustedApps -eq 0) { $problems.Add('policy AllowAllTrustedApps=0 blocks sideloading') }
$summary = "user=$($p.user) sid=$($p.sid) session=$($p.sessionId) elevated=$($p.isAdminRole) integrity=medium profile=$($p.userProfile) appxCmdlet=$($p.appxCmdletOk) appxPackages=$($p.appxCount) AppXSvc=$($p.appxSvc)"
if ($problems.Count) { throw "PROBE-RESULT: FAIL - $($problems -join '; ') [$summary]" }
Write-Output "PROBE-RESULT: PASS $summary"
Write-Output 'Note: this proves Get-AppxPackage works for the standard user in an interactive-logon task session; Add-AppxPackage is only proven by the lifecycle step itself.'
