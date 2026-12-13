@echo off
setlocal EnableExtensions DisableDelayedExpansion
title Relay Media Setup
set "mode="
if /i "%~1"=="--check" set "mode=-CheckOnly"
if /i "%~1"=="--build-only" set "mode=-BuildOnly"
if not exist "%~dp0scripts\setup.ps1" (
    echo Please extract the entire Relay Media ZIP first, then double-click Setup.bat in the extracted folder.
    if not defined mode pause
    exit /b 1
)
"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe" -NoLogo -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\setup.ps1" %mode%
set "result=%errorlevel%"
if not defined mode if not "%result%"=="0" pause
exit /b %result%
