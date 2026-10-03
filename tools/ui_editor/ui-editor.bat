@echo off
rem The Python interface editor. Double-click. See README_RU.md.
rem Everything is in ui-editor.ps1; this only lets a double-click run it.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0ui-editor.ps1" %*
if errorlevel 1 pause
