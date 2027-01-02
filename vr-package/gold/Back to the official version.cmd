@echo off
title LARP-VR Gold
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Gold.ps1" -Restore
echo.
pause
