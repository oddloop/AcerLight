<#
.SYNOPSIS
    Builds and tests AcerLight (Pure Rust + Win32 COM/WMI, zero external crates).
#>
[CmdletBinding()]
param(
    [switch]$Test,
    [switch]$DebugBuild,
    [string]$OutDir = ""
)

$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $MyInvocation.MyCommand.Path
Push-Location $root
try {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw "cargo not found in PATH. Install Rust (MSVC toolchain) via https://rustup.rs/"
    }

    if ($Test) {
        Write-Host "Running unit tests..." -ForegroundColor Cyan
        & cargo test
        if ($LASTEXITCODE -ne 0) {
            throw "Tests failed."
        }
    }

    if ($DebugBuild) {
        Write-Host "Building Debug binary..." -ForegroundColor Cyan
        & cargo build
        $built = Join-Path $root "target\debug\AcerLight.exe"
    } else {
        Write-Host "Building Release binary..." -ForegroundColor Cyan
        & cargo build --release
        $built = Join-Path $root "target\release\AcerLight.exe"
    }

    if ($LASTEXITCODE -ne 0) {
        throw "Build failed."
    }

    if ($OutDir) {
        New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
        $dest = Join-Path $OutDir "AcerLight.exe"
        Copy-Item -LiteralPath $built -Destination $dest -Force
        $built = $dest
    }

    $info = Get-Item $built
    Write-Host ("Built {0} ({1:N0} bytes / {2:N1} KB)" -f $info.FullName, $info.Length, ($info.Length / 1KB)) -ForegroundColor Green
} finally {
    Pop-Location
}
