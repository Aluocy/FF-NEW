#requires -Version 7.0
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$SourceRoot,
    [Parameter(Mandatory)][string]$Archive,
    [Parameter(Mandatory)][string]$PgDump
)
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path -LiteralPath $SourceRoot).Path
$data = (Resolve-Path -LiteralPath (Join-Path $root 'data')).Path
$pg = (Resolve-Path -LiteralPath $PgDump).Path
$zip = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Archive)
$parent = (Resolve-Path -LiteralPath (Split-Path -Parent $zip)).Path
if ([IO.Path]::GetExtension($zip) -ine '.zip' -or (Test-Path -LiteralPath $zip)) { throw 'Choose a new ZIP outside the old studio.' }
if (($parent.TrimEnd('\')+'\').StartsWith($root.TrimEnd('\')+'\',[StringComparison]::OrdinalIgnoreCase)) { throw 'Keep the ZIP outside the old studio.' }
$runtime = Get-Content -LiteralPath (Join-Path $data 'runtime.json') -Raw | ConvertFrom-Json
$dsn = [uri]$runtime.databaseUrl
if ($dsn.Scheme -notin 'postgres','postgresql' -or $dsn.Host -notin '127.0.0.1','localhost' -or $dsn.Port -le 0) { throw 'Expected the old local Postgres connection in data/runtime.json.' }
try { $live = Invoke-RestMethod -Uri 'http://127.0.0.1:4318/api/health' -TimeoutSec 2 } catch { $live=$null }
if ($live) { throw 'Close the old studio API and worker before exporting; leave PostgreSQL running.' }

$scratch = Join-Path $parent ('.legacy-creative-'+[Guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($scratch) | Out-Null
function Add-Directory($ZipFile,[string]$Directory,[string]$Prefix) {
    if (!(Test-Path -LiteralPath $Directory -PathType Container)) { return }
    if ((Get-Item -LiteralPath $Directory -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Links are not included in a portable backup.' }
    foreach ($item in Get-ChildItem -LiteralPath $Directory -Force) {
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw 'Links are not included in a portable backup.' }
        $name = $Prefix+'/'+$item.Name
        if ($item.PSIsContainer) { Add-Directory $ZipFile $item.FullName $name }
        else { [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($ZipFile,$item.FullName,$name,[IO.Compression.CompressionLevel]::NoCompression) | Out-Null }
    }
}
try {
    $dump=Join-Path $scratch 'creative.dump'
    $process=[Diagnostics.ProcessStartInfo]::new($pg)
    $process.UseShellExecute=$false
    $process.CreateNoWindow=$true
    foreach ($name in @($process.Environment.Keys)) { if ($name.StartsWith('PG',[StringComparison]::OrdinalIgnoreCase)) { [void]$process.Environment.Remove($name) } }
    $userInfo=$dsn.UserInfo -split ':',2
    $database=[Uri]::UnescapeDataString($dsn.AbsolutePath.TrimStart('/'))
    if ($userInfo.Count -ne 2 -or !$userInfo[0] -or !$database) { throw 'Expected a database name and credentials in the legacy runtime connection.' }
    $process.Environment['PGHOST']=$dsn.Host
    $process.Environment['PGPORT']=[string]$dsn.Port
    $process.Environment['PGDATABASE']=$database
    $process.Environment['PGUSER']=[Uri]::UnescapeDataString($userInfo[0])
    $process.Environment['PGPASSWORD']=[Uri]::UnescapeDataString($userInfo[1])
    $process.Environment['PGCONNECT_TIMEOUT']='5'
    foreach ($arg in '--no-password','--format=custom','--no-owner','--no-privileges','--file',$dump) { $process.ArgumentList.Add($arg) }
    $child=[Diagnostics.Process]::Start($process)
    try { $child.WaitForExit(); if ($child.ExitCode -ne 0) { throw 'Could not read the legacy PostgreSQL. Start only the old database, then retry.' } }
    finally { $child.Dispose() }
    $packed=Join-Path $scratch 'backup.zip'
    $manifest=Join-Path $scratch 'manifest.json'
    [IO.File]::WriteAllText($manifest,'{"format":"chimon-creative-v1"}')
    $out=[IO.Compression.ZipFile]::Open($packed,[IO.Compression.ZipArchiveMode]::Create)
    try {
        foreach ($file in @($dump,$manifest)) { [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($out,$file,[IO.Path]::GetFileName($file)) | Out-Null }
        foreach ($area in 'files','jobs') { Add-Directory $out (Join-Path $data $area) $area }
    } finally { $out.Dispose() }
    [IO.File]::Move($packed,$zip)
    Write-Output ('Exported: '+$zip)
} finally {
    $safe=(Resolve-Path -LiteralPath $scratch).Path
    if ([IO.Path]::GetDirectoryName($safe) -eq $parent -and [IO.Path]::GetFileName($safe) -match '^\.legacy-creative-[a-f0-9]{32}$') { Remove-Item -LiteralPath $safe -Recurse -Force }
}
