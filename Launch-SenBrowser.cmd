@echo off
setlocal
cd /d "%~dp0"
cargo build --locked --target-dir "target\preview"
if errorlevel 1 (
    echo Could not build the preview. Close any running preview and try again.
    pause
    exit /b 1
)
start "" "%~dp0target\preview\debug\sen-browser.exe"
