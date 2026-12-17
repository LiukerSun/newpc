@echo off
cd /d "%~dp0"
call build.cmd || exit /b 1
cargo test --locked || exit /b 1
node test-silent.mjs || exit /b 1
"%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /main:ClientTest /out:ClientTest.exe /r:System.Web.Extensions.dll /r:System.Windows.Forms.dll /r:System.Drawing.dll /resource:apps.json,apps.json NewPC.cs ClientTest.cs || exit /b 1
node test.mjs
