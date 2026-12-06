@echo off
cd /d "%~dp0"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0start.ps1" -TestMode FULL -Endurance
if errorlevel 1 (
  echo ZeroOS endurance test failed. See logs.
  pause
  exit /b 1
)
