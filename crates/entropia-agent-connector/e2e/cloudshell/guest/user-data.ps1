<powershell>
# EC2Launch user data, rendered by launch_instance (placeholders @...@). Runs once, as SYSTEM, at first boot.
# Arms the guest-side hard deadline BEFORE anything else, independent of SSM and of CloudShell:
#   1. a persistent SYSTEM scheduled task (StartWhenAvailable) that survives the auto-logon reboot;
#   2. after reboot, probe-context.ps1 also arms the live shutdown /t timer.
# The instance shutdown behavior is "terminate", so a guest shutdown terminates the instance and
# discards its root volume. Contains no secret.
$ErrorActionPreference = 'Stop'
$runId = '@RUN_ID@'
$deadline = [DateTimeOffset]::FromUnixTimeSeconds(@DEADLINE_EPOCH@)
$seconds = [int][Math]::Max(60, [Math]::Floor(($deadline - [DateTimeOffset]::UtcNow).TotalSeconds))
$root = 'C:\ProgramData\entropia-gate'
New-Item -ItemType Directory -Force -Path $root | Out-Null

$action = New-ScheduledTaskAction -Execute "$env:WINDIR\System32\shutdown.exe" -Argument "/s /f /t 0 /c `"entropia-gate $runId hard deadline`""
$trigger = New-ScheduledTaskTrigger -Once -At $deadline.LocalDateTime
$settings = New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries
$principal = New-ScheduledTaskPrincipal -UserId 'SYSTEM' -LogonType ServiceAccount -RunLevel Highest
Register-ScheduledTask -TaskName 'EntropiaGateDeadline' -Action $action -Trigger $trigger -Settings $settings -Principal $principal -Force | Out-Null

# Record that the persistent deadline task is armed before any reboot.
"run=$runId deadlineUtc=$($deadline.UtcDateTime.ToString('o')) timerSeconds=$seconds taskArmed=True task=EntropiaGateDeadline" |
  Set-Content -LiteralPath (Join-Path $root 'deadline.txt') -Encoding ASCII

# Create the disposable standard user and configure one-shot console auto-logon so Appx commands
# run inside a real interactive standard-user session (LogonType Interactive, RunLevel Limited).
$autoMarker = Join-Path $root 'autologon-armed.txt'
if (-not (Test-Path -LiteralPath $autoMarker)) {
  $gateUser = 'entgate'
  $gateDesc = 'Entropia T12 disposable gate user (test only)'
  $rng = New-Object Security.Cryptography.RNGCryptoServiceProvider
  try {
    $sets = @('ABCDEFGHJKLMNPQRSTUVWXYZ', 'abcdefghijkmnopqrstuvwxyz', '23456789', '!#%+-=?@_')
    $all = -join $sets
    $chars = New-Object System.Collections.Generic.List[char]
    $buf = New-Object byte[] 4
    foreach ($set in $sets) { $rng.GetBytes($buf); $chars.Add($set[[int]([BitConverter]::ToUInt32($buf, 0) % $set.Length)]) }
    while ($chars.Count -lt 32) { $rng.GetBytes($buf); $chars.Add($all[[int]([BitConverter]::ToUInt32($buf, 0) % $all.Length)]) }
    for ($i = $chars.Count - 1; $i -gt 0; $i--) {
      $rng.GetBytes($buf); $j = [int]([BitConverter]::ToUInt32($buf, 0) % ($i + 1))
      $tmp = $chars[$i]; $chars[$i] = $chars[$j]; $chars[$j] = $tmp
    }
    $plain = -join $chars
  } finally { $rng.Dispose() }

  $secure = ConvertTo-SecureString $plain -AsPlainText -Force
  if (-not (Get-LocalUser -Name $gateUser -ErrorAction SilentlyContinue)) {
    New-LocalUser -Name $gateUser -Password $secure -PasswordNeverExpires -UserMayNotChangePassword `
      -AccountNeverExpires -Description $gateDesc | Out-Null
  } else {
    Set-LocalUser -Name $gateUser -Password $secure
  }
  $userSid = (Get-LocalUser -Name $gateUser).SID.Value
  $users = @(Get-LocalGroupMember -SID ([Security.Principal.SecurityIdentifier]'S-1-5-32-545') | ForEach-Object { $_.SID.Value })
  if ($users -notcontains $userSid) { Add-LocalGroupMember -SID ([Security.Principal.SecurityIdentifier]'S-1-5-32-545') -Member $gateUser }

  # Ensure the standard user has interactive logon right on Windows Server.
  $inf = Join-Path $root 'rights.inf'
  $db = Join-Path $root 'rights.sdb'
  $jfm = Join-Path $root 'rights.jfm'
  try {
    & "$env:WINDIR\System32\secedit.exe" /export /areas USER_RIGHTS /cfg $inf | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "secedit /export failed ($LASTEXITCODE)" }
    $txt = Get-Content -LiteralPath $inf -Raw
    $sidPattern = "(?<![\d-])\*$([regex]::Escape($userSid))(?![\d-])"
    if ($txt -match '(?m)^SeInteractiveLogonRight\s*=\s*([^\r\n]*)') {
      $cur = $Matches[1].Trim()
      if ($cur -notmatch $sidPattern) {
        $txt = $txt -replace '(?m)^SeInteractiveLogonRight\s*=\s*[^\r\n]*', "SeInteractiveLogonRight = $cur,*$userSid"
      }
    } else {
      $txt = $txt -replace '\[Privilege Rights\]', "[Privilege Rights]`r`nSeInteractiveLogonRight = *S-1-5-32-544,*$userSid"
    }
    Set-Content -LiteralPath $inf -Value $txt -Encoding Unicode
    & "$env:WINDIR\System32\secedit.exe" /configure /db $db /cfg $inf /areas USER_RIGHTS | Out-Null
    if ($LASTEXITCODE -ne 0) { throw "secedit /configure failed ($LASTEXITCODE)" }
  } finally {
    Remove-Item -LiteralPath $inf, $db, $jfm -ErrorAction SilentlyContinue
  }

  $winlogon = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
  Set-ItemProperty -Path $winlogon -Name AutoAdminLogon -Value '1' -Type String
  Set-ItemProperty -Path $winlogon -Name DefaultDomainName -Value $env:COMPUTERNAME -Type String
  Set-ItemProperty -Path $winlogon -Name DefaultUserName -Value $gateUser -Type String
  Set-ItemProperty -Path $winlogon -Name DefaultPassword -Value $plain -Type String
  Set-ItemProperty -Path $winlogon -Name AutoLogonCount -Value 1 -Type DWord
  $plain = $null

  Set-Content -LiteralPath $autoMarker -Value '1' -Encoding ASCII
  Restart-Computer -Force
}
</powershell>
