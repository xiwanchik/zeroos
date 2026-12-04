@echo off
cd /d "%~dp0"
if not exist "%~dp0smp-diag.ps1" (
  echo Extract the entire ZIP to a folder first.
  pause
  exit /b 1
)
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0smp-diag.ps1" %*
set "RC=%ERRORLEVEL%"
pause
exit /b %RC%
