# Build unsigned, test-only MSIX fixtures in OS temp. Does not sign or install.
param([Parameter(Mandatory = $true)][string]$Connector)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$repo = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '../../..')).Path
. (Join-Path $repo 'apps/desktop/src-tauri/scripts/store-msix-pro.ps1')
$connectorPath = (Resolve-Path -LiteralPath $Connector).Path
$makeappx = Find-StoreMsixMakeAppx
if (-not $makeappx) { throw 'Windows SDK x64 MakeAppx was not found.' }
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.IO.Compression.FileSystem

# Adapt the existing manifest generator, without any Store identity or aliases.
$script:ProStoreMsixExecutable = 'entropia-agent-connector.exe'
$script:ProStoreMsixApplicationId = 'ConnectorLifecycleFixture'
$script:ProStoreMsixDisplayName = 'Entropia connector lifecycle fixture'
$name = 'Entropia.E2E.ConnectorLifecycle'
$publisher = 'CN=Entropia E2E Connector Lifecycle Test Only'
$root = Join-Path ([System.IO.Path]::GetTempPath()) ('entropia-msix-fixture-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $root | Out-Null
Write-Host "Output directory: $root"
Write-Host "MakeAppx: $makeappx"
Write-Host "Connector SHA256: $((Get-FileHash -LiteralPath $connectorPath -Algorithm SHA256).Hash)"

foreach ($version in @('1.0.0.0', '1.0.1.0')) {
  $layout = Join-Path $root "layout-$version"
  $assets = Join-Path $layout 'Assets'
  New-Item -ItemType Directory -Path $assets -Force | Out-Null
  Copy-Item -LiteralPath $connectorPath -Destination (Join-Path $layout $script:ProStoreMsixExecutable)
  foreach ($asset in $script:ProStoreMsixAssetSizes.GetEnumerator()) {
    $bitmap = [System.Drawing.Bitmap]::new([int]$asset.Value[0], [int]$asset.Value[1])
    try {
      $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
      try { $graphics.Clear([System.Drawing.Color]::SteelBlue) } finally { $graphics.Dispose() }
      $bitmap.Save((Join-Path $assets $asset.Key), [System.Drawing.Imaging.ImageFormat]::Png)
    } finally { $bitmap.Dispose() }
  }
  $manifest = New-ProStoreMsixManifest -IdentityName $name -IdentityPublisher $publisher -PublisherDisplayName 'Entropia E2E Test Only' -StoreVersion $version
  $manifest.Save((Join-Path $layout 'AppxManifest.xml'))
  $output = Join-Path $root "connector-lifecycle-$version.msix"
  & $makeappx pack /d $layout /p $output
  if ($LASTEXITCODE -ne 0) { throw "MakeAppx pack failed for $version (exit $LASTEXITCODE)" }

  Assert-StoreMsixIconAssetsInArchive -ArchivePath $output -AssetsDirectory $assets
  $zip = [System.IO.Compression.ZipFile]::OpenRead($output)
  try {
    $entry = $zip.GetEntry('AppxManifest.xml')
    if (-not $entry -or $zip.GetEntry('AppxSignature.p7x')) { throw 'Packed manifest missing or package unexpectedly signed.' }
    $reader = [System.IO.StreamReader]::new($entry.Open())
    try { [xml]$packed = $reader.ReadToEnd() } finally { $reader.Dispose() }
    $id = $packed.SelectSingleNode("/*[local-name()='Package']/*[local-name()='Identity']")
    $app = $packed.SelectSingleNode("//*[local-name()='Applications']/*[local-name()='Application']")
    $family = $packed.SelectSingleNode("//*[local-name()='TargetDeviceFamily']")
    if ($id.GetAttribute('Name') -cne $name -or $id.GetAttribute('Publisher') -cne $publisher -or
        $id.GetAttribute('Version') -cne $version -or $id.GetAttribute('ProcessorArchitecture') -cne 'x64' -or
        $app.GetAttribute('EntryPoint') -cne 'Windows.FullTrustApplication' -or
        $app.GetAttribute('Executable') -cne $script:ProStoreMsixExecutable -or
        $family.GetAttribute('MinVersion') -cne '10.0.17763.0' -or
        $packed.SelectNodes("//*[local-name()='AppExecutionAlias']").Count -ne 0) { throw "Packed manifest mismatch for $version" }
    $payload = $zip.GetEntry($script:ProStoreMsixExecutable)
    if (-not $payload) { throw 'Packed connector missing.' }
    $stream = $payload.Open()
    try { $payloadHash = Get-Sha256HexFromStream -Stream $stream } finally { $stream.Dispose() }
    if ($payloadHash -ne (Get-FileHash -LiteralPath $connectorPath -Algorithm SHA256).Hash) { throw 'Packed connector differs from input.' }
    Write-Host "Packed manifest $version`: $($id.OuterXml); $($family.OuterXml); Application=$($app.GetAttribute('Executable'))/$($app.GetAttribute('EntryPoint')); aliases=0; unsigned=yes"
  } finally { $zip.Dispose() }
  Write-Host "MSIX $output SHA256 $((Get-FileHash -LiteralPath $output -Algorithm SHA256).Hash)"
}
