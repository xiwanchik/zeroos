@echo off
cd /d "%~dp0"
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0start.ps1" -ShowWindow
if errorlevel 1 (
  echo ZeroOS setup or test failed. See the output and logs folder.
  pause
  exit /b 1
)
