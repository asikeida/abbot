@echo off
chcp 65001 >nul
set PYTHONUTF8=1
set PYTHONIOENCODING=utf-8
cd /d "%~dp0"
".venv\Scripts\python.exe" main.py %*
echo.
echo ===== Stopped (Ctrl+C to abort) =====
pause
