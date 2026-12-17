@echo off
cd /d "%~dp0"
call build.cmd || exit /b 1
cargo test --locked || exit /b 1
node tests/silent.mjs || exit /b 1
"%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /main:ClientTest /out:ClientTest.exe /r:System.Web.Extensions.dll /r:System.Windows.Forms.dll /r:System.Drawing.dll /resource:server\apps.json,apps.json legacy\NewPC.cs legacy\ClientTest.cs || exit /b 1
node tests/server.mjs
