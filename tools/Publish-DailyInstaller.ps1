#requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
    [string]$AndroidApk,
    [switch]$WindowsOnly
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).ProviderPath
$base = Join-Path $root 'src-tauri/target/x86_64-pc-windows-msvc/release'
$outputParent = Join-Path $root 'releases'
$output = Join-Path $outputParent ('workbench-' + $Version)
if ($WindowsOnly -eq [bool]$AndroidApk) { throw 'Specify -AndroidApk for a joint release, or -WindowsOnly for a Windows-only delivery.' }
$androidArtifacts = @()
if (!$WindowsOnly) {
$apk = (Resolve-Path -LiteralPath $AndroidApk).ProviderPath
$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } elseif ($env:ANDROID_SDK_ROOT) { $env:ANDROID_SDK_ROOT } else { Join-Path $env:LOCALAPPDATA 'Android/Sdk' }
$sdkTools = Join-Path $sdk 'build-tools/35.0.0'
$signer = Join-Path $sdkTools 'apksigner.bat'
$aapt = Join-Path $sdkTools 'aapt.exe'
if (!(Test-Path -LiteralPath $signer -PathType Leaf) -or !(Test-Path -LiteralPath $aapt -PathType Leaf)) {
    throw "Install Android SDK Build-Tools 35.0.0 and check ANDROID_HOME: $sdkTools"
}
$cert = & $signer verify --print-certs $apk
if ($LASTEXITCODE) { throw 'Android APK signature verification failed.' }
$apkInfo = & $aapt dump badging $apk
$number = [version]$Version
$code = $number.Major * 1000000 + $number.Minor * 1000 + $number.Build
$expected = "package: name='com.chimon.outreach.quoteoffline' versionCode='$code' versionName='$Version'"
if ($LASTEXITCODE -or !($apkInfo | Where-Object { $_.StartsWith($expected, [StringComparison]::Ordinal) }) -or
    ($apkInfo | Where-Object { $_ -eq 'application-debuggable' })) {
    throw 'Android APK must be the signed offline quote release and match the Windows version.'
}
$assets = Get-Item -LiteralPath (Join-Path $root 'mobile/android-offline/app/build/generated/offlineAssets/quote/offline-quote.html')
if ((Get-Item -LiteralPath $apk).LastWriteTimeUtc -lt $assets.LastWriteTimeUtc) { throw 'Android APK predates the offline quote web build.' }
$fingerprintLine = @($cert | Where-Object { $_ -match '^Signer #1 certificate SHA-256 digest: ([a-fA-F0-9]{64})$' })
if ($fingerprintLine.Count -ne 1) { throw 'Cannot identify an Android signing certificate.' }
$fingerprint = ($fingerprintLine[0] -split ': ',2)[1].ToLowerInvariant()
$previous = if (Test-Path -LiteralPath $outputParent) {
    @(Get-ChildItem -LiteralPath $outputParent -Directory -Filter 'workbench-*' | Where-Object {
        Test-Path -LiteralPath (Join-Path $_.FullName 'SHA256SUMS.txt') -PathType Leaf
    })
} else { @() }
foreach($release in $previous) {
    $priorCert = Join-Path $release.FullName 'ANDROID-SIGNER-SHA256.txt'
    if (Test-Path -LiteralPath $priorCert -PathType Leaf) {
        $prior = (Get-Content -LiteralPath $priorCert -Raw).Trim()
        if ($prior -ne $fingerprint) { throw 'Android signing certificate changed. Use the original release key so the update preserves the installed app and data.' }
    }
    if ($release.Name -match '^workbench-(\d+\.\d+\.\d+)$' -and [version]$Matches[1] -ge $number) {
        throw 'Use a version greater than the previous workbench release.'
    }
}
}
$installer = @(Get-ChildItem -LiteralPath (Join-Path $base 'bundle/nsis') -File -Filter "*_$($Version)_x64-setup.exe")
if ($installer.Count -ne 1 -or $installer[0].VersionInfo.ProductVersion -ne $Version) { throw 'Installer missing or wrong version.' }
if ($installer[0].LastWriteTimeUtc -lt (Get-Item -LiteralPath (Join-Path $root 'dist/index.html')).LastWriteTimeUtc) { throw 'Installer predates this frontend build.' }
if (Test-Path -LiteralPath $output) { throw "Release folder already exists: $output" }

$stage = Join-Path $outputParent ('.workbench-release-' + [Guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($stage) | Out-Null
$installerName = 'Workbench-' + $Version + '-x64-Setup.exe'
$androidName = 'Workbench-' + $Version + '-Android-Quote.apk'
$certName = 'ANDROID-SIGNER-SHA256.txt'
$guideName = 'Workbench-1.0-Guide.html'
$migrationName = 'Workbench-1.0-Migration.zip'
$published = Join-Path $stage $installerName
Copy-Item -LiteralPath $installer[0].FullName -Destination $published
if ((Get-FileHash -LiteralPath $published).Hash -ne (Get-FileHash -LiteralPath $installer[0].FullName).Hash) { throw 'Installer copy verification failed.' }
if (!$WindowsOnly) {
    Copy-Item -LiteralPath $apk -Destination (Join-Path $stage $androidName)
    if ((Get-FileHash -LiteralPath (Join-Path $stage $androidName)).Hash -ne (Get-FileHash -LiteralPath $apk).Hash) { throw 'Android APK copy verification failed.' }
    [IO.File]::WriteAllText((Join-Path $stage $certName), $fingerprint + "`n", [Text.Encoding]::ASCII)
    $androidArtifacts = @($androidName,$certName)
}

$nsi = Join-Path $base 'nsis/x64/installer.nsi'
$python = Join-Path $root 'src-tauri/target/release-inputs/python-runtime/python.exe'
& $python -I -B (Join-Path $PSScriptRoot 'Verify-NsisPayload.py') $published $nsi
if ($LASTEXITCODE) { throw 'Installer payload verification failed.' }

$docs = @('WINDOWS_DAILY_1_0.md','BUILD_WORKBENCH.md','DESKTOP_DATA.md','MAIL_CLEANUP.md','CREATIVE_STUDIO.md','CREATIVE_MODELS.md')
$docFiles = foreach($doc in $docs) {
    Copy-Item -LiteralPath (Join-Path (Join-Path $root 'docs') $doc) -Destination $stage
    Join-Path $stage $doc
}
$markdown = Get-Content -LiteralPath $docFiles[0] -Raw -Encoding utf8
$docMarkdown = { param($content) foreach($doc in $docs) { $content = $content.Replace(']('+ $doc +')', '](#'+$doc.Replace('.md','')+')') }; $content }
$markdown = & $docMarkdown $markdown
$html = (ConvertFrom-Markdown -InputObject $markdown).Html
foreach($doc in ($docs | Select-Object -Skip 1)) {
    $html += '<hr><section id="'+$doc.Replace('.md','')+'">'+(ConvertFrom-Markdown -InputObject (& $docMarkdown (Get-Content -LiteralPath (Join-Path $stage $doc) -Raw -Encoding utf8))).Html+'</section>'
}
$guide = @"
<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>CHIMON Workbench $Version</title>
<style>body{font:16px/1.75 system-ui,sans-serif;margin:0;color:#27222b;background:#f8f5f6}main{box-sizing:border-box;max-width:1040px;margin:auto;padding:28px clamp(16px,4vw,42px);background:#fff}h2{margin-top:2em}a{color:#773257}pre{overflow:auto;background:#f4eff3;padding:12px}code{overflow-wrap:anywhere}table{width:100%;border-collapse:collapse;display:block;overflow:auto}th,td{border:1px solid #dfd5dd;padding:7px 10px;text-align:start;vertical-align:top}th{background:#f4eff3}hr{border:0;border-top:1px solid #dfd5dd;margin-block:36px}</style>
<main id="WINDOWS_DAILY_1_0"><p>CHIMON &middot; Windows x64 &middot; $Version</p>$html</main></html>
"@
[IO.File]::WriteAllText((Join-Path $stage $guideName), $guide, [Text.UTF8Encoding]::new($false))
$migrationFiles = @($docFiles) + @((Join-Path $stage $guideName),(Join-Path $PSScriptRoot 'Move-WorkbenchData.ps1'),(Join-Path $PSScriptRoot 'Export-LegacyCreative.ps1'))
Compress-Archive -LiteralPath $migrationFiles -DestinationPath (Join-Path $stage $migrationName)

$entries = foreach($name in (@($installerName,$migrationName,$guideName)+$androidArtifacts+$docs)){
    (Get-FileHash -LiteralPath (Join-Path $stage $name) -Algorithm SHA256).Hash.ToLowerInvariant() + '  ' + $name
}
[IO.File]::WriteAllLines((Join-Path $stage 'SHA256SUMS.txt'), [string[]]$entries, [Text.Encoding]::ASCII)
function Publish-ByCopy {
    if (Test-Path -LiteralPath $output) { throw "Release folder already exists: $output" }
    [IO.Directory]::CreateDirectory($output) | Out-Null
    foreach ($file in (Get-ChildItem -LiteralPath $stage -File | Where-Object Name -ne 'SHA256SUMS.txt')) {
        $destination = Join-Path $output $file.Name
        [IO.File]::Copy($file.FullName,$destination,$false)
        if ((Get-FileHash -LiteralPath $destination).Hash -ne (Get-FileHash -LiteralPath $file.FullName).Hash) { throw "Final release copy verification failed: $destination" }
    }
    [IO.File]::Copy((Join-Path $stage 'SHA256SUMS.txt'), (Join-Path $output 'SHA256SUMS.txt'), $false)
}
if ($IsWindows) {
    # A freshly built EXE may hold a scanner handle that prevents renaming its parent.
    try { [IO.Directory]::Move($stage,$output) }
    catch [System.UnauthorizedAccessException], [System.IO.IOException] { Publish-ByCopy }
} else { [IO.Directory]::Move($stage,$output) }
Write-Output $output
Write-Output $entries
