#requires -Version 7.0
[CmdletBinding()]
param([switch]$SkipCompile)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
Push-Location -LiteralPath $root
try {
    if (!$SkipCompile) {
        node node_modules/vue-tsc/bin/vue-tsc.js --noEmit -p creative/web/tsconfig.json
        if ($LASTEXITCODE) { throw 'Creative Vue type check failed.' }
        node node_modules/vite/bin/vite.js build --config creative/web/vite.config.ts
        if ($LASTEXITCODE) { throw 'Creative Vue build failed.' }
        cargo build --manifest-path creative/cloud/Cargo.toml --locked --release --package api --package worker
        if ($LASTEXITCODE) { throw 'Creative Rust build failed.' }
    }
    $output = Join-Path $root 'src-tauri/target/release-inputs/creative-runtime'
    if (Test-Path -LiteralPath $output) {
        $item = Get-Item -LiteralPath $output -Force
        $base = (Resolve-Path -LiteralPath (Join-Path $root 'src-tauri/target/release-inputs')).Path
        if ($item.FullName -ine (Join-Path $base 'creative-runtime') -or $item.Attributes.HasFlag([IO.FileAttributes]::ReparsePoint)) {
            throw 'Cannot replace a linked or external creative-runtime directory.'
        }
        Remove-Item -LiteralPath $item.FullName -Recurse -Force
    }
    $stage = $output
    $binaryRoot = Join-Path $root 'creative/cloud/target/release'
    foreach ($name in 'web','media-worker','scripts') { [IO.Directory]::CreateDirectory((Join-Path $stage $name)) | Out-Null }
    foreach ($name in 'api','worker') { Copy-Item -LiteralPath (Join-Path $binaryRoot ($name+'.exe')) -Destination $stage -Force }
    Copy-Item -LiteralPath 'creative/web/dist' -Destination (Join-Path $stage 'web') -Recurse -Force
    Copy-Item -LiteralPath 'creative/media-worker/main.py' -Destination (Join-Path $stage 'media-worker') -Force
    Copy-Item -LiteralPath 'creative/scripts/speak.ps1' -Destination (Join-Path $stage 'scripts') -Force
    $output
} finally { Pop-Location }
