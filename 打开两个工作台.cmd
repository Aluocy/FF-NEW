@echo off
setlocal
title CHIMON - Open both workbenches
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -File "%~dp0tools\Open-TestAndDev.ps1" -TestSource -StartupSeconds 180
set "workbenchExit=%ERRORLEVEL%"
if not "%workbenchExit%"=="0" (
    echo.
    echo One or both desktop windows were not confirmed. A source build may still be running.
    echo Startup logs:
    echo "%~dp0src-tauri\target\dual-workbench-launch"
    pause
)
exit /b %workbenchExit%
