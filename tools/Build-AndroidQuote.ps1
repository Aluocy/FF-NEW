#requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})\.(0|[1-9][0-9]{0,2})$')][string]$Version,
    [switch]$DebugApk
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$project = Join-Path $root 'mobile/android-offline'
$gradle = (Get-Command gradle.bat -ErrorAction Stop).Source
if (!$DebugApk) {
    foreach ($name in 'CHIMON_ANDROID_KEYSTORE','CHIMON_ANDROID_STORE_PASSWORD','CHIMON_ANDROID_KEY_ALIAS','CHIMON_ANDROID_KEY_PASSWORD') {
        if (![Environment]::GetEnvironmentVariable($name)) { throw "Missing Android signing environment variable: $name" }
    }
}
$mode = if ($DebugApk) { 'debug' } else { 'release' }
Push-Location -LiteralPath $root
try {
    & node.exe node_modules/vue-tsc/bin/vue-tsc.js --noEmit
    if ($LASTEXITCODE) { throw 'Android quote TypeScript check failed.' }
    & node.exe node_modules/vite/bin/vite.js build --config vite.android-quote.config.ts
    if ($LASTEXITCODE) { throw 'Android quote web assets failed to build.' }
    & $gradle --no-daemon -p $project "assemble$mode" "-PchimonVersion=$Version"
    if ($LASTEXITCODE) { throw "Android APK build failed ($LASTEXITCODE)." }
    $apk = Join-Path $project "app/build/outputs/apk/$mode/app-$mode.apk"
    if (!(Test-Path -LiteralPath $apk -PathType Leaf)) { throw "Expected APK not found: $apk" }
    Write-Output $apk
} finally { Pop-Location }
