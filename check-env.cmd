@echo off
setlocal
cd /d "%~dp0"
set "failed=0"
node -e "console.log('Node.js', process.version); if (Number(process.versions.node.split('.')[0]) < 18) process.exit(1)" || (
  echo [FAIL] Install Node.js 18 or newer.
  set "failed=1"
)
python -c "import sys, sqlite3, ssl, urllib.request, zipfile; print('Python',sys.version.split()[0]); sys.exit(sys.version_info < (3,9))" || (
  echo [FAIL] WinGet search needs Python 3.9+ with SQLite and SSL. Check the WindowsApps alias.
  set "failed=1"
)
tar --version || (
  echo [FAIL] Install tar to build deployment archives.
  set "failed=1"
)
cargo --version || (
  echo [FAIL] Install Cargo with Rust stable.
  set "failed=1"
)
call :link || (
  echo [FAIL] Check Rust stable and its Windows x64 linker. MSVC requires C++ Build Tools and a Windows SDK.
  set "failed=1"
)
if "%failed%"=="0" echo NewPC development environment OK.
exit /b %failed%

:link
rustc --version || exit /b 1
set "probe=%TEMP%\newpc-link-%RANDOM%-%RANDOM%"
mkdir "%probe%" || exit /b 1
> "%probe%\main.rs" echo fn main^(^) { assert!^(cfg!^(all^(windows, target_arch = "x86_64"^)^)^); }
rustc "%probe%\main.rs" -o "%probe%\probe.exe" && "%probe%\probe.exe"
set "result=%errorlevel%"
del /q "%probe%\main.rs" "%probe%\probe.exe" "%probe%\probe.pdb" 2>nul
rmdir "%probe%"
exit /b %result%
