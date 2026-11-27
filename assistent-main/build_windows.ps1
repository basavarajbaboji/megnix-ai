# Build script for Megnix AI Windows Installer
Write-Host "Starting build process for Megnix AI..." -ForegroundColor Cyan

# Check for Node.js
if (!(Get-Command npm -ErrorAction SilentlyContinue)) {
    Write-Error "npm is not installed. Please install Node.js."
    exit 1
}

# Check for Rust
if (!(Get-Command cargo -ErrorAction SilentlyContinue)) {
    if (Test-Path "$env:USERPROFILE\.cargo\bin\cargo.exe") {
        $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
    } else {
        Write-Error "Rust/Cargo is not installed. Please install Rust from https://rustup.rs/"
        exit 1
    }
}

# Navigate to project directory
$ProjectDir = Join-Path $PSScriptRoot "megnix_ai"
if (!(Test-Path $ProjectDir)) {
    Write-Error "Could not find megnix_ai directory at $ProjectDir"
    exit 1
}

Set-Location $ProjectDir

Write-Host "Installing dependencies..." -ForegroundColor Yellow
npm install

Write-Host "Building 64-bit application (Production mode)..." -ForegroundColor Yellow
npm run build:x64

Write-Host "`nBuilding 32-bit application (Production mode)..." -ForegroundColor Yellow
npm run build:x86

$BundleDir64 = "src-tauri\target\x86_64-pc-windows-msvc\release\bundle"
$BundleDir32 = "src-tauri\target\i686-pc-windows-msvc\release\bundle"
Write-Host "`nBuild Complete!" -ForegroundColor Green
Write-Host "Your 64-bit installation files are located in:" -ForegroundColor Green
Write-Host (Join-Path $pwd $BundleDir64) -ForegroundColor Cyan
Write-Host "Your 32-bit installation files are located in:" -ForegroundColor Green
Write-Host (Join-Path $pwd $BundleDir32) -ForegroundColor Cyan

Write-Host "`nLook for the .msi or .exe file in the msi/ or nsis/ subdirectories under each target folder."
