<#
.SYNOPSIS
    T-PCB Build, Run & Verification Script (PowerShell)
.DESCRIPTION
    Supports building, running, testing, linting, and cleaning the T-PCB workspace.
.EXAMPLE
    .\build.ps1            # Builds & runs T-PCB in debug mode (default: run)
    .\build.ps1 build      # Builds workspace (debug)
    .\build.ps1 release    # Builds optimized release binary
    .\build.ps1 run-rel    # Runs T-PCB in optimized release mode (60 FPS target)
    .\build.ps1 test       # Runs all workspace unit & integration tests
    .\build.ps1 check      # Runs cargo fmt --check & cargo clippy
    .\build.ps1 clean      # Cleans target directory
#>

param(
    [Parameter(Position = 0)]
    [ValidateSet("run", "run-rel", "build", "release", "test", "check", "clean", "help")]
    [string]$Action = "run"
)

$ErrorActionPreference = "Stop"
Set-Location -Path $PSScriptRoot

function Write-Step([string]$Message) {
    Write-Host "[tpcb] $Message" -ForegroundColor Cyan
}

if ($Action -eq "help") {
    Write-Host "T-PCB Build Tool" -ForegroundColor Yellow
    Write-Host "  .\build.ps1 run       Startet T-PCB im Debug-Modus (Standard)"
    Write-Host "  .\build.ps1 run-rel   Startet T-PCB im optimierten Release-Modus"
    Write-Host "  .\build.ps1 build     Kompiliert alle Crates (Debug)"
    Write-Host "  .\build.ps1 release   Kompiliert optimiertes Binary (target\release\tpcb-app.exe)"
    Write-Host "  .\build.ps1 test      Fuehrt alle Tests im Workspace aus"
    Write-Host "  .\build.ps1 check     Prueft den Code via Clippy"
    Write-Host "  .\build.ps1 clean     Loescht Build-Artefakte (target/)"
    exit 0
}

$cargoCmd = Get-Command cargo -ErrorAction SilentlyContinue
if (-not $cargoCmd) {
    $fallbackCargo = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
    if (Test-Path $fallbackCargo) {
        $env:PATH = "$(Split-Path $fallbackCargo -Parent);$env:PATH"
        $cargoCmd = Get-Command cargo -ErrorAction SilentlyContinue
    }
}

if (-not $cargoCmd) {
    if ($Action -eq "run" -or $Action -eq "run-rel") {
        $debugExe = Join-Path $PSScriptRoot "target\debug\tpcb-app.exe"
        $releaseExe = Join-Path $PSScriptRoot "target\release\tpcb-app.exe"
        $exeToRun = $null

        if ($Action -eq "run-rel") {
            if (Test-Path $releaseExe) {
                $exeToRun = $releaseExe
            } elseif (Test-Path $debugExe) {
                Write-Warning "Cargo ist nicht installiert und kein Release-Binary vorhanden. Starte vorhandenes Debug-Binary..."
                $exeToRun = $debugExe
            }
        } else {
            if (Test-Path $debugExe) {
                $exeToRun = $debugExe
            } elseif (Test-Path $releaseExe) {
                $exeToRun = $releaseExe
            }
        }

        if ($exeToRun) {
            Write-Warning "Cargo wurde nicht gefunden. Starte vorhandenes Binary ohne Neubau: $exeToRun"
            Write-Host "[tpcb] Zum Neubauen Rust installieren: https://rustup.rs (oder: winget install Rustlang.Rustup)" -ForegroundColor Yellow
            & $exeToRun
            exit $LASTEXITCODE
        }
    }

    Write-Error "Cargo wurde nicht gefunden (weder im PATH noch unter %USERPROFILE%\.cargo\bin). Bitte Rust ueber https://rustup.rs (oder: winget install Rustlang.Rustup) installieren."
    exit 1
}

switch ($Action) {
    "build" {
        Write-Step "Building T-PCB Workspace (Debug)..."
        cargo build --workspace
    }
    "release" {
        Write-Step "Building T-PCB Workspace (Release)..."
        cargo build --workspace --release
        Write-Host "`nBinary erstellt unter: target\release\tpcb-app.exe" -ForegroundColor Green
    }
    "run" {
        Write-Step "Starting T-PCB (Debug)..."
        cargo run -p tpcb-app
    }
    "run-rel" {
        Write-Step "Starting T-PCB (Release - High Performance)..."
        cargo run -p tpcb-app --release
    }
    "test" {
        Write-Step "Running T-PCB Unit & Integration Tests..."
        cargo test --workspace
    }
    "check" {
        Write-Step "Running Cargo Check & Clippy..."
        cargo clippy --workspace --all-targets -- -D warnings
    }
    "clean" {
        Write-Step "Cleaning Cargo Target Directory..."
        cargo clean
    }
}

if ($null -ne $LASTEXITCODE -and $LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}
