Add-Type -AssemblyName System.Speech

$wavPath = [System.IO.Path]::Combine($PSScriptRoot, "test_phrase.wav")
$binPath = [System.IO.Path]::Combine($PSScriptRoot, "..", "src-tauri", "binaries", "windows_stt.exe")

$phrases = @(
    "Open the settings window and show my system performance",
    "Please send an email to John and schedule a meeting for tomorrow at three o'clock",
    "Turn up the volume and play some relaxing music"
)

Write-Host "=== Testing Windows Native STT Accuracy & Multi-Phrase Loop ==="

foreach ($phrase in $phrases) {
    Write-Host "`nOriginal text: '$phrase'"
    
    $synth = New-Object System.Speech.Synthesis.SpeechSynthesizer
    $synth.SetOutputToWaveFile($wavPath)
    $synth.Speak($phrase)
    $synth.Dispose()

    $recognized = & $binPath $wavPath "en-US"
    Write-Host "Recognized:    '$recognized'"
    
    if ([string]::IsNullOrWhiteSpace($recognized)) {
        Write-Host "RESULT: FAILED (Empty recognition)" -ForegroundColor Red
    } else {
        Write-Host "RESULT: SUCCESS" -ForegroundColor Green
    }

    if (Test-Path $wavPath) {
        Remove-Item -Force $wavPath
    }
}
