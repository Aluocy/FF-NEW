#requires -Version 7.0
[CmdletBinding()]
param(
    [ValidateSet('Test','Daily')][string]$Channel = 'Test',
    [Parameter(Mandatory)][string]$PythonZip,
    [Parameter(Mandatory)][string]$PostgresZip,
    [Parameter(Mandatory)][ValidatePattern('^[a-fA-F0-9]{64}$')][string]$PostgresSha256,
    [string]$VcRuntimeDir,
    [switch]$StageOnly
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).ProviderPath
$inputFile = (Resolve-Path -LiteralPath $PythonZip).ProviderPath
$node = (Get-Command node.exe -ErrorAction Stop).Source
$stage = Join-Path $root 'src-tauri/target/release-inputs/python-runtime'
[IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($stage)) | Out-Null
$stamp = Join-Path ([IO.Path]::GetDirectoryName($stage)) 'python-archive.sha256'
$hash = (Get-FileHash -LiteralPath $inputFile -Algorithm SHA256).Hash
if (Test-Path -LiteralPath $stage) {
    if (!(Test-Path -LiteralPath $stamp -PathType Leaf) -or (Get-Content -LiteralPath $stamp -Raw).Trim() -ine $hash) {
        throw "The staged Python runtime belongs to a different archive. Move the release-inputs folder aside and retry: $stage"
    }
} else {
    Expand-Archive -LiteralPath $inputFile -DestinationPath $stage
}
$python = Join-Path $stage 'python.exe'
if (!(Test-Path -LiteralPath $python -PathType Leaf)) { throw 'Use the official Windows x86-64 embeddable ZIP, with python.exe at its root.' }
$image = [IO.File]::ReadAllBytes($python)
if ($image.Length -lt 64 -or $image[0] -ne 77 -or $image[1] -ne 90) { throw 'The archive does not contain a Windows Python executable.' }
$pe = [BitConverter]::ToInt32($image,60)
if ($pe -lt 64 -or $pe -gt ($image.Length-6) -or [BitConverter]::ToUInt32($image,$pe) -ne 0x4550 -or [BitConverter]::ToUInt16($image,$pe+4) -ne 0x8664) { throw 'This installer needs the Windows x86-64 Python runtime.' }
& $python -I -B -c 'import csv, hashlib, json, xml.sax, zipfile, sys; print(sys.version)'
if ($LASTEXITCODE) { throw 'The embedded Python standard library could not be loaded.' }
[IO.File]::WriteAllText($stamp,$hash)
$postgresArgs = @{PostgresZip=$PostgresZip;PostgresSha256=$PostgresSha256}
if ($VcRuntimeDir) { $postgresArgs.VcRuntimeDir = $VcRuntimeDir }
& (Join-Path $PSScriptRoot 'Stage-MailPostgres.ps1') @postgresArgs
if ($StageOnly) { return }
& (Join-Path $PSScriptRoot 'Stage-CreativeRuntime.ps1')
Push-Location -LiteralPath $root
try {
    $config = if ($Channel -eq 'Daily') { @('--config','src-tauri/tauri.daily.release.conf.json') } else { @('--config','src-tauri/tauri.test.conf.json','--config','src-tauri/tauri.test.release.conf.json') }
    & $node 'node_modules/@tauri-apps/cli/tauri.js' build --target x86_64-pc-windows-msvc @config --bundles nsis
    if ($LASTEXITCODE) { throw "Installer build failed ($LASTEXITCODE)." }
    Write-Output (Join-Path $root 'src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis')
} finally { Pop-Location }
