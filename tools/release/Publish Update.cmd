@echo off
title Publish a Sassy Player update
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0release.ps1" %*
echo.
pause
