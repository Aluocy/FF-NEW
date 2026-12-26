#requires -Version 5.1
param([string]$Patch)
$ErrorActionPreference='Stop'
Set-StrictMode -Version Latest
$project = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).ProviderPath
$script = Join-Path $project 'tools/Move-WorkbenchData.ps1'
$base = Join-Path $project 'src-tauri/target'
[IO.Directory]::CreateDirectory($base) | Out-Null
$fixture = Join-Path $base ('migration-test-' + [Guid]::NewGuid().ToString('N'))
[IO.Directory]::CreateDirectory($fixture) | Out-Null
$source = Join-Path $fixture 'old'
$target = Join-Path $fixture 'new'
$jc = Join-Path $fixture 'custom-jc'
$archive = Join-Path $fixture 'business.zip'
$bad = Join-Path $fixture 'tampered.zip'
$python = (Get-Command python.exe -ErrorAction Stop).Source
function Assert-Fails([scriptblock]$Action, [string]$Message) {
    $actual = $null
    try { & $Action | Out-Null } catch { $actual = $_.Exception.Message }
    if ($null -eq $actual -or $actual -notlike "*$Message*") { throw "Expected failure: $Message. Actual: $actual" }
}
try {
    if ($Patch) {
        $unpacked = Join-Path $fixture 'delivery'
        Expand-Archive -LiteralPath $Patch -DestinationPath $unpacked
        $delivered = @(Get-ChildItem -LiteralPath $unpacked -Recurse -File -Filter 'Move-WorkbenchData.ps1')
        if ($delivered.Count -ne 1) { throw 'Expected one migration script in the delivered patch.' }
        $script = $delivered[0].FullName
    }
    [IO.Directory]::CreateDirectory($source) | Out-Null
    $seed = @'
import os, sys, sqlite3, pathlib
root, attach = map(pathlib.Path, sys.argv[1:3])
for name in ('jobs', 'inquiries', 'daily-notes'):
    with sqlite3.connect(root / (name + '.sqlite3')) as db:
        db.execute('create table smoke(txt text)')
        db.execute('insert into smoke values (?)',(name,))
(root/'workbooks').mkdir()
(root/'workbooks'/'mock.xlsx').write_bytes(b'workbook-fixture')
(root/'quote-recovery').mkdir()
(root/'quote-recovery'/'1-3.json').write_text('{"partialDraft":true}')
(root/'quote-fill.json').write_text('{"model":"test"}')
attach.mkdir()
(attach/'profiles.json').write_text('{"profiles":{}}')
(root/'jc-archive-location.txt').write_text(str(attach), encoding='utf8')
(root/'chrome-host.json').write_text('machine-specific')
(root/'credential-mock.txt').write_text('not portable')
wal = sqlite3.connect(root/'inquiries.sqlite3')
wal.execute('pragma journal_mode=wal'); wal.execute('pragma wal_autocheckpoint=0')
wal.execute('insert into smoke values (?)',('wal-only-inquiry',)); wal.commit()
os._exit(0)
'@
    & $python -c $seed $source $jc
    if ($LASTEXITCODE -or !(Test-Path -LiteralPath (Join-Path $source 'inquiries.sqlite3-wal'))) { throw 'Could not create the WAL fixture.' }
    $busy = [IO.File]::Open((Join-Path $source 'desktop.lock'),'OpenOrCreate','ReadWrite','None')
    try {
        Assert-Fails { & $script -Mode Export -DataRoot $source -Archive $archive } 'Close the matching workbench'
    } finally { $busy.Dispose() }
    & $script -Mode Export -DataRoot $source -Archive $archive
    Assert-Fails { & $script -Mode Export -DataRoot $source -Archive $archive } 'ZIP already exists'
    Assert-Fails { & $script -Mode Import -Channel Daily -DataRoot $target -Archive $archive } 'Wrong migration format or channel'
    if (Test-Path -LiteralPath $target) { throw 'A rejected import created a data folder.' }
    & $script -Mode Import -DataRoot $target -Archive $archive
    $check = @'
import pathlib, sqlite3, sys
root=pathlib.Path(sys.argv[1]); assert (root/'inquiries.sqlite3-wal').is_file()
for name in ('jobs','inquiries','daily-notes'):
    with sqlite3.connect(root/(name+'.sqlite3')) as db:
        assert db.execute('pragma quick_check').fetchone()==('ok',)
        rows=db.execute('select txt from smoke order by rowid').fetchall()
        assert rows == ([(name,),('wal-only-inquiry',)] if name=='inquiries' else [(name,)])
assert (root/'workbooks'/'mock.xlsx').read_bytes()==b'workbook-fixture'
assert (root/'quote-recovery'/'1-3.json').is_file()
assert (root/'jc-local'/'data'/'offline'/'profiles.json').is_file()
assert not (root/'jc-archive-location.txt').exists()
assert not (root/'chrome-host.json').exists()
assert not (root/'credential-mock.txt').exists()
'@
    & $python -c $check $target
    if ($LASTEXITCODE) { throw 'Restored database integrity or content check failed.' }
    Assert-Fails { & $script -Mode Import -DataRoot $target -Archive $archive } 'Destination already exists'
    $daily = Join-Path $fixture 'daily'
    $previous = Join-Path $fixture 'daily-before-import'
    [IO.Directory]::CreateDirectory($daily) | Out-Null
    $seedNewComputer = "import sqlite3,sys; db=sqlite3.connect(sys.argv[1]); db.execute('create table smoke(txt text)'); db.execute('insert into smoke values (?)',('new-machine-entry',)); db.commit(); db.close()"
    & $python -c $seedNewComputer (Join-Path $daily 'inquiries.sqlite3')
    if ($LASTEXITCODE) { throw 'Could not seed the new machine database.' }
    $originalHash = (Get-FileHash -LiteralPath (Join-Path $daily 'inquiries.sqlite3')).Hash
    Assert-Fails { & $script -Mode Import -Channel Daily -SourceChannel Test -DataRoot $daily -Archive $archive } 'Destination already exists'
    if ((Get-FileHash -LiteralPath (Join-Path $daily 'inquiries.sqlite3')).Hash -ne $originalHash) { throw 'A refused import modified the new machine database.' }
    [IO.Directory]::Move($daily, $previous)
    & $script -Mode Import -Channel Daily -SourceChannel Test -DataRoot $daily -Archive $archive
    & $python -c $check $daily
    if ($LASTEXITCODE) { throw 'Explicit transfer from Test to Daily did not preserve business data.' }
    if ((Get-FileHash -LiteralPath (Join-Path $previous 'inquiries.sqlite3')).Hash -ne $originalHash) { throw 'Import modified the preserved new machine database.' }
    $alter = @'
import zipfile, sys
with zipfile.ZipFile(sys.argv[1]) as original, zipfile.ZipFile(sys.argv[2], 'w') as bad:
    for item in original.infolist():
        data=original.read(item)
        if item.filename=='data/workbooks/mock.xlsx': data=bytes([data[0]^1])+data[1:]
        bad.writestr(item.filename,data)
'@
    & $python -c $alter $archive $bad
    if ($LASTEXITCODE) { throw 'Could not create the tampered ZIP fixture.' }
    $reject = Join-Path $fixture 'rejected'
    Assert-Fails { & $script -Mode Import -DataRoot $reject -Archive $bad } 'Hash mismatch'
    if (Test-Path -LiteralPath $reject) { throw 'A tampered import created a data folder.' }
    Write-Output 'PASS: WAL data, workbooks, custom JC archive, lock protection, migration after first launch, original destination preserved, channel isolation, and tamper detection.'
} finally {
    if (Test-Path -LiteralPath $fixture) {
        $resolved = (Resolve-Path -LiteralPath $fixture).ProviderPath
        if ([IO.Path]::GetDirectoryName($resolved) -eq $base -and [IO.Path]::GetFileName($resolved) -match '^migration-test-[0-9a-f]{32}$') { Remove-Item -LiteralPath $resolved -Recurse -Force }
    }
}
