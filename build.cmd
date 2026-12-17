@echo off
cd /d "%~dp0"
cargo build --release --locked || exit /b 1
copy /Y target\release\newpc.exe NewPC.exe >nul
