#requires -Version 5.1
[CmdletBinding()]
param([switch]$Dev)
$ErrorActionPreference='Stop'
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).ProviderPath
if (!$Dev) {
    $app = Join-Path $root 'src-tauri/target/release/chimon-outreach.exe'
    if (!(Test-Path -LiteralPath $app -PathType Leaf)) { throw 'The standalone test EXE has not been built yet. Use -Dev to test the source.' }
    Start-Process -FilePath $app -WorkingDirectory ([IO.Path]::GetDirectoryName($app))
    return
}
$node = (Get-Command node.exe -ErrorAction Stop).Source
$cli = Join-Path $root 'node_modules/@tauri-apps/cli/tauri.js'
if (!(Test-Path -LiteralPath $cli -PathType Leaf)) { throw 'Install the repository dependencies first: npm.cmd ci' }
$logDir = Join-Path $root 'src-tauri/target/dev-test-logs'
[IO.Directory]::CreateDirectory($logDir) | Out-Null
$id = [DateTime]::Now.ToString('yyyyMMdd-HHmmss-fff')
$process = Start-Process -FilePath $node -ArgumentList @('node_modules/@tauri-apps/cli/tauri.js','dev','--config','src-tauri/tauri.test.conf.json') -WorkingDirectory $root -WindowStyle Hidden -RedirectStandardOutput (Join-Path $logDir "$id.out.log") -RedirectStandardError (Join-Path $logDir "$id.err.log") -PassThru
Write-Output "Test launcher PID: $($process.Id). Close the workbench window to stop the dev run. Logs: $logDir"
