# Synthesises narration lines to WAV files with an offline Windows voice. Nothing is played out loud:
# the speech goes straight from the synthesiser into a file.
#   powershell -File voice.ps1 <lines.json> <out-dir> [voice-name-part]
# lines.json: [{ "key": "418-03-01", "speak": "text to say" }, ...]
param([string]$Lines, [string]$OutDir, [string]$VoiceName = "Mark")
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Runtime.WindowsRuntime
[Windows.Media.SpeechSynthesis.SpeechSynthesizer, Windows.Media.SpeechSynthesis, ContentType = WindowsRuntime] | Out-Null
$asTask = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq "AsTask" -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
function Wait-Op($op, [type]$type) { $t = $asTask.MakeGenericMethod($type).Invoke($null, @($op)); $t.Wait(-1) | Out-Null; $t.Result }

$synth = New-Object Windows.Media.SpeechSynthesis.SpeechSynthesizer
$voice = [Windows.Media.SpeechSynthesis.SpeechSynthesizer]::AllVoices | Where-Object { $_.DisplayName -like "*$VoiceName*" } | Select-Object -First 1
if (-not $voice) { throw "voice $VoiceName not found" }
$synth.Voice = $voice
$synth.Options.SpeakingRate = 0.92
New-Item -ItemType Directory -Force $OutDir | Out-Null
$items = Get-Content -Raw -Encoding UTF8 $Lines | ConvertFrom-Json
foreach ($it in $items) {
  $file = Join-Path $OutDir ("{0}.wav" -f $it.key)
  $stream = Wait-Op ($synth.SynthesizeTextToStreamAsync($it.speak)) ([Windows.Media.SpeechSynthesis.SpeechSynthesisStream])
  $in = [System.IO.WindowsRuntimeStreamExtensions]::AsStreamForRead($stream.GetInputStreamAt(0))
  $outStream = [System.IO.File]::Create($file)
  $in.CopyTo($outStream); $outStream.Close(); $in.Close(); $stream.Dispose()
  Write-Output ("{0} {1} bytes" -f $it.key, (Get-Item $file).Length)
}
Write-Output ("voice: " + $voice.DisplayName)
