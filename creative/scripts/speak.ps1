param([Parameter(Mandatory=$true)][string]$TextFile,[Parameter(Mandatory=$true)][string]$OutFile,[string]$Voice='')
$ErrorActionPreference = 'Stop'
$speaker = New-Object -ComObject SAPI.SpVoice
$stream = New-Object -ComObject SAPI.SpFileStream
try {
  $voices = $speaker.GetVoices()
  for ($i=0; $i -lt $voices.Count; $i++) {
    $token = $voices.Item($i)
    if (($Voice -and $token.GetDescription() -eq $Voice) -or (!$Voice -and $token.GetAttribute('Language') -match '(^|;)804(;|$)')) { $speaker.Voice = $token; break }
  }
  if ($Voice -and $speaker.Voice.GetDescription() -ne $Voice) { throw 'Requested voice is not installed.' }
  $stream.Open($OutFile,3,$false)
  $speaker.AudioOutputStream = $stream
  [void]$speaker.Speak([System.IO.File]::ReadAllText($TextFile,[System.Text.Encoding]::UTF8))
  $stream.Close()
} finally {
  [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($stream)
  [void][System.Runtime.InteropServices.Marshal]::ReleaseComObject($speaker)
}
