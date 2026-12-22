@echo off
cd /d "%~dp0"
call build.cmd || exit /b 1
cargo test --locked || exit /b 1
node tests/release-version.mjs || exit /b 1
node tests/silent.mjs || exit /b 1
node tests/releases.mjs || exit /b 1
node tests/server.mjs
