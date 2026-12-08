@echo off
setlocal
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0ext2-lifecycle-check.ps1" %*
set "result=%errorlevel%"
echo Exit code: %result%
pause
exit /b %result%
