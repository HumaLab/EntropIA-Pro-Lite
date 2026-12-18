# SYSTEM-side, disposable guest only. In this order:
#   1. verify the transferred archive hash;
#   2. validate the UNSIGNED fixture identity (names, versions, capabilities, entries, connector hash);
#   3. locate (or install from Microsoft) SignTool and check it is Microsoft-signed;
#   4. create a locally generated NON-EXPORTABLE test certificate and trust only its public part in
#      LocalMachine\TrustedPeople of this guest (never Root);
#   5. sign copies of the packages and re-validate them.
# The private key is never read, exported or printed; SignTool uses it through the certificate store.
param([Parameter(Mandatory = $true)][ValidatePattern('^[0-9a-f]{64}$')][string]$ZipSha256)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
. (Join-Path $PSScriptRoot 'gate-common.ps1')
Assert-GateSystem
Add-Type -AssemblyName System.IO.Compression.FileSystem
Add-Type -AssemblyName System.Security

$zipPath = Join-Path $script:GateRoot 'incoming\fixtures.zip'
$work = Join-Path $script:GateRoot 'work'
New-Item -ItemType Directory -Force -Path $work | Out-Null
$maxMember = 100MB
# Same selection patterns as gate_ssm.py check-zip.
$v1Pattern = '(^|/)[^/]*1\.0\.0\.0[^/]*\.msix$'
$v2Pattern = '(^|/)[^/]*1\.0\.1\.0[^/]*\.msix$'
$runnerPattern = '(^|/)run-msix-lifecycle\.ps1$'
$allowedEntry = '^(\[Content_Types\]\.xml|%5BContent_Types%5D\.xml|AppxManifest\.xml|AppxBlockMap\.xml|entropia-agent-connector\.exe|Assets/[A-Za-z0-9_.-]+\.png|AppxMetadata/CodeIntegrity\.cat|AppxSignature\.p7x)$'

function Copy-ZipEntry($Entry, [string]$Destination) {
  if ($Entry.Length -gt $maxMember) { throw "Entry too large: $($Entry.FullName)" }
  $in = $Entry.Open()
  try {
    $outStream = [IO.File]::Open($Destination, 'Create', 'Write', 'None')
    try { $in.CopyTo($outStream) } finally { $outStream.Dispose() }
  } finally { $in.Dispose() }
}

function Get-StreamSha256([IO.Stream]$Stream) {
  $sha = [Security.Cryptography.SHA256]::Create()
  try { return ([BitConverter]::ToString($sha.ComputeHash($Stream))).Replace('-', '').ToLowerInvariant() } finally { $sha.Dispose() }
}

# Validates one fixture package and returns facts. Throws on any mismatch.
function Assert-FixturePackage([string]$Path, [string]$Version, [bool]$Signed) {
  $zip = [IO.Compression.ZipFile]::OpenRead($Path)
  try {
    foreach ($entry in $zip.Entries) {
      if ($entry.FullName -notmatch $allowedEntry) { throw "Unexpected entry '$($entry.FullName)' in $Path" }
    }
    $hasSignature = $null -ne $zip.GetEntry('AppxSignature.p7x')
    if ($hasSignature -ne $Signed) { throw "Signature presence is $hasSignature in $Path, expected $Signed" }
    $manifestEntry = $zip.GetEntry('AppxManifest.xml')
    if (-not $manifestEntry) { throw "No AppxManifest.xml in $Path" }
    $settings = New-Object Xml.XmlReaderSettings
    $settings.DtdProcessing = [Xml.DtdProcessing]::Prohibit
    $settings.XmlResolver = $null
    $stream = $manifestEntry.Open()
    $doc = New-Object Xml.XmlDocument
    $doc.XmlResolver = $null
    try { $reader = [Xml.XmlReader]::Create($stream, $settings); try { $doc.Load($reader) } finally { $reader.Dispose() } } finally { $stream.Dispose() }
    $id = $doc.SelectSingleNode("/*[local-name()='Package']/*[local-name()='Identity']")
    if (-not $id) { throw "No package identity in $Path" }
    $problems = New-Object System.Collections.Generic.List[string]
    if ($id.GetAttribute('Name') -cne $script:FixtureName) { $problems.Add('Name') }
    if ($id.GetAttribute('Publisher') -cne $script:FixturePublisher) { $problems.Add('Publisher') }
    if ($id.GetAttribute('Version') -cne $Version) { $problems.Add('Version') }
    if ($id.GetAttribute('ProcessorArchitecture') -cne 'x64') { $problems.Add('ProcessorArchitecture') }
    $caps = @($doc.SelectNodes("//*[local-name()='Capabilities']/*"))
    if ($caps.Count -ne 1 -or $caps[0].GetAttribute('Name') -cne 'runFullTrust') { $problems.Add('Capabilities (only runFullTrust allowed)') }
    $deps = @($doc.SelectNodes("//*[local-name()='Dependencies']/*"))
    if ($deps.Count -ne 1 -or $deps[0].LocalName -cne 'TargetDeviceFamily' -or $deps[0].GetAttribute('MinVersion') -cne '10.0.17763.0') { $problems.Add('Dependencies (only TargetDeviceFamily allowed; the guest has no package dependencies)') }
    $apps = @($doc.SelectNodes("//*[local-name()='Applications']/*[local-name()='Application']"))
    if ($apps.Count -ne 1 -or $apps[0].GetAttribute('Executable') -cne 'entropia-agent-connector.exe' -or
        $apps[0].GetAttribute('EntryPoint') -cne 'Windows.FullTrustApplication') { $problems.Add('Application') }
    if ($doc.SelectNodes("//*[local-name()='Extensions']").Count -ne 0 -or $doc.SelectNodes("//*[local-name()='AppExecutionAlias']").Count -ne 0) {
      $problems.Add('Extensions/AppExecutionAlias present (no production registrations allowed)')
    }
    if ($problems.Count) { throw "Fixture identity mismatch in ${Path}: $($problems -join ', ')" }
    $payload = $zip.GetEntry('entropia-agent-connector.exe')
    if (-not $payload) { throw "No connector payload in $Path" }
    $payloadStream = $payload.Open()
    try { $connectorSha = Get-StreamSha256 $payloadStream } finally { $payloadStream.Dispose() }
    return [pscustomobject]@{ Name = $id.GetAttribute('Name'); Version = $id.GetAttribute('Version'); ConnectorSha256 = $connectorSha }
  } finally { $zip.Dispose() }
}

# ---- 1. archive hash -----------------------------------------------------------------------
if (-not (Test-Path -LiteralPath $zipPath)) { throw "Transferred archive is missing: $zipPath" }
$zipHash = Get-Sha256 $zipPath
if ($zipHash -ne $ZipSha256) { throw "Archive sha256 $zipHash differs from the expected $ZipSha256" }
Write-Output "ARCHIVE sha256=$zipHash bytes=$((Get-Item -LiteralPath $zipPath).Length)"

# ---- 2. extract fixed names, validate identity BEFORE any trust or signing --------------------
$archive = [IO.Compression.ZipFile]::OpenRead($zipPath)
try {
  foreach ($entry in $archive.Entries) {
    if ($entry.FullName.StartsWith('/') -or $entry.FullName.Contains('\') -or $entry.FullName -match '(^|/)\.\.(/|$)' -or $entry.FullName -match '^[A-Za-z]:') {
      throw "Unsafe archive entry name: $($entry.FullName)"
    }
  }
  $files = @($archive.Entries | Where-Object { $_.Name })
  $pick = {
    param([string]$Pattern)
    $found = @($files | Where-Object { $_.FullName -match $Pattern })
    if ($found.Count -ne 1) { throw "Expected exactly one archive entry matching $Pattern, found $($found.Count)" }
    return $found[0]
  }
  $e1 = & $pick $v1Pattern
  $e2 = & $pick $v2Pattern
  $er = & $pick $runnerPattern
  Copy-ZipEntry $e1 (Join-Path $work 'v1.unsigned.msix')
  Copy-ZipEntry $e2 (Join-Path $work 'v2.unsigned.msix')
  Copy-ZipEntry $er (Join-Path $work 'run-msix-lifecycle.from-zip.ps1')
} finally { $archive.Dispose() }

$f1 = Assert-FixturePackage (Join-Path $work 'v1.unsigned.msix') '1.0.0.0' $false
$f2 = Assert-FixturePackage (Join-Path $work 'v2.unsigned.msix') '1.0.1.0' $false
if ($f1.ConnectorSha256 -ne $f2.ConnectorSha256) { throw 'The two fixtures carry different connector binaries.' }
Write-Output "FIXTURE-IDENTITY: OK name=$($f1.Name) publisher='$($script:FixturePublisher)' v1=$($f1.Version) v2=$($f2.Version) arch=x64 capabilities=runFullTrust only, no aliases/extensions/dependencies, unsigned"
Write-Output "FIXTURE unsigned v1 sha256=$(Get-Sha256 (Join-Path $work 'v1.unsigned.msix')) v2 sha256=$(Get-Sha256 (Join-Path $work 'v2.unsigned.msix')) connector sha256=$($f1.ConnectorSha256)"

# Connector for the unpackaged host in the runner: extracted from the fixture, checked as PE x64.
$connector = Join-Path $work 'entropia-agent-connector.exe'
$zip1 = [IO.Compression.ZipFile]::OpenRead((Join-Path $work 'v1.unsigned.msix'))
try { Copy-ZipEntry ($zip1.GetEntry('entropia-agent-connector.exe')) $connector } finally { $zip1.Dispose() }
if ((Get-Sha256 $connector) -ne $f1.ConnectorSha256) { throw 'Extracted connector differs from the packed payload.' }
$bytes = [IO.File]::ReadAllBytes($connector)
$peOffset = [BitConverter]::ToInt32($bytes, 0x3C)
if ($bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A -or [BitConverter]::ToUInt32($bytes, $peOffset) -ne 0x00004550 -or
    [BitConverter]::ToUInt16($bytes, $peOffset + 4) -ne 0x8664) { throw 'Connector is not a PE x64 executable.' }
Write-Output 'CONNECTOR: PE x64 extracted from the fixture, hash matches the packed payload'
$bundled = Join-Path $script:GateRoot 'bin\run-msix-lifecycle.ps1'
if ((Get-Sha256 $bundled) -eq (Get-Sha256 (Join-Path $work 'run-msix-lifecycle.from-zip.ps1'))) {
  Write-Output 'RUNNER: bundle copy is byte-identical to the one inside the uploaded zip'
} else {
  Write-Output 'RUNNER: bundle copy DIFFERS from the one inside the uploaded zip; the reviewed bundle copy is the one that runs'
}

# ---- 3. SignTool -----------------------------------------------------------------------------
function Assert-MicrosoftSigned([string]$Path) {
  $sig = Get-AuthenticodeSignature -LiteralPath $Path
  if ($sig.Status -ne 'Valid') { throw "$Path Authenticode status is $($sig.Status)" }
  if ($sig.SignerCertificate.Subject -notmatch 'O=Microsoft Corporation') { throw "$Path is not signed by Microsoft: $($sig.SignerCertificate.Subject)" }
}

function Find-SignTool {
  $roots = @("${env:ProgramFiles(x86)}\Windows Kits\10\bin", "$env:ProgramFiles\Windows Kits\10\bin") | Where-Object { Test-Path -LiteralPath $_ }
  $candidates = foreach ($r in $roots) {
    Get-ChildItem -LiteralPath $r -Directory -ErrorAction SilentlyContinue | ForEach-Object {
      $exe = Join-Path $_.FullName 'x64\signtool.exe'
      $ver = $null
      if ([version]::TryParse($_.Name, [ref]$ver) -and (Test-Path -LiteralPath $exe)) { [pscustomobject]@{ Path = $exe; Version = $ver } }
    }
  }
  $best = @($candidates | Sort-Object Version -Descending | Select-Object -First 1)
  if ($best.Count) { return $best[0].Path }
  return $null
}

$signtool = Find-SignTool
if ($signtool) {
  Write-Output "SIGNTOOL: using the SDK already present: $signtool"
} else {
  $urlFile = Join-Path $script:GateRoot 'bin\sdk-url.txt'
  if (-not (Test-Path -LiteralPath $urlFile)) {
    throw 'SIGNTOOL-OBSTACLE: no Windows SDK SignTool in this guest and no official installer URL was supplied (set ENTROPIA_GATE_SDK_URL to the https download link from Microsoft''s Windows SDK page and rerun). Nothing was signed or trusted.'
  }
  $url = (Get-Content -LiteralPath $urlFile -Raw).Trim()
  if ($url -notmatch '^https://[A-Za-z0-9./_?=&%-]+$') { throw 'SDK installer URL is not a plain https URL.' }
  [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
  $setup = Join-Path $work 'winsdksetup.exe'
  $response = Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $setup -PassThru -MaximumRedirection 5
  $finalHost = $response.BaseResponse.ResponseUri.Host
  if ($finalHost -ne 'microsoft.com' -and -not $finalHost.EndsWith('.microsoft.com')) { throw "SDK download resolved to a non-Microsoft host: $finalHost" }
  Assert-MicrosoftSigned $setup
  Write-Output "SIGNTOOL: official installer downloaded from $finalHost, Authenticode valid, signer Microsoft Corporation; installing signing + UWP MSIX tools"
  $install = Start-Process -FilePath $setup -ArgumentList '/features', 'OptionId.SigningTools', 'OptionId.UWPManaged', '/quiet', '/norestart', '/ceip', 'off' -PassThru
  if (-not $install.WaitForExit(900000)) { $install.Kill(); throw 'SIGNTOOL-OBSTACLE: SDK installer did not finish within 15 minutes.' }
  if ($install.ExitCode -ne 0) { throw "SIGNTOOL-OBSTACLE: SDK installer exited $($install.ExitCode); the OptionId.SigningTools/OptionId.UWPManaged features may differ for this SDK build." }
  $signtool = Find-SignTool
  if (-not $signtool) { throw 'SIGNTOOL-OBSTACLE: installer succeeded but no signtool.exe was found under Windows Kits\10\bin.' }
}
Assert-MicrosoftSigned $signtool
$appxSip = Join-Path (Split-Path -Parent $signtool) 'appxsip.dll'
Write-Output "SIGNTOOL-READY path=$signtool sha256=$(Get-Sha256 $signtool) appxsip=$(Test-Path -LiteralPath $appxSip) signer=Microsoft Corporation (Authenticode valid)"

# ---- 4. test-only certificate: local, non-exportable, trusted only in this guest ---------------
$existing = @(Get-ChildItem Cert:\LocalMachine\My, Cert:\LocalMachine\TrustedPeople | Where-Object { $_.Subject -ceq $script:FixturePublisher })
if ($existing.Count) { throw 'A certificate with the fixture publisher subject already exists in this guest; use a fresh disposable guest.' }
$cert = New-SelfSignedCertificate -Type Custom -Subject $script:FixturePublisher -KeyUsage DigitalSignature `
  -KeyAlgorithm RSA -KeyLength 3072 -HashAlgorithm SHA256 -KeyExportPolicy NonExportable `
  -FriendlyName 'Entropia T12 gate (test only, disposable guest)' -NotAfter (Get-Date).AddHours(6) `
  -CertStoreLocation 'Cert:\LocalMachine\My' -TextExtension @('2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}')
if ($cert.Subject -cne $script:FixturePublisher) { throw "Certificate subject '$($cert.Subject)' differs from the package publisher." }
$cer = Join-Path $work 'gate-test-public.cer'
Export-Certificate -Cert $cert -FilePath $cer -Type CERT | Out-Null   # public certificate only
$imported = Import-Certificate -FilePath $cer -CertStoreLocation 'Cert:\LocalMachine\TrustedPeople'
if ($imported.Thumbprint -ne $cert.Thumbprint) { throw 'Imported certificate thumbprint differs.' }
Write-Output "TEST-CERT thumbprint=$($cert.Thumbprint) subject='$($cert.Subject)' notAfter=$($cert.NotAfter.ToUniversalTime().ToString('o')) exportable=no stores=LocalMachine\My (key) + LocalMachine\TrustedPeople (public only); Root untouched"

# ---- 5. sign copies, verify signer, re-validate ----------------------------------------------
foreach ($pair in @(@('v1', '1.0.0.0'), @('v2', '1.0.1.0'))) {
  $unsigned = Join-Path $work "$($pair[0]).unsigned.msix"
  $signed = Join-Path $work "$($pair[0]).msix"
  Copy-Item -LiteralPath $unsigned -Destination $signed -Force
  $previousPreference = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'   # Windows PowerShell 5.1 turns native stderr into terminating errors under Stop
  try { $signOutput = & $signtool sign /fd SHA256 /sm /s My /sha1 $cert.Thumbprint $signed 2>&1; $signExit = $LASTEXITCODE } finally { $ErrorActionPreference = $previousPreference }
  if ($signExit -ne 0) { throw "signtool sign failed for $($pair[0]) ($signExit): $($signOutput -join ' ')" }
  $facts = Assert-FixturePackage $signed $pair[1] $true
  if ($facts.ConnectorSha256 -ne $f1.ConnectorSha256) { throw "Signed $($pair[0]) changed the connector payload." }
  $zip = [IO.Compression.ZipFile]::OpenRead($signed)
  try {
    $s = $zip.GetEntry('AppxSignature.p7x').Open()
    try { $ms = New-Object IO.MemoryStream; $s.CopyTo($ms); $raw = $ms.ToArray() } finally { $s.Dispose() }
  } finally { $zip.Dispose() }
  if ($raw.Length -lt 8 -or $raw[0] -ne 0x50 -or $raw[1] -ne 0x4B -or $raw[2] -ne 0x43 -or $raw[3] -ne 0x58) { throw "Unexpected signature container header in $($pair[0])" }
  $pkcs = New-Object byte[] ($raw.Length - 4)
  [Array]::Copy($raw, 4, $pkcs, 0, $pkcs.Length)
  $cms = New-Object Security.Cryptography.Pkcs.SignedCms
  $cms.Decode($pkcs)
  if ($cms.SignerInfos.Count -ne 1 -or $cms.SignerInfos[0].Certificate.Thumbprint -ne $cert.Thumbprint) { throw "Signer of $($pair[0]) is not the generated test certificate." }
  Write-Output "SIGNED $($pair[0]) version=$($pair[1]) sha256=$(Get-Sha256 $signed) signer=$($cert.Thumbprint)"
}
Write-Output "PREPARE-RESULT: PASS fixtures validated before trust; test certificate trusted only inside this guest; packages signed with SignTool from Microsoft"
