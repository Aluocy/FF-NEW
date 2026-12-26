#requires -Version 5.1
[CmdletBinding()]
param([switch]$DevelopmentOnly,[switch]$TestOnly,[switch]$TestSource,[ValidateRange(5,300)][int]$StartupSeconds = 180)
$ErrorActionPreference = 'Stop'
if ($DevelopmentOnly -and $TestOnly) { throw 'Choose only one mode, or neither to open both.' }
$testRoot = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).ProviderPath
$dailyRoot = Join-Path (Split-Path -Parent $testRoot) 'email'
$testExe = Join-Path $testRoot 'src-tauri\target\release\chimon-outreach.exe'
$launches = @()

function Find-Workbench($Exe) {
    Get-Process -Name chimon-outreach -ErrorAction SilentlyContinue |
        Where-Object {
            $_.Path -eq $Exe -and $_.MainWindowHandle -ne 0
        } |
        Select-Object -First 1
}

function Start-SourceWorkbench($Channel, $Root, $Config) {
    $debugExe = Join-Path $Root 'src-tauri\target\debug\chimon-outreach.exe'
    $launch = [pscustomobject]@{ Channel = $Channel; Exe = $debugExe; Runner = $null; Log = $null; Window = $null; Failure = $null }
    try {
        $launch.Runner = Find-Workbench $debugExe
        if ($launch.Runner) {
            $native = Join-Path $Root 'src-tauri'
            $built = (Get-Item -LiteralPath $debugExe).LastWriteTimeUtc
            $inputs = @(Get-ChildItem -LiteralPath (Join-Path $native 'src') -Recurse -File -Filter '*.rs') +
                @(Get-ChildItem -LiteralPath $native -File | Where-Object { $_.Name -in @('Cargo.toml','Cargo.lock','build.rs') -or $_.Name -like 'tauri*.conf.json' })
            if ($inputs | Where-Object { $_.LastWriteTimeUtc -gt $built } | Select-Object -First 1) {
                # Request a normal window close so the app can save drafts.
                if (!$launch.Runner.CloseMainWindow() -or !$launch.Runner.WaitForExit(12000)) {
                    throw 'This window is running an old backend. Save and close it normally, then open the workbench again.'
                }
                $launch.Runner = $null
            }
        }
        if (!$launch.Runner) {
            $node = (Get-Command node.exe -ErrorAction Stop).Source
            $cli = 'node_modules/@tauri-apps/cli/tauri.js'
            foreach ($file in @($cli, $Config)) {
                if (!(Test-Path -LiteralPath (Join-Path $Root $file) -PathType Leaf)) { throw "Development input not found: $file" }
            }
            $logDir = Join-Path $testRoot 'src-tauri\target\dual-workbench-launch'
            [IO.Directory]::CreateDirectory($logDir) | Out-Null
            $stamp = $Channel + '-' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff')
            $launch.Log = Join-Path $logDir "$stamp.err.log"
            $launch.Runner = Start-Process -FilePath $node -ArgumentList @($cli,'dev','--config',$Config) -WorkingDirectory $Root -WindowStyle Hidden -RedirectStandardOutput (Join-Path $logDir "$stamp.out.log") -RedirectStandardError $launch.Log -PassThru
        }
    } catch { $launch.Failure = $_.Exception.Message }
    $launch
}

if (!$DevelopmentOnly) {
    if ($TestSource) {
        if (Find-Workbench $testExe) {
            $launches += [pscustomobject]@{ Channel = 'TestSource'; Exe = $null; Runner = $null; Log = $null; Window = $null; Failure = 'The standalone test app already holds the test data lock.' }
        } else {
            $launches += Start-SourceWorkbench 'TestSource' $testRoot 'src-tauri/tauri.test.conf.json'
        }
    } else {
        $channel = [pscustomobject]@{ Channel = 'Test'; Exe = $testExe; Runner = $null; Log = $null; Window = $null; Failure = $null }
        try {
            if (!(Test-Path -LiteralPath $testExe -PathType Leaf)) { throw "Test executable not found: $testExe" }
            $channel.Runner = Find-Workbench $testExe
            if (!$channel.Runner) {
                $channel.Runner = Start-Process -FilePath $testExe -WorkingDirectory (Split-Path -Parent $testExe) -WindowStyle Normal -PassThru
            }
        } catch { $channel.Failure = $_.Exception.Message }
        $launches += $channel
    }
}

if (!$TestOnly) {
    $launches += Start-SourceWorkbench 'Development' $dailyRoot 'src-tauri/tauri.dev.conf.json'
}

$watch = [Diagnostics.Stopwatch]::StartNew()
do {
    foreach ($item in $launches) {
        if ($item.Failure -or $item.Window) { continue }
        $app = Find-Workbench $item.Exe
        if ($app) {
            $item.Window = $app
        } elseif ($item.Runner -and $item.Runner.HasExited) {
            $item.Failure = "Exited before opening a workbench window ($($item.Runner.ExitCode))"
        }
    }
    if (!($launches | Where-Object { !$_.Window -and !$_.Failure })) { break }
    Start-Sleep -Milliseconds 400
} while ($watch.Elapsed.TotalSeconds -lt $StartupSeconds)

foreach ($item in $launches) {
    $status = if ($item.Window) { 'Window detected' } elseif ($item.Failure) { $item.Failure } else { 'Window not detected yet; startup is still running. See the log for progress.' }
    $pidToReport = if ($item.Window) { $item.Window.Id } elseif ($item.Runner) { $item.Runner.Id }
    [pscustomobject]@{ Channel = $item.Channel; ProcessId = $pidToReport; Status = $status; Log = $item.Log }
}
if ($launches | Where-Object { !$_.Window }) { exit 1 }
