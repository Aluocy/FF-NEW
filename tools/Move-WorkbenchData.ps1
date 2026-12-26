#requires -Version 5.1
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('Export','Import')][string]$Mode,
    [Parameter(Mandatory)][string]$Archive,
    [ValidateSet('Test','Daily')][string]$Channel = 'Test',
    [ValidateSet('Test','Daily')][string]$SourceChannel,
    [string]$DataRoot
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($SourceChannel -and $Mode -ne 'Import') { throw '-SourceChannel is only used when importing into another channel.' }
if (!$SourceChannel) { $SourceChannel = $Channel }
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem

function Full-Path([string]$Value) {
    return [IO.Path]::GetFullPath($ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Value))
}
function Is-Within([string]$Child, [string]$Parent) {
    $prefix = $Parent.TrimEnd('\','/') + [IO.Path]::DirectorySeparatorChar
    return $Child.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)
}
function Assert-Normal([string]$Location) {
    $item = Get-Item -LiteralPath $Location -Force
    if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Junctions and symlinks are not copied: $Location" }
    return $item
}
function Read-Tree([string]$Location) {
    foreach ($item in Get-ChildItem -LiteralPath $Location -Force) {
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Junctions and symlinks are not copied: $($item.FullName)" }
        if ($item.PSIsContainer) { Read-Tree $item.FullName } else { $item }
    }
}
function Assert-PayloadPath([string]$Relative) {
    if ([string]::IsNullOrWhiteSpace($Relative) -or $Relative.Contains('\')) { throw 'Invalid archive path.' }
    foreach ($part in $Relative.Split('/')) {
        if (!$part -or $part.EndsWith('.') -or $part.EndsWith(' ') -or $part.IndexOfAny([IO.Path]::GetInvalidFileNameChars()) -ge 0 -or $part -match '^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])(?:\.|$)') { throw 'Unsafe archive path.' }
    }
    if ($Relative -notmatch '^(jobs|inquiries|daily-notes)\.sqlite3(?:-wal|-journal)?$|^quote-(fill|scan)\.json$|^(workbooks|quote-recovery|jc-local/data/offline)/[^/]+') {
        throw 'The archive contains a path outside the transferable business data.'
    }
}
function Get-ManifestText($Item, [string]$Kind) {
    if ($null -eq $Item -or $Item.Length -gt 4MB) { throw "Missing or oversized $Kind manifest." }
    $reader = [IO.StreamReader]::new($Item.Open())
    try { return $reader.ReadToEnd() } finally { $reader.Dispose() }
}

if (!$DataRoot) {
    $local = [Environment]::GetFolderPath([Environment+SpecialFolder]::LocalApplicationData)
    $folder = if ($Channel -eq 'Test') { 'ChimonOutreachTest' } else { 'ChimonOutreach' }
    $DataRoot = Join-Path $local $folder
}
$root = Full-Path $DataRoot
$archivePath = Full-Path $Archive
if ([IO.Path]::GetExtension($archivePath) -ine '.zip') { throw 'Choose a .zip migration archive.' }
if (Is-Within $archivePath $root) { throw 'Keep the migration ZIP outside the data directory.' }
$databases = @('jobs.sqlite3','inquiries.sqlite3','daily-notes.sqlite3')
$metadata = @('quote-fill.json','quote-scan.json')

if ($Mode -eq 'Export') {
    $source = Assert-Normal $root
    if (!$source.PSIsContainer) { throw 'The source data folder is missing.' }
    if ([IO.File]::Exists($archivePath) -or [IO.Directory]::Exists($archivePath)) { throw 'The destination ZIP already exists. Choose a new path.' }
    $parent = Assert-Normal ([IO.Path]::GetDirectoryName($archivePath))
    if (!$parent.PSIsContainer) { throw 'The ZIP parent directory is missing.' }
    $appLockPath = Join-Path $root 'desktop.lock'
    if (Test-Path -LiteralPath $appLockPath) { Assert-Normal $appLockPath | Out-Null }
    try {
        $appLock = [IO.File]::Open($appLockPath, 'OpenOrCreate', 'ReadWrite', 'None')
    } catch { throw 'Close the matching workbench and disconnect its browser extension before exporting.' }
    $held = @{}
    $tempZip = Join-Path $parent.FullName ('.chimon-export-' + [guid]::NewGuid().ToString('N') + '.zip')
    try {
        # Hold SQLite main files and journals against writes for the entire copy.
        foreach ($name in $databases) {
            $file = Join-Path $root $name
            if (Test-Path -LiteralPath $file -PathType Leaf) {
                Assert-Normal $file | Out-Null
                try { $held[$name] = [IO.File]::Open($file, 'Open', 'Read', 'Read') }
                catch { throw "Close the workbench and disconnect browser extensions; the database is busy: $name" }
                foreach ($suffix in @('-wal','-journal')) {
                    $side = "$file$suffix"
                    if (Test-Path -LiteralPath $side -PathType Leaf) {
                        Assert-Normal $side | Out-Null
                        $held["$name$suffix"] = [IO.File]::Open($side, 'Open', 'Read', 'Read')
                    }
                }
            }
        }
        if (!$held.ContainsKey('jobs.sqlite3') -and !$held.ContainsKey('inquiries.sqlite3') -and !$held.ContainsKey('daily-notes.sqlite3')) { throw 'No workbench databases were found.' }
        $files = [System.Collections.Generic.List[object]]::new()
        foreach ($name in $held.Keys) { $files.Add(@{Relative=$name;Stream=$held[$name]}) }
        foreach ($name in $metadata) {
            $file = Join-Path $root $name
            if (Test-Path -LiteralPath $file -PathType Leaf) { $files.Add(@{Relative=$name;File=(Assert-Normal $file).FullName}) }
        }
        $custom = Join-Path $root 'jc-archive-location.txt'
        $jcRoot = Join-Path $root 'jc-local/data/offline'
        if (Test-Path -LiteralPath $custom -PathType Leaf) {
            Assert-Normal $custom | Out-Null
            $stored = [IO.File]::ReadAllText($custom).Trim()
            if ($stored.StartsWith('\\?\UNC\')) { $stored = '\\' + $stored.Substring(8) }
            elseif ($stored.StartsWith('\\?\')) { $stored = $stored.Substring(4) }
            if (![IO.Path]::IsPathRooted($stored)) { throw 'The configured JC archive must be an absolute path.' }
            $jcRoot = Full-Path $stored
            if (!(Test-Path -LiteralPath $jcRoot -PathType Container)) { throw 'Reconnect the drive or folder containing the configured JC archive before exporting.' }
        }
        $trees = @(
            @{Source=(Join-Path $root 'workbooks');Prefix='workbooks'},
            @{Source=(Join-Path $root 'quote-recovery');Prefix='quote-recovery'},
            @{Source=$jcRoot;Prefix='jc-local/data/offline'}
        )
        foreach ($tree in $trees) {
            if (!(Test-Path -LiteralPath $tree.Source -PathType Container)) { continue }
            $base = (Assert-Normal $tree.Source).FullName.TrimEnd('\','/')
            if (Is-Within $archivePath $base) { throw 'The output ZIP must be outside the data being copied.' }
            foreach ($item in Read-Tree $base) {
                $relative = $item.FullName.Substring($base.Length+1).Replace('\','/')
                $files.Add(@{Relative=($tree.Prefix+'/'+$relative);File=$item.FullName})
            }
        }
        $manifest = [System.Collections.Generic.List[object]]::new()
        $zip = [IO.Compression.ZipFile]::Open($tempZip,[IO.Compression.ZipArchiveMode]::Create)
        try {
            foreach ($item in $files) {
                Assert-PayloadPath $item.Relative
                $owns = !$item.ContainsKey('Stream')
                $inputStream = if ($owns) { [IO.File]::Open($item.File,'Open','Read','Read') } else { $item.Stream }
                try {
                    $digest = (Get-FileHash -InputStream $inputStream -Algorithm SHA256).Hash
                    $inputStream.Position = 0
                    $entry = $zip.CreateEntry('data/'+$item.Relative, [IO.Compression.CompressionLevel]::Optimal)
                    $outStream = $entry.Open()
                    try { $inputStream.CopyTo($outStream) } finally { $outStream.Dispose() }
                    $manifest.Add([ordered]@{path=$item.Relative;bytes=$inputStream.Length;sha256=$digest})
                } finally { if ($owns) { $inputStream.Dispose() } }
            }
            $body = [ordered]@{format=1;channel=$Channel;createdUtc=[DateTime]::UtcNow.ToString('o');files=@($manifest.ToArray())}
            $writer = [IO.StreamWriter]::new($zip.CreateEntry('manifest.json').Open(),[Text.UTF8Encoding]::new($false))
            try { $writer.Write(($body | ConvertTo-Json -Depth 5 -Compress)) } finally { $writer.Dispose() }
        } finally { $zip.Dispose() }
        [IO.File]::Move($tempZip,$archivePath)
        Write-Output "Exported $($manifest.Count) files: $archivePath"
        Write-Output 'The ZIP contains private business data; keep it on authorized storage.'
    } finally {
        foreach ($stream in $held.Values) { $stream.Dispose() }
        $appLock.Dispose()
        if ([IO.File]::Exists($tempZip)) { [IO.File]::Delete($tempZip) }
    }
    return
}

if (Test-Path -LiteralPath $root) { throw "Destination already exists. Close the workbench, back up or rename the existing data folder, and retry. No files were changed: $root" }
$dir = Assert-Normal ([IO.Path]::GetDirectoryName($root))
if (!$dir.PSIsContainer) { throw 'The destination parent directory is missing.' }
$inputFile = Assert-Normal $archivePath
if ($inputFile.PSIsContainer) { throw 'Choose a migration ZIP file.' }
$stage = Join-Path $dir.FullName ('.chimon-import-' + [guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($stage) | Out-Null
try {
    $zip = [IO.Compression.ZipFile]::OpenRead($archivePath)
    try {
        $byName = [System.Collections.Generic.Dictionary[string,IO.Compression.ZipArchiveEntry]]::new([StringComparer]::OrdinalIgnoreCase)
        foreach ($entry in $zip.Entries) {
            if ($byName.ContainsKey($entry.FullName)) { throw 'Duplicate ZIP path.' }
            $byName.Add($entry.FullName,$entry)
        }
        if (!$byName.ContainsKey('manifest.json')) { throw 'No workbench migration manifest.' }
        $manifest = (Get-ManifestText $byName['manifest.json'] 'migration') | ConvertFrom-Json
        if ($manifest.format -ne 1 -or $manifest.channel -ne $SourceChannel) { throw "Wrong migration format or channel. By default the source must match the destination; use -SourceChannel Test or Daily to transfer explicitly." }
        $listed = @($manifest.files)
        if ($listed.Count -lt 1 -or $listed.Count -gt 100000 -or $byName.Count -ne $listed.Count+1) { throw 'The ZIP directory does not match the manifest.' }
        $seen = [System.Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
        $foundDb = $false
        foreach ($file in $listed) {
            $relative = [string]$file.path
            Assert-PayloadPath $relative
            if (!$seen.Add($relative)) { throw 'Duplicate migration path.' }
            if ($databases -contains $relative) { $foundDb = $true }
            $key = 'data/'+$relative
            if (!$byName.ContainsKey($key) -or $file.bytes -lt 0 -or $byName[$key].Length -ne $file.bytes -or $file.sha256 -notmatch '^[0-9a-fA-F]{64}$') { throw "Size or manifest mismatch: $relative" }
            $out = [IO.Path]::GetFullPath((Join-Path $stage $relative))
            if (!(Is-Within $out $stage)) { throw 'The ZIP path escapes the staging folder.' }
            [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($out)) | Out-Null
            [IO.Compression.ZipFileExtensions]::ExtractToFile($byName[$key],$out,$false)
            if ((Get-FileHash -LiteralPath $out -Algorithm SHA256).Hash -ine $file.sha256) { throw "Hash mismatch: $relative" }
        }
        if (!$foundDb) { throw 'The migration archive does not contain a workbench database.' }
    } finally { $zip.Dispose() }
    # Directory.Move will fail if the app has recreated the destination in the meantime.
    [IO.Directory]::Move($stage,$root)
    Write-Output "Imported $($listed.Count) verified files into: $root"
    Write-Output 'Launch the matching workbench, sign in again, and reconfigure model keys and browser connections.'
} finally {
    if ([IO.Directory]::Exists($stage)) {
        $verified = (Resolve-Path -LiteralPath $stage).ProviderPath
        if ((Is-Within $verified $dir.FullName) -and ([IO.Path]::GetFileName($verified) -match '^\.chimon-import-[0-9a-f]{32}$')) { Remove-Item -LiteralPath $verified -Recurse -Force }
    }
}
