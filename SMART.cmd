@echo off
cd /d "%~dp0"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0start.ps1" -TestMode SMART
if errorlevel 1 (
  echo ZeroOS test failed. See logs.
  pause
  exit /b 1
)
