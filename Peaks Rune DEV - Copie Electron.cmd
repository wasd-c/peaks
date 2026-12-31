@echo off
setlocal
cd /d "%~dp0"
start "" ".venv\Scripts\pythonw.exe" -I -B "scripts\run_rune_dev_vault.py"
