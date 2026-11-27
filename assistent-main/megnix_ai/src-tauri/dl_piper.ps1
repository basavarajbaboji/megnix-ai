# PowerShell script to download and extract Piper voice engine locally for Windows
# This replaces the legacy dl_piper.py script, removing Python setup dependencies.

$ErrorActionPreference = "Stop"

Write-Host "=============================================" -ForegroundColor Cyan
Write-Host "   megnix AI Voice Engine setup (Piper)" -ForegroundColor Cyan
Write-Host "=============================================" -ForegroundColor Cyan

$Url = "https://github.com/rhasspy/piper/releases/download/2023.11.14-2/piper_windows_amd64.zip"
$DestDir = Join-Path $PSScriptRoot "piper"
$TempZip = Join-Path $env:TEMP "piper_windows.zip"
$TempExtract = Join-Path $env:TEMP "piper_temp_extract"

Write-Host "Downloading Piper binaries from github..." -ForegroundColor Yellow
Write-Host "URL: $Url" -ForegroundColor Gray

# Download the zip file
try {
    Invoke-WebRequest -Uri $Url -OutFile $TempZip -UserAgent "Mozilla/5.0"
    Write-Host "Download complete. File size: $((Get-Item $TempZip).Length / 1MB -as [int]) MB" -ForegroundColor Green
} catch {
    Write-Error "Failed to download Piper: $_"
    exit 1
}

Write-Host "Extracting zip file..." -ForegroundColor Yellow
try {
    # Clean up temp extract dir if exists
    if (Test-Path $TempExtract) {
        Remove-Item -Path $TempExtract -Recurve -Force
    }
    
    Expand-Archive -Path $TempZip -DestinationPath $TempExtract -Force
    Write-Host "Extraction complete." -ForegroundColor Green
} catch {
    Write-Error "Failed to extract zip file: $_"
    if (Test-Path $TempZip) { Remove-Item -Path $TempZip -Force }
    exit 1
}

Write-Host "Deploying files to project workspace..." -ForegroundColor Yellow
try {
    # Core piper folder sits inside the zip
    $SourceDir = Join-Path $TempExtract "piper"
    if (!(Test-Path $SourceDir)) {
        Write-Error "Could not find expected 'piper' directory inside extracted files at $SourceDir"
        exit 1
    }
    
    # Create local piper directory if it doesn't exist
    if (!(Test-Path $DestDir)) {
        New-Item -ItemType Directory -Path $DestDir | Out-Null
    }
    
    # Copy files
    Copy-Item -Path (Join-Path $SourceDir "*") -Destination $DestDir -Recurve -Force
    Write-Host "Voice engine successfully deployed to: $DestDir" -ForegroundColor Green
} catch {
    Write-Error "Failed to copy files: $_"
    exit 1
} finally {
    # Cleanup temp resources
    Write-Host "Cleaning up temporary files..." -ForegroundColor Gray
    if (Test-Path $TempZip) { Remove-Item -Path $TempZip -Force }
    if (Test-Path $TempExtract) { Remove-Item -Path $TempExtract -Recurve -Force }
}

Write-Host "`nVoice engine setup successfully finished!" -ForegroundColor Green
Write-Host "You can now run 'npm run dev' to start the application with speech support." -ForegroundColor Green
