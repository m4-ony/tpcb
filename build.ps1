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

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Error "Cargo wurde nicht im PATH gefunden. Bitte Rust über https://rustup.rs installieren."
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
    "help" {
        Write-Host "T-PCB Build Tool" -ForegroundColor Yellow
        Write-Host "  .\build.ps1 run       Startet T-PCB im Debug-Modus (Standard)"
        Write-Host "  .\build.ps1 run-rel   Startet T-PCB im optimierten Release-Modus"
        Write-Host "  .\build.ps1 build     Kompiliert alle Crates (Debug)"
        Write-Host "  .\build.ps1 release   Kompiliert optimiertes Binary (target\release\tpcb-app.exe)"
        Write-Host "  .\build.ps1 test      Führt alle Tests im Workspace aus"
        Write-Host "  .\build.ps1 check     Prüft den Code via Clippy"
        Write-Host "  .\build.ps1 clean     Löscht Build-Artefakte (target/)"
    }
}

if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}
