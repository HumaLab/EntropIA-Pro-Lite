param(
  [Parameter(Mandatory = $true)][string]$OutputDirectory
)
$ErrorActionPreference = 'Stop'

$script:OutputDirectory = $OutputDirectory
$script:LogPath = Join-Path $OutputDirectory 'guest-events.log'
$script:Rows = @()
$script:App = $null
$script:AppLabel = $null
$script:Connector = $null
$script:CdpSocket = $null
$script:CdpId = 1
$script:McpId = 1
$script:ClientId = $null
$script:CurrentStep = 'preflight'
$script:CliAvailability = @{}
$script:Failure = $null

function Write-Log([string]$Message) {
  $line = '[{0}] {1}' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $Message
  Write-Host $line
  [System.IO.File]::AppendAllText($script:LogPath, $line + [Environment]::NewLine, [System.Text.UTF8Encoding]::new($false))
}

function Record-Pass([string]$Name, [string]$Evidence) {
  $script:Rows += [pscustomobject]@{ name = $Name; result = 'PASS'; evidence = $Evidence }
  Write-Log ('PASS: ' + $Name + ' - ' + $Evidence)
}

function Get-ProcessLog([string]$BaseName) {
  $stdout = Join-Path $script:OutputDirectory "$BaseName.stdout.log"
  $stderr = Join-Path $script:OutputDirectory "$BaseName.stderr.log"
  $outText = ''
  $errText = ''
  try { if (Test-Path -LiteralPath $stdout) { $outText = [System.IO.File]::ReadAllText($stdout) } } catch { $outText = '[redirected stdout log is still locked]' }
  try { if (Test-Path -LiteralPath $stderr) { $errText = [System.IO.File]::ReadAllText($stderr) } } catch { $errText = '[redirected stderr log is still locked]' }
  return "stdout=[$outText] stderr=[$errText]"
}

function Start-App([string]$Executable, [string]$Label) {
  $script:CurrentStep = "launch $Label app"
  $script:AppLabel = $Label
  $stdout = Join-Path $script:OutputDirectory "$Label.stdout.log"
  $stderr = Join-Path $script:OutputDirectory "$Label.stderr.log"
  $script:App = Start-Process -FilePath $Executable -WorkingDirectory (Split-Path -Parent $Executable) -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
  $deadline = [DateTime]::UtcNow.AddSeconds(90)
  while ([DateTime]::UtcNow -lt $deadline) {
    $script:App.Refresh()
    if ($script:App.HasExited) {
      $log = Get-ProcessLog $Label
      throw ($Label + ' app exited before WebView2 became available (exit=' + $script:App.ExitCode + '); ' + $log)
    }
    try {
      $targets = Invoke-RestMethod -UseBasicParsing -Uri 'http://127.0.0.1:9333/json' -TimeoutSec 2
      $page = $targets | Where-Object { $_.type -eq 'page' -and $_.title -like '*(dev)*' -and $_.webSocketDebuggerUrl } | Select-Object -First 1
      if ($page) {
        Write-Log ($Label + ' app started: pid=' + $script:App.Id + ', title=' + $page.title + ', path=' + $Executable)
        return $page
      }
    } catch {
      # The app/WebView2 may still be starting; process exit and the deadline are checked above.
    }
    Start-Sleep -Milliseconds 500
  }
  $script:App.Refresh()
  $title = $script:App.MainWindowTitle
  $log = Get-ProcessLog $Label
  throw ($Label + ' app did not expose WebView2/CDP on 127.0.0.1:9333 within 90s (pid=' + $script:App.Id + ', exited=' + $script:App.HasExited + ', title=[' + $title + ']); ' + $log)
}

function Stop-App {
  if ($null -eq $script:App) { return }
  $script:App.Refresh()
  if (-not $script:App.HasExited) {
    & "$env:WINDIR\System32\taskkill.exe" /PID $script:App.Id 2>&1 | Out-Null
    if (-not $script:App.WaitForExit(20000)) {
      throw ('App process ' + $script:App.Id + ' did not close gracefully')
    }
  }
  Write-Log ('App stopped: pid=' + $script:App.Id)
  $script:App = $null
  if ($script:CdpSocket) {
    try { $script:CdpSocket.Dispose() } catch { }
    $script:CdpSocket = $null
  }
}

function Connect-Cdp($Page) {
  $script:CurrentStep = 'connect WebView2 CDP'
  $socket = [System.Net.WebSockets.ClientWebSocket]::new()
  $socket.ConnectAsync([Uri]$Page.webSocketDebuggerUrl, [System.Threading.CancellationToken]::None).GetAwaiter().GetResult()
  $script:CdpSocket = $socket
}

function Send-Cdp([string]$Method, $Params = @{}) {
  if (-not $script:CdpSocket -or $script:CdpSocket.State -ne [System.Net.WebSockets.WebSocketState]::Open) {
    throw 'WebView2 CDP socket is not open'
  }
  $id = $script:CdpId++
  $payload = @{ id = $id; method = $Method; params = $Params } | ConvertTo-Json -Depth 12 -Compress
  $bytes = [System.Text.Encoding]::UTF8.GetBytes($payload)
  $segment = [System.ArraySegment[byte]]::new($bytes)
  $script:CdpSocket.SendAsync($segment, [System.Net.WebSockets.WebSocketMessageType]::Text, $true, [System.Threading.CancellationToken]::None).GetAwaiter().GetResult()
  while ($true) {
    $buffer = New-Object byte[] 65536
    $builder = [System.Text.StringBuilder]::new()
    do {
      $receive = $script:CdpSocket.ReceiveAsync([System.ArraySegment[byte]]::new($buffer), [System.Threading.CancellationToken]::None)
      if (-not $receive.Wait(30000)) { throw "CDP $Method response timed out" }
      $part = $receive.Result
      if ($part.MessageType -eq [System.Net.WebSockets.WebSocketMessageType]::Close) { throw "CDP closed while waiting for $Method" }
      [void]$builder.Append([System.Text.Encoding]::UTF8.GetString($buffer, 0, $part.Count))
    } while (-not $part.EndOfMessage)
    $reply = ConvertFrom-Json -InputObject $builder.ToString()
    if ($reply.id -eq $id) { return $reply }
  }
}

function Evaluate-Dom([string]$Expression) {
  $reply = Send-Cdp 'Runtime.evaluate' @{ expression = $Expression; awaitPromise = $true; returnByValue = $true }
  if ($reply.result -and $reply.result.exceptionDetails) {
    $details = $reply.result.exceptionDetails | ConvertTo-Json -Depth 5 -Compress
    throw ('CDP evaluate failed: ' + $details)
  }
  return $reply.result.result.value
}

function Wait-Dom([string]$Expression, [int]$TimeoutSeconds = 20) {
  $deadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
  while ([DateTime]::UtcNow -lt $deadline) {
    if (Evaluate-Dom $Expression) { return }
    Start-Sleep -Milliseconds 250
  }
  throw "Timed out waiting for WebView2 DOM condition: $Expression"
}

function Click-Dom([string]$Selector, [string]$Text) {
  $selectorJson = ConvertTo-Json -InputObject $Selector -Compress
  $textJson = ConvertTo-Json -InputObject $Text -Compress
  $expression = @'
(() => {
  const selector = __SELECTOR__, wanted = __TEXT__;
  const el = [...document.querySelectorAll(selector)].find(n => (n.textContent || '').trim() === wanted || n.getAttribute('aria-label') === wanted);
  if (!el) return false;
  el.click();
  return true;
})()
'@
  $expression = $expression.Replace('__SELECTOR__', $selectorJson).Replace('__TEXT__', $textJson)
  if (-not (Evaluate-Dom $expression)) { throw ('No clickable element ' + $Selector + ' with text=' + $Text) }
}

function Connect-UiAssistant {
  $script:CurrentStep = 'pair Claude Code through the app UI'
  $page = Start-App $script:AppV1 'pair-v1'
  Connect-Cdp $page
  Wait-Dom 'document.readyState === "complete"' 90
  Wait-Dom '[...document.querySelectorAll("button")].some(b => (b.textContent || "").trim() === "Abrir configuraci\u00f3n" || b.getAttribute("aria-label") === "Abrir configuraci\u00f3n")' 45
  Click-Dom 'button' 'Abrir configuración'
  $settingsTab = @'
[...document.querySelectorAll('button')].some(b => (b.textContent || '').trim() === 'Asistentes')
'@
  Wait-Dom $settingsTab
  Click-Dom 'button' 'Asistentes'
  $switchPresent = @'
(() => { const el = document.querySelector('.assistants-tab input[role=switch]'); return !!el && !el.disabled; })()
'@
  Wait-Dom $switchPresent 45
  $switchChecked = @'
document.querySelector('.assistants-tab input[role=switch]').checked
'@
  $enabled = Evaluate-Dom $switchChecked
  if (-not $enabled) {
    $clickSwitch = @'
(() => { const el = document.querySelector('.assistants-tab input[role=switch]'); if (!el || el.disabled) return false; el.click(); return true; })()
'@
    [void](Evaluate-Dom $clickSwitch)
    Wait-Dom $switchChecked 30
  }
  $connectButton = @'
[...document.querySelectorAll('button')].some(b => (b.textContent || '').trim() === 'Conectar Claude Code' && !b.disabled)
'@
  Wait-Dom $connectButton
  Click-Dom 'button' 'Conectar Claude Code'
  $clientIdPresent = @'
!!document.querySelector('[data-testid=assistants-client-id]')
'@
  Wait-Dom $clientIdPresent 90
  $connectedText = @'
document.body.innerText.includes('Claude Code conectado')
'@
  Wait-Dom $connectedText 90
  $readClientId = @'
document.querySelector('[data-testid=assistants-client-id]').textContent.trim()
'@
  $script:ClientId = [string](Evaluate-Dom $readClientId)
  if ($script:ClientId -notmatch '^cl_[a-zA-Z0-9]+$') { throw ('Unexpected paired client id: [' + $script:ClientId + ']') }
  Write-Log ('App created paired client ' + $script:ClientId + ' through Settings > Asistentes')
}

function Read-ConfigBytes([string]$Path) {
  return [System.IO.File]::ReadAllBytes($Path)
}

function Bytes-Equal([byte[]]$Left, [byte[]]$Right) {
  return [Convert]::ToBase64String($Left) -ceq [Convert]::ToBase64String($Right)
}

function Write-Utf8([string]$Path, [string]$Text) {
  [System.IO.Directory]::CreateDirectory((Split-Path -Parent $Path)) | Out-Null
  [System.IO.File]::WriteAllText($Path, $Text, [System.Text.UTF8Encoding]::new($false))
}

function Assert-ConfigBytes([string]$Label, [string]$Path, [string]$ExpectedText) {
  if (-not (Test-Path -LiteralPath $Path)) { throw "$Label config is missing: $Path" }
  $actual = Read-ConfigBytes $Path
  $expected = [System.Text.UTF8Encoding]::new($false).GetBytes($ExpectedText)
  if (-not (Bytes-Equal $actual $expected)) { throw "$Label config bytes differ from the expected entropia-only command replacement: $Path" }
}

function Seed-Configs([string]$ClientId, [string]$OldPackagePath) {
  $script:CurrentStep = 'seed guest-local Claude/OpenCode/Codex configs'
  $userHome = $env:USERPROFILE
  $script:ConfigPaths = @{
    claude = Join-Path $userHome '.claude.json'
    opencode = Join-Path $userHome '.config\opencode\opencode.json'
    jsonc = Join-Path $userHome '.config\opencode\opencode.jsonc'
    codex = Join-Path $userHome '.codex\config.toml'
  }
  $clientJson = ConvertTo-Json -InputObject $ClientId -Compress
  $oldPackageJson = ConvertTo-Json -InputObject $OldPackagePath -Compress
  $script:Before = @{}
  $script:Before.claude = @'
{
  "theme": "dark",
  "keptAliasText": "entropia-agent-connector.exe",
  "mcpServers": {
    "other": {"command": "keep.exe", "args": ["untouched"]},
    "entropia": {"type": "stdio", "command": "entropia-agent-connector.exe", "args": ["--client", CLIENT_ID_TOKEN]},
    "tail": true
  }
}
'@
  $script:Before.claude = $script:Before.claude.Replace('CLIENT_ID_TOKEN', $clientJson)
  $script:Before.opencode = @'
{
  "theme": "solarized",
  "mcp": {
    "other": {"type": "remote", "url": "http://127.0.0.1:9"},
    "entropia": {"type": "local", "command": [OLD_PATH_TOKEN, "--client", CLIENT_ID_TOKEN]},
    "tail": {"keep": true}
  }
}
'@
  $script:Before.opencode = $script:Before.opencode.Replace('OLD_PATH_TOKEN', $oldPackageJson).Replace('CLIENT_ID_TOKEN', $clientJson)
  $script:Before.codex = @'
# guest fixture; preserve this comment and every non-entropia byte
[mcp_servers.other]
command = "keep.exe"
args = ["untouched"]

[mcp_servers.entropia]
command = OLD_PATH_TOKEN # old family path
args = ["--client", CLIENT_ID_TOKEN]
enabled = true

[other]
keep = "all bytes"
'@
  $script:Before.codex = $script:Before.codex.Replace('OLD_PATH_TOKEN', $oldPackageJson).Replace('CLIENT_ID_TOKEN', $clientJson)
  $jsoncAlias = ConvertTo-Json -InputObject 'entropia-agent-connector.exe' -Compress
  $script:Before.jsonc = @'
// JSONC sibling must remain byte-identical
{
  "mcp": {
    "entropia": {"type": "local", "command": [JSONC_ALIAS_TOKEN, "--client", CLIENT_ID_TOKEN]}
  }
}
'@
  $script:Before.jsonc = $script:Before.jsonc.Replace('JSONC_ALIAS_TOKEN', $jsoncAlias).Replace('CLIENT_ID_TOKEN', $clientJson)
  foreach ($key in @('claude', 'opencode', 'codex', 'jsonc')) {
    Write-Utf8 $script:ConfigPaths[$key] $script:Before[$key]
  }
  Write-Log "Seeded guest-local configs for paired client $ClientId; OpenCode points at retired same-family package path $OldPackagePath; JSONC sibling will be checked unchanged"
}

function New-McpProcess([string]$ConnectorPath, [string]$ClientId) {
  $script:CurrentStep = 'start staged connector MCP stdio session'
  $start = [System.Diagnostics.ProcessStartInfo]::new()
  $start.FileName = $ConnectorPath
  $start.Arguments = "--client $ClientId"
  $start.UseShellExecute = $false
  $start.RedirectStandardInput = $true
  $start.RedirectStandardOutput = $true
  $start.RedirectStandardError = $true
  $start.CreateNoWindow = $true
  $start.EnvironmentVariables['USERPROFILE'] = $env:USERPROFILE
  $start.EnvironmentVariables['APPDATA'] = $env:APPDATA
  $start.EnvironmentVariables['LOCALAPPDATA'] = $env:LOCALAPPDATA
  $process = [System.Diagnostics.Process]::Start($start)
  $process.BeginErrorReadLine()
  return $process
}

function Send-Mcp([string]$Method, $Params = @{}, [int]$TimeoutSeconds = 30) {
  if (-not $script:Connector -or $script:Connector.HasExited) { throw "Connector is not alive for $Method" }
  $id = $script:McpId++
  $request = @{ jsonrpc = '2.0'; id = $id; method = $Method; params = $Params } | ConvertTo-Json -Depth 16 -Compress
  $script:Connector.StandardInput.WriteLine($request)
  $script:Connector.StandardInput.Flush()
  while ($true) {
    $read = $script:Connector.StandardOutput.ReadLineAsync()
    if (-not $read.Wait($TimeoutSeconds * 1000)) { throw ('Connector ' + $Method + ' timed out after ' + $TimeoutSeconds + 's (pid=' + $script:Connector.Id + ')') }
    $line = $read.Result
    if ($null -eq $line) { throw ('Connector stdout closed during ' + $Method + ' (pid=' + $script:Connector.Id + ')') }
    $reply = ConvertFrom-Json -InputObject $line
    if ($null -eq $reply.PSObject.Properties['id']) { continue }
    if ($reply.id -ne $id) { continue }
    if ($reply.jsonrpc -ne '2.0') { throw "Invalid JSON-RPC response for ${Method}: $line" }
    return $reply
  }
}

function Assert-NoMcpError($Reply, [string]$Method) {
  if ($null -ne $Reply.PSObject.Properties['error']) {
    $errorJson = $Reply.error | ConvertTo-Json -Compress -Depth 6
    throw ($Method + ' JSON-RPC error: ' + $errorJson)
  }
  if ($null -eq $Reply.PSObject.Properties['result']) { throw ($Method + ' returned no result') }
  if ($null -ne $Reply.result.PSObject.Properties['isError'] -and $Reply.result.isError) {
    $errorJson = $Reply.result.content | ConvertTo-Json -Compress -Depth 8
    throw ($Method + ' tool error: ' + $errorJson)
  }
}

function Test-McpAliveAndRead([string]$ExpectedVersion) {
  $script:CurrentStep = 'verify ping, tools/list, and collections_list'
  $ping = Send-Mcp 'ping' @{}
  Assert-NoMcpError $ping 'ping'
  $list = Send-Mcp 'tools/list' @{}
  Assert-NoMcpError $list 'tools/list'
  $names = @($list.result.tools | ForEach-Object { $_.name })
  if ($names.Count -eq 0 -or $names -notcontains 'collections_list') { throw ('tools/list did not expose collections_list; count=' + $names.Count) }
  $status = Send-Mcp 'tools/call' @{ name = 'entropia_status'; arguments = @{} }
  Assert-NoMcpError $status 'entropia_status'
  $statusText = (@($status.result.content | ForEach-Object { if ($_.text) { $_.text } }) -join ' ')
  if ($ExpectedVersion -and $statusText.Contains('appVersion') -and -not $statusText.Contains($ExpectedVersion)) {
    throw "entropia_status does not contain expected app version ${ExpectedVersion}: $statusText"
  }
  $read = Send-Mcp 'tools/call' @{ name = 'collections_list'; arguments = @{} }
  Assert-NoMcpError $read 'collections_list'
  $text = (@($read.result.content | ForEach-Object { if ($_.text) { $_.text } }) -join ' ')
  return [pscustomobject]@{ toolCount = $names.Count; readTool = 'collections_list'; readText = $text; statusText = $statusText; pid = $script:Connector.Id; startTicks = $script:Connector.StartTime.ToUniversalTime().Ticks }
}

function Stop-Connector {
  if (-not $script:Connector) { return }
  if (-not $script:Connector.HasExited) {
    try { $script:Connector.StandardInput.Close() } catch { }
    if (-not $script:Connector.WaitForExit(5000)) {
      $script:Connector.Kill()
      $script:Connector.WaitForExit()
    }
  }
  Write-Log ('Staged connector stopped at end of test: pid=' + $script:Connector.Id)
  $script:Connector.Dispose()
  $script:Connector = $null
}

function Get-StagedPath([string]$UserHome, [string]$PayloadPath) {
  $hash = (Get-FileHash -LiteralPath $PayloadPath -Algorithm SHA256).Hash.ToLowerInvariant()
  return Join-Path $UserHome ".entropia\connector\entropia-agent-connector\shared\$hash.exe"
}

function Assert-StagedGeneration([string]$Path, [string]$ExpectedHash) {
  if (-not (Test-Path -LiteralPath $Path -PathType Leaf)) { throw "Expected staged connector is missing: $Path" }
  $actualHash = (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($actualHash -cne $ExpectedHash.ToLowerInvariant()) { throw "Staged connector hash mismatch at ${Path}: $actualHash" }
  $recordPath = [System.IO.Path]::ChangeExtension($Path, '.published')
  $record = [System.IO.File]::ReadAllText($recordPath)
  if ($record -cne $actualHash) { throw "Staged connector publication record mismatch at $Path" }
  $magic = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($Path)[0..1])
  if ($magic -cne 'MZ') { throw "Staged connector is not a PE executable: $Path" }
  return $actualHash
}

function Test-WebView2RuntimeInstalled {
  $runtimeKey = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}'
  foreach ($path in @(
    "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\$runtimeKey",
    "HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients\$runtimeKey",
    "HKCU:\SOFTWARE\Microsoft\EdgeUpdate\Clients\$runtimeKey"
  )) {
    if (Test-Path -LiteralPath $path) {
      $pv = (Get-ItemProperty -LiteralPath $path -Name pv -ErrorAction SilentlyContinue).pv
      if ($pv -and $pv -ne '0.0.0.0') {
        $exe = Get-ChildItem -Path "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application", "$env:LOCALAPPDATA\Microsoft\EdgeWebView\Application" -Filter 'msedgewebview2.exe' -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($exe) { return $true }
      }
    }
  }
  return $false
}

function Ensure-WebView2Runtime {
  if (Test-WebView2RuntimeInstalled) {
    Write-Log 'WebView2 Runtime is already installed in the guest.'
    return
  }
  $wv2 = 'C:\s13\MicrosoftEdgeWebview2Setup.exe'
  [System.IO.Directory]::CreateDirectory((Split-Path -Parent $wv2)) | Out-Null
  [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
  Write-Log 'WebView2 Runtime is missing; downloading the official Evergreen Bootstrapper.'
  Invoke-WebRequest -Uri 'https://go.microsoft.com/fwlink/p/?LinkId=2124703' -OutFile $wv2 -UseBasicParsing
  $signature = Get-AuthenticodeSignature -LiteralPath $wv2
  if ($signature.Status -ne 'Valid' -or -not $signature.SignerCertificate) {
    throw ('WebView2 Bootstrapper signature is not Valid: ' + $signature.Status)
  }
  $signer = $signature.SignerCertificate.GetNameInfo([System.Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false)
  if ($signer -cne 'Microsoft Corporation') { throw ('Unexpected WebView2 Bootstrapper signer: ' + $signer) }
  Write-Log ('Verified WebView2 Bootstrapper signature: ' + $signature.Status + ', signer=' + $signer)
  $installer = Start-Process -FilePath $wv2 -ArgumentList @('/silent', '/install') -PassThru
  if (-not $installer.WaitForExit(240000)) {
    throw 'WebView2 Evergreen Bootstrapper did not exit within 240 seconds.'
  }
  $installer.Refresh()
  if ($installer.ExitCode -ne 0) { throw ('WebView2 Evergreen Bootstrapper exited with code ' + $installer.ExitCode) }
  if (-not (Test-WebView2RuntimeInstalled)) { throw 'WebView2 Bootstrapper succeeded but the Runtime registry key is still missing.' }
  Write-Log 'WebView2 Evergreen Runtime installation completed with exit code 0.'
}

try {
  if (-not (Test-Path -LiteralPath $OutputDirectory -PathType Container)) { throw "Mapped output directory is unavailable: $OutputDirectory" }
  $input = $PSScriptRoot
  $appV1Source = Join-Path $input 'app-v1\entropia-pro-desktop.exe'
  $connectorV1Source = Join-Path $input 'app-v1\entropia-agent-connector.exe'
  $resourcesV1Source = Join-Path $input 'app-v1\resources'
  $appV2Source = Join-Path $input 'app-v2\entropia-pro-desktop.exe'
  $connectorV2Source = Join-Path $input 'app-v2\entropia-agent-connector.exe'
  $resourcesV2Source = Join-Path $input 'app-v2\resources'
  $vcRuntimeSource = Join-Path $input 'vc-runtime'
  $vcRuntimeNames = @('msvcp140.dll', 'vcruntime140.dll', 'vcruntime140_1.dll')
  foreach ($path in @($appV1Source, $connectorV1Source, $appV2Source, $connectorV2Source)) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Read-only mapped input is missing: $path" }
  }
  foreach ($path in @($resourcesV1Source, $resourcesV2Source, $vcRuntimeSource)) {
    if (-not (Test-Path -LiteralPath $path -PathType Container)) { throw "Read-only mapped app resources are missing: $path" }
  }
  foreach ($name in $vcRuntimeNames) {
    $path = Join-Path $vcRuntimeSource $name
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Read-only mapped VC runtime DLL is missing: $path" }
  }
  Ensure-WebView2Runtime
  foreach ($name in @('claude', 'opencode', 'codex')) {
    $script:CliAvailability[$name] = [bool](Get-Command $name -ErrorAction SilentlyContinue)
  }
  $availabilityParts = @()
  foreach ($entry in ($script:CliAvailability.GetEnumerator() | Sort-Object Name)) { $availabilityParts += ($entry.Name + '=' + $entry.Value) }
  $availability = $availabilityParts -join ', '
  Write-Log ('Stock guest CLI availability before any test stub: ' + $availability)

  $workspace = Join-Path $env:USERPROFILE 'EntropIA-S13'
  $v1Folder = Join-Path $workspace 'WindowsApps\HumaLab.EntropIALite_1.9.17.0_x64__b16na7gwepwme\app'
  $v2Folder = Join-Path $workspace 'WindowsApps\HumaLab.EntropIALite_1.9.18.0_x64__b16na7gwepwme\app'
  $retiredConnector = Join-Path $workspace 'WindowsApps\HumaLab.EntropIALite_1.9.16.0_x64__b16na7gwepwme\app\entropia-agent-connector.exe'
  [System.IO.Directory]::CreateDirectory($v1Folder) | Out-Null
  [System.IO.Directory]::CreateDirectory($v2Folder) | Out-Null
  Copy-Item -LiteralPath $appV1Source -Destination (Join-Path $v1Folder 'entropia-pro-desktop.exe')
  Copy-Item -LiteralPath $connectorV1Source -Destination (Join-Path $v1Folder 'entropia-agent-connector.exe')
  Copy-Item -LiteralPath $resourcesV1Source -Destination $v1Folder -Recurse
  Copy-Item -LiteralPath $appV2Source -Destination (Join-Path $v2Folder 'entropia-pro-desktop.exe')
  Copy-Item -LiteralPath $connectorV2Source -Destination (Join-Path $v2Folder 'entropia-agent-connector.exe')
  Copy-Item -LiteralPath $resourcesV2Source -Destination $v2Folder -Recurse
  foreach ($name in $vcRuntimeNames) {
    Copy-Item -LiteralPath (Join-Path $vcRuntimeSource $name) -Destination $v1Folder
    Copy-Item -LiteralPath (Join-Path $vcRuntimeSource $name) -Destination $v2Folder
    $sysDll = Join-Path "$env:WINDIR\System32" $name
    if (-not (Test-Path -LiteralPath $sysDll)) { Copy-Item -LiteralPath (Join-Path $vcRuntimeSource $name) -Destination $sysDll }
  }
  foreach ($path in @((Join-Path $v1Folder 'resources\provider-compatibility.json'), (Join-Path $v2Folder 'resources\provider-compatibility.json'))) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "App resource copy is incomplete: $path" }
  }
  $script:AppV1 = Join-Path $v1Folder 'entropia-pro-desktop.exe'
  $script:AppV2 = Join-Path $v2Folder 'entropia-pro-desktop.exe'
  $connectorHashV1 = (Get-FileHash -LiteralPath (Join-Path $v1Folder 'entropia-agent-connector.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
  $connectorHashV2 = (Get-FileHash -LiteralPath (Join-Path $v2Folder 'entropia-agent-connector.exe') -Algorithm SHA256).Hash.ToLowerInvariant()
  if ($connectorHashV1 -ceq $connectorHashV2) { throw 'v1 and v2 staged inputs are not distinct connector binaries' }
  Write-Log "Guest app folders prepared: v1=$v1Folder; v2=$v2Folder; connector hashes $connectorHashV1 -> $connectorHashV2"

  if (-not $script:CliAvailability.claude) {
    $script:CurrentStep = 'prepare in-guest pairing CLI test double'
    $stubDir = Join-Path $workspace 'cli-stub'
    [System.IO.Directory]::CreateDirectory($stubDir) | Out-Null
    $stub = Join-Path $stubDir 'claude.exe'
    $stubSource = Join-Path $PSScriptRoot 'claude-cli-stub.cs'
    if (-not (Test-Path -LiteralPath $stubSource -PathType Leaf)) { throw "Mapped E2E stub source is missing: $stubSource" }
    Add-Type -Path $stubSource -OutputAssembly $stub -OutputType ConsoleApplication
    $env:ENTROPIA_E2E_CLI_LOG = Join-Path $script:OutputDirectory 'pairing-cli-args.tsv'
    $env:PATH = $stubDir + ';' + $env:PATH
    Write-Log 'Claude Code is absent; an in-guest .NET stub captures the real app installer arguments and returns success. No CLI was installed or launched from the host.'
  } else {
    Write-Log 'Claude Code is present in the stock guest; the app will invoke that guest-local CLI for pairing.'
  }
  Remove-Item Env:ENTROPIA_DEV_PROFILE -ErrorAction SilentlyContinue
  $wv2Policy = 'HKLM:\SOFTWARE\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments'
  New-Item -Path $wv2Policy -Force | Out-Null
  Set-ItemProperty -Path $wv2Policy -Name '*' -Value '--remote-debugging-port=9333 --remote-allow-origins=*' -Type String
  $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9333 --remote-allow-origins=*'

  Connect-UiAssistant

  $stableV1 = Get-StagedPath $env:USERPROFILE (Join-Path $v1Folder 'entropia-agent-connector.exe')
  $stableHashV1 = Assert-StagedGeneration $stableV1 $connectorHashV1
  if ($stableV1.StartsWith($v1Folder, [StringComparison]::OrdinalIgnoreCase) -or $stableV1.StartsWith($v2Folder, [StringComparison]::OrdinalIgnoreCase)) {
    throw "Pairing path is not outside the replaceable app folders: $stableV1"
  }
  if (-not $script:CliAvailability.claude) {
    $rows = @(Get-Content -LiteralPath $env:ENTROPIA_E2E_CLI_LOG)
    $tab = [string][char]9
    $prefix = ('mcp{0}add{0}-s{0}user{0}entropia{0}--{0}' -f $tab)
    $add = @($rows | Where-Object { $_.StartsWith($prefix, [StringComparison]::Ordinal) })
    if ($add.Count -ne 1) { throw ('Expected one Claude mcp add invocation in the stub log; saw ' + $rows.Count + ' total rows') }
    $arguments = $add[0] -split $tab
    if ($arguments.Count -lt 9 -or $arguments[6] -cne $stableV1 -or $arguments[7] -cne '--client' -or $arguments[8] -cne $script:ClientId) {
      throw ('Pairing CLI did not receive the verified stable path and paired client id: ' + $add[0])
    }
  } else {
    Write-Log 'Real Claude CLI ran; the stable path is independently verified by app-side staging; its private client config is not read by this harness.'
  }
  $pairEvidence = 'client=' + $script:ClientId + '; path=' + $stableV1 + '; SHA256=' + $stableHashV1 + '; published record and staged bytes verified; path passed to Claude mcp add'
  Record-Pass 'new Windows pairing registers verified stable path' $pairEvidence
  Stop-App

  $script:CurrentStep = 'seed and migrate generation one configs'
  Seed-Configs $script:ClientId $retiredConnector
  $claudeAlias = ConvertTo-Json -InputObject 'entropia-agent-connector.exe' -Compress
  $oldRetiredJson = ConvertTo-Json -InputObject $retiredConnector -Compress
  $stableV1Json = ConvertTo-Json -InputObject $stableV1 -Compress
  $expectedV1 = @{
    claude = $script:Before.claude.Replace('"command": "entropia-agent-connector.exe"', ('"command": ' + $stableV1Json))
    opencode = $script:Before.opencode.Replace(('"command": [' + $oldRetiredJson + ','), ('"command": [' + $stableV1Json + ','))
    codex = $script:Before.codex.Replace(('command = ' + $oldRetiredJson + ' # old family path'), ('command = ' + $stableV1Json + ' # old family path'))
  }
  if ($script:Before.opencode -notlike "*${oldRetiredJson}*") { throw 'OpenCode fixture does not contain the intended retired connector path' }
  $v1Page = Start-App $script:AppV1 'migration-v1'
  Connect-Cdp $v1Page
  foreach ($key in @('claude', 'opencode', 'codex')) {
    $deadline = [DateTime]::UtcNow.AddSeconds(45)
    while ([DateTime]::UtcNow -lt $deadline) {
      try {
        if ([System.IO.File]::ReadAllText($script:ConfigPaths[$key]) -ceq $expectedV1[$key]) { break }
      } catch { }
      Start-Sleep -Milliseconds 250
    }
    Assert-ConfigBytes $key $script:ConfigPaths[$key] $expectedV1[$key]
  }
  Assert-ConfigBytes 'OpenCode JSONC untouched' $script:ConfigPaths.jsonc $script:Before.jsonc
  $stableHashV1AfterMigration = Assert-StagedGeneration $stableV1 $connectorHashV1
  Record-Pass 'startup config migration v1' "Claude alias, OpenCode retired same-family path and Codex alias now use $stableV1; only each entropia command bytes changed; opencode.jsonc byte-identical; SHA256=$stableHashV1AfterMigration"

  $script:CurrentStep = 'verify active MCP session before app folder swap'
  $script:Connector = New-McpProcess $stableV1 $script:ClientId
  $initialize = Send-Mcp 'initialize' @{ protocolVersion = '2025-06-18'; capabilities = @{}; clientInfo = @{ name = 's13-sandbox-stdio'; version = '1' } }
  Assert-NoMcpError $initialize 'initialize'
  $script:Connector.StandardInput.WriteLine('{"jsonrpc":"2.0","method":"notifications/initialized"}')
  $script:Connector.StandardInput.Flush()
  $firstRead = Test-McpAliveAndRead '1.9.17'
  $samePid = $firstRead.pid
  $sameStartTicks = $firstRead.startTicks
  $activeEvidence = 'pid=' + $samePid + '; startTicks=' + $sameStartTicks + '; ping/tools/list (' + $firstRead.toolCount + ' tools)/collections_list succeeded; client=' + $script:ClientId
  Record-Pass 'real connector session is active before app swap' $activeEvidence
  Stop-App
  if ($script:Connector.HasExited -or $script:Connector.Id -ne $samePid -or $script:Connector.StartTime.ToUniversalTime().Ticks -ne $sameStartTicks) {
    throw 'Staged connector process changed or exited when v1 app stopped'
  }
  $closedPing = Send-Mcp 'ping' @{}
  Assert-NoMcpError $closedPing 'ping while app closed'
  $closedRead = Send-Mcp 'tools/call' @{ name = 'collections_list'; arguments = @{} }
  if ($script:Connector.HasExited) { throw 'Staged connector exited while app was stopped' }
  $closedReadJson = $closedRead | ConvertTo-Json -Depth 6 -Compress
  Write-Log ('While app stopped, same connector PID ' + $samePid + ' remained alive; ping succeeded; collections_list returned ' + $closedReadJson)
  Start-Sleep -Seconds 4

  $script:CurrentStep = 'launch v2 app folder and verify second-generation migration'
  $v2Page = Start-App $script:AppV2 'migration-v2'
  Connect-Cdp $v2Page
  $stableV2 = Get-StagedPath $env:USERPROFILE (Join-Path $v2Folder 'entropia-agent-connector.exe')
  $v2Deadline = [DateTime]::UtcNow.AddSeconds(30)
  while (-not ((Test-Path -LiteralPath $stableV2) -and (Test-Path -LiteralPath ($stableV2 + '.published'))) -and [DateTime]::UtcNow -lt $v2Deadline) {
    Start-Sleep -Milliseconds 500
  }
  $stableHashV2 = Assert-StagedGeneration $stableV2 $connectorHashV2
  $stableV2Json = ConvertTo-Json -InputObject $stableV2 -Compress
  $expectedV2 = @{
    claude = $expectedV1.claude.Replace($stableV1Json, $stableV2Json)
    opencode = $expectedV1.opencode.Replace($stableV1Json, $stableV2Json)
    codex = $expectedV1.codex.Replace($stableV1Json, $stableV2Json)
  }
  foreach ($key in @('claude', 'opencode', 'codex')) {
    $deadline = [DateTime]::UtcNow.AddSeconds(45)
    while ([DateTime]::UtcNow -lt $deadline) {
      try {
        if ([System.IO.File]::ReadAllText($script:ConfigPaths[$key]) -ceq $expectedV2[$key]) { break }
      } catch { }
      Start-Sleep -Milliseconds 250
    }
    Assert-ConfigBytes $key $script:ConfigPaths[$key] $expectedV2[$key]
  }
  Assert-ConfigBytes 'OpenCode JSONC untouched after v2' $script:ConfigPaths.jsonc $script:Before.jsonc
  $migrationV2Evidence = 'Claude/OpenCode/Codex now point from verified v1 generation to ' + $stableV2 + '; unrelated bytes preserved; opencode.jsonc byte-identical; SHA256=' + $stableHashV2
  Record-Pass 'startup second-generation migration v1 to v2' $migrationV2Evidence

  $appPath = (Get-Process -Id $script:App.Id).Path
  if ($appPath -ine $script:AppV2) { throw ('New app process did not run from the second app folder: expected=' + $script:AppV2 + ', actual=' + $appPath) }
  $deadline = [DateTime]::UtcNow.AddSeconds(90)
  $reconnected = $null
  while ([DateTime]::UtcNow -lt $deadline) {
    if ($script:Connector.HasExited) { throw ('Staged connector exited during v2 app start (pid=' + $samePid + ')') }
    if ($script:Connector.Id -ne $samePid -or $script:Connector.StartTime.ToUniversalTime().Ticks -ne $sameStartTicks) { throw 'Connector process identity changed during app folder swap' }
    try {
      $candidate = Test-McpAliveAndRead '1.9.17'
      $reconnected = $candidate
      break
    } catch {
      Start-Sleep -Seconds 1
    }
  }
  if (-not $reconnected) { throw "Existing connector PID $samePid did not reconnect and serve collections_list after v2 app start" }
  if ($reconnected.pid -ne $samePid -or $reconnected.startTicks -ne $sameStartTicks) { throw 'MCP proof came from a different connector process after swap' }
  $appPath = (Get-Process -Id $script:App.Id).Path
  if ($appPath -ine $script:AppV2) { throw "App v2 process path mismatch after reconnect: $appPath" }
  $survivalEvidence = 'same staged connector PID=' + $samePid + ' startTicks=' + $sameStartTicks + '; app stopped and restarted from ' + $appPath + '; ping/tools/list (' + $reconnected.toolCount + ' tools)/collections_list all succeeded; client id unchanged=' + $script:ClientId
  Record-Pass 'live MCP session survives app folder swap without re-pairing' $survivalEvidence
  Write-Log "Final connector path: $stableV1 (still the original process); v2 app's newly staged generation: $stableV2"
} catch {
  $script:Failure = [pscustomobject]@{ step = $script:CurrentStep; message = $_.Exception.Message; detail = ($_ | Out-String) }
  Write-Log ('FAIL at [' + $script:CurrentStep + ']: ' + $_.Exception.Message)
  if ($script:App -and $script:AppLabel) { Write-Log (Get-ProcessLog $script:AppLabel) }
} finally {
  try { Stop-Connector } catch { Write-Log ('Connector cleanup warning: ' + $_.Exception.Message) }
  try { Stop-App } catch { Write-Log ('App cleanup warning: ' + $_.Exception.Message) }
  if ($script:CdpSocket) { try { $script:CdpSocket.Dispose() } catch { } }
  $status = if ($script:Failure -or $script:Rows.Count -lt 4) { 'failed' } else { 'passed' }
  $result = [pscustomobject]@{
    status = $status
    currentStep = $script:CurrentStep
    rows = @($script:Rows)
    failure = $script:Failure
    cliAvailabilityInStockGuest = $script:CliAvailability
    clientId = $script:ClientId
    sandboxUser = $env:USERNAME
    appVersion = '1.9.17 (same current app binary copied into two disposable app folders)'
    connectorV1Sha256 = if ($connectorHashV1) { $connectorHashV1 } else { $null }
    connectorV2Sha256 = if ($connectorHashV2) { $connectorHashV2 } else { $null }
    log = $script:LogPath
  }
  try {
    [System.IO.File]::WriteAllText((Join-Path $script:OutputDirectory 'result.json'), ($result | ConvertTo-Json -Depth 10), [System.Text.UTF8Encoding]::new($false))
    $failureJson = $script:Failure | ConvertTo-Json -Compress -Depth 5
    Write-Log ('Guest result: {0}; passes={1}; failure={2}' -f $status, $script:Rows.Count, $failureJson)
  } catch {
    Write-Host ('Could not write guest result file: ' + $_.Exception.Message)
  }
  try {
    $shutdown = Join-Path $env:WINDIR 'System32\shutdown.exe'
    & $shutdown /s /t 5 /c 'EntropIA S13 disposable sandbox run complete' | Out-Null
  } catch {
    Write-Host ('Guest shutdown request failed: {0}' -f $_.Exception.Message)
  }
}
