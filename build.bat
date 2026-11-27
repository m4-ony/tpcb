@echo off
setlocal
cd /d "%~dp0"

set "ACTION=%~1"
if "%ACTION%"=="" set "ACTION=run"

powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0build.ps1" %ACTION%
set "EXIT_CODE=%ERRORLEVEL%"

if not "%EXIT_CODE%"=="0" (
    echo.
    echo [FEHLER] Build oder Ausfuehrung fehlgeschlagen - Exit-Code: %EXIT_CODE%
    if "%~1"=="" pause
    exit /b %EXIT_CODE%
)

exit /b 0
