#requires -Version 5.1
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$PostgresZip,
    [Parameter(Mandatory)][ValidatePattern('^[a-fA-F0-9]{64}$')][string]$PostgresSha256,
    [string]$VcRuntimeDir
)
$ErrorActionPreference = 'Stop'
$appRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).ProviderPath
$archive = (Resolve-Path -LiteralPath $PostgresZip).ProviderPath
$actualHash = (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash
if ($actualHash -ine $PostgresSha256) { throw 'PostgreSQL archive SHA-256 mismatch.' }
$inputs = Join-Path $appRoot 'src-tauri/target/release-inputs'
[IO.Directory]::CreateDirectory($inputs) | Out-Null
$destination = Join-Path $inputs 'postgres-runtime'
$scratch = Join-Path $inputs ('postgres-staging-' + [Guid]::NewGuid().ToString('N'))
$crt = @('vcruntime140.dll','vcruntime140_1.dll','msvcp140.dll')
if (Test-Path -LiteralPath $destination) {
    $stamp = Join-Path $destination 'source-sha256.txt'
    if (!(Test-Path -LiteralPath $stamp) -or (Get-Content -LiteralPath $stamp -Raw).Trim() -ine $actualHash) {
        throw "The staged PostgreSQL runtime belongs to another archive. Move it aside before staging: $destination"
    }
} else {
    [IO.Directory]::CreateDirectory($scratch) | Out-Null
    # This is the checksum-verified Windows x64 binary distribution from PostgreSQL's download page.
    $unzip = Join-Path $scratch 'archive'
    Expand-Archive -LiteralPath $archive -DestinationPath $unzip
    $candidates = @($unzip) + @(Get-ChildItem -LiteralPath $unzip -Directory | Select-Object -ExpandProperty FullName)
    $source = $candidates | Where-Object { Test-Path -LiteralPath (Join-Path $_ 'bin/postgres.exe') -PathType Leaf } | Select-Object -First 1
    if (!$source) { throw 'Use the Windows x64 PostgreSQL binary ZIP, containing pgsql/bin/postgres.exe.' }
    $payload = Join-Path $scratch 'postgres-runtime'
    [IO.Directory]::CreateDirectory($payload) | Out-Null
    foreach ($name in @('bin','lib','share')) { Copy-Item -LiteralPath (Join-Path $source $name) -Destination $payload -Recurse }
    foreach ($directory in @($unzip,$source)) {
        Get-ChildItem -LiteralPath $directory -File | Where-Object { $_.Name -match '(?i)license|licence|copyright|notice' } |
            ForEach-Object { Copy-Item -LiteralPath $_.FullName -Destination $payload }
    }
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '../resources/PostgreSQL-LICENSE.txt') -Destination $payload
    if ($VcRuntimeDir) {
        $runtime = (Resolve-Path -LiteralPath $VcRuntimeDir).ProviderPath
        Get-ChildItem -LiteralPath $runtime -File -Filter '*.dll' | ForEach-Object {
            if (!(Test-Path -LiteralPath (Join-Path $payload ('bin/' + $_.Name)))) {
                Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $payload 'bin')
            }
        }
    }
    foreach ($name in $crt) {
        if (!(Test-Path -LiteralPath (Join-Path $payload ('bin/' + $name)) -PathType Leaf)) {
            throw "Supply -VcRuntimeDir pointing to Microsoft's redistributable x64 Microsoft.VC*.CRT directory (missing $name)."
        }
    }
    [IO.File]::WriteAllText((Join-Path $payload 'source-sha256.txt'), $actualHash)
    Move-Item -LiteralPath $payload -Destination $destination
    $resolvedScratch = (Resolve-Path -LiteralPath $scratch).ProviderPath
    $expectedScratch = (Resolve-Path -LiteralPath $inputs).ProviderPath.TrimEnd('\') + '\postgres-staging-'
    if (!$resolvedScratch.StartsWith($expectedScratch,[StringComparison]::OrdinalIgnoreCase)) { throw 'Unexpected PostgreSQL staging directory.' }
    Remove-Item -LiteralPath $resolvedScratch -Recurse -Force
}

foreach ($name in @('postgres','initdb','pg_ctl','psql','pg_dump','pg_restore')) {
    $tool = Join-Path $destination ('bin/' + $name + '.exe')
    if (!(Test-Path -LiteralPath $tool -PathType Leaf)) { throw "Missing $tool" }
    $image = [IO.File]::ReadAllBytes($tool)
    if ($image.Length -lt 64 -or $image[0] -ne 77 -or $image[1] -ne 90) { throw "Not a Windows executable: $tool" }
    $header = [BitConverter]::ToInt32($image,60)
    if ($header -lt 64 -or $header -gt ($image.Length-6) -or [BitConverter]::ToUInt32($image,$header) -ne 0x4550 -or [BitConverter]::ToUInt16($image,$header+4) -ne 0x8664) { throw "Expected a Windows x64 PostgreSQL binary: $tool" }
    $version = & $tool --version
    if ($LASTEXITCODE -or $version -notmatch '\b18\.\d+\b') { throw "The Windows installer currently requires PostgreSQL 18.x: $tool ($version)" }
}
foreach ($name in $crt) {
    if (!(Test-Path -LiteralPath (Join-Path $destination ('bin/' + $name)) -PathType Leaf)) { throw "Staged app-local runtime is incomplete ($name)." }
}
if (!(Test-Path -LiteralPath (Join-Path $destination 'share/postgres.bki') -PathType Leaf)) { throw 'Staged PostgreSQL server data files are incomplete.' }
Write-Output $destination
