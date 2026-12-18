# Dot-sourced by the SYSTEM-side guest scripts. Windows PowerShell 5.1, disposable EC2 guest only.
# SSM runs commands as LocalSystem, which is not a usable per-user Appx context. The fixture is
# therefore deployed by a disposable STANDARD local user logged into a one-shot console session
# (Winlogon AutoLogonCount=1, cleared immediately by Initialize-GateUser) via an Interactive
# RunLevel Limited scheduled task.
Set-StrictMode -Version Latest

$script:GateRoot = 'C:\ProgramData\entropia-gate'
$script:GateUser = 'entgate'
$script:GateUserDescription = 'Entropia T12 disposable gate user (test only)'
$script:GateTaskName = 'EntropiaGateUserTask'
$script:FixtureName = 'Entropia.E2E.ConnectorLifecycle'
$script:FixturePublisher = 'CN=Entropia E2E Connector Lifecycle Test Only'

function Assert-GateSystem {
  $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
  if ($sid -ne 'S-1-5-18') { throw "Expected LocalSystem (S-1-5-18) from SSM, running as $sid" }
}

function Initialize-GateUser {
  $existing = Get-LocalUser -Name $script:GateUser -ErrorAction SilentlyContinue
  if (-not $existing) {
    throw "Expected gate user $($script:GateUser) to be created by user-data auto-logon setup."
  }
  if ($existing.Description -ne $script:GateUserDescription) {
    throw "A local user named $($script:GateUser) exists that this gate did not create; refusing to use it."
  }
  $userSid = $existing.SID
  $admins = @(Get-LocalGroupMember -SID ([Security.Principal.SecurityIdentifier]'S-1-5-32-544') | ForEach-Object { $_.SID.Value })
  if ($admins -contains $userSid.Value) { throw 'Gate user is an administrator; it must be a standard user (no UAC elevation).' }
  $users = @(Get-LocalGroupMember -SID ([Security.Principal.SecurityIdentifier]'S-1-5-32-545') | ForEach-Object { $_.SID.Value })
  if ($users -notcontains $userSid.Value) { Add-LocalGroupMember -SID ([Security.Principal.SecurityIdentifier]'S-1-5-32-545') -Member $script:GateUser }

  # Wait for the one-shot auto-logon console session of the standard user to become active, then clear Winlogon keys.
  $deadline = (Get-Date).AddSeconds(120)
  $sessionReady = $false
  while ((Get-Date) -lt $deadline) {
    $prev = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try { $q = (& "$env:WINDIR\System32\qwinsta.exe" 2>&1) -join "`n" } finally { $ErrorActionPreference = $prev }
    if ($q -match "(?im)\b$([regex]::Escape($script:GateUser))\s+\d+\s+Active\b") {
      $sessionReady = $true
      break
    }
    Start-Sleep -Seconds 2
  }
  $winlogon = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
  Remove-ItemProperty -Path $winlogon -Name DefaultPassword -ErrorAction SilentlyContinue
  Set-ItemProperty -Path $winlogon -Name AutoAdminLogon -Value '0' -Type String -ErrorAction SilentlyContinue
  if (-not $sessionReady) {
    throw "Standard user $($script:GateUser) has no active interactive console session (qwinsta: $q)"
  }
  return "$env:COMPUTERNAME\$($script:GateUser)"
}

function Invoke-Icacls([string[]]$IcaclsArgs) {
  $previousPreference = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'   # native stderr must not become a terminating error in Windows PowerShell 5.1
  try { $output = & "$env:WINDIR\System32\icacls.exe" @IcaclsArgs 2>&1; $exitCode = $LASTEXITCODE } finally { $ErrorActionPreference = $previousPreference }
  if ($exitCode -ne 0) { throw "icacls $($IcaclsArgs -join ' ') failed ($exitCode): $($output -join ' ')" }
}

# Lock the gate tree to SYSTEM/Administrators; the standard user may read bin\ and work\, write out\.
function Initialize-GateAcl([string]$UserName) {
  foreach ($dir in 'bin', 'work', 'out', 'incoming') { New-Item -ItemType Directory -Force -Path (Join-Path $script:GateRoot $dir) | Out-Null }
  Invoke-Icacls @($script:GateRoot, '/inheritance:r')
  Invoke-Icacls @($script:GateRoot, '/grant:r', 'SYSTEM:(OI)(CI)F', 'BUILTIN\Administrators:(OI)(CI)F', "${UserName}:(RX)")
  foreach ($dir in 'bin', 'work') { Invoke-Icacls @((Join-Path $script:GateRoot $dir), '/grant', "${UserName}:(OI)(CI)RX") }
  Invoke-Icacls @((Join-Path $script:GateRoot 'out'), '/grant', "${UserName}:(OI)(CI)M")
}

# Run bin\user-entry.ps1 -Mode <probe|lifecycle> as the gate user (non-elevated, interactive session).
# Returns the exit code the user-side script recorded; throws if the task never ran.
function Invoke-GateUserTask {
  param(
    [Parameter(Mandatory = $true)][string]$UserName,
    [Parameter(Mandatory = $true)][ValidateSet('probe', 'lifecycle')][string]$Mode,
    [int]$TimeoutSec = 900
  )
  $entry = Join-Path $script:GateRoot 'bin\user-entry.ps1'
  $exitFile = Join-Path $script:GateRoot "out\$Mode.exit"
  Remove-Item -LiteralPath $exitFile -ErrorAction SilentlyContinue
  $ps = Join-Path $env:WINDIR 'System32\WindowsPowerShell\v1.0\powershell.exe'
  $action = New-ScheduledTaskAction -Execute $ps -Argument "-NoProfile -NonInteractive -ExecutionPolicy Bypass -File `"$entry`" -Mode $Mode"
  $settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Seconds ($TimeoutSec + 60))
  $principal = New-ScheduledTaskPrincipal -UserId $UserName -LogonType Interactive -RunLevel Limited
  try {
    Register-ScheduledTask -TaskName $script:GateTaskName -Action $action -Settings $settings `
      -Principal $principal -Force | Out-Null
    Start-ScheduledTask -TaskName $script:GateTaskName
    $limit = (Get-Date).AddSeconds($TimeoutSec)
    while (-not (Test-Path -LiteralPath $exitFile) -and (Get-Date) -lt $limit) { Start-Sleep -Seconds 2 }
    $taskObj = Get-ScheduledTask -TaskName $script:GateTaskName -ErrorAction SilentlyContinue
    $info = Get-ScheduledTaskInfo -TaskName $script:GateTaskName
    if (-not (Test-Path -LiteralPath $exitFile)) {
      $hex = '0x{0:X8}' -f [uint32]$info.LastTaskResult
      $state = if ($taskObj) { $taskObj.State } else { 'unknown' }
      $hint = ''
      if ($hex -eq '0x80070569') { $hint = ' (logon type not granted)' }
      if ($hex -eq '0x8007052E') { $hint = ' (logon failure)' }
      throw "The $Mode task produced no result within ${TimeoutSec}s; State=$state LastRun=$($info.LastRunTime) LastTaskResult=$hex$hint"
    }
    return [int](Get-Content -LiteralPath $exitFile -Raw).Trim()
  } finally {
    Stop-ScheduledTask -TaskName $script:GateTaskName -ErrorAction SilentlyContinue
    Unregister-ScheduledTask -TaskName $script:GateTaskName -Confirm:$false -ErrorAction SilentlyContinue
  }
}

function Get-Sha256([string]$Path) { return (Get-FileHash -Algorithm SHA256 -LiteralPath $Path).Hash.ToLowerInvariant() }
