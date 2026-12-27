@echo off
setlocal
set CARGO_TARGET_DIR=%TEMP%\tern-gestures-target
cargo build --release --locked --manifest-path "%~dp0Cargo.toml" && copy /y "%CARGO_TARGET_DIR%\release\gesture.exe" "%~dp0gesture.exe"
