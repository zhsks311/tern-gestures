@echo off
setlocal
set T=%TEMP%\tern-gestures-test
robocopy "%~dp0." "%T%" /MIR /XF gesture.exe >nul
"%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /codepage:65001 /target:winexe /out:"%T%\gesture.exe" "%~dp0tests\fake.cs" || exit /b 1
tern plugin test "%T%" --out "%T%-shots"
