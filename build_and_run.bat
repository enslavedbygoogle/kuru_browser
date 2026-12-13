@echo off
taskkill /F /IM kuru.exe >nul 2>&1
taskkill /F /IM kuru-engine-host.exe >nul 2>&1
cd /d D:\kuru
cargo build --offline -j 4 -p kuru-engine --bin kuru-engine-host -p kuru-app
if %errorlevel% neq 0 (
    echo Build failed with exit code %errorlevel%.
    pause
    exit /b %errorlevel%
)
start "" "D:\kuru\target\x86_64-pc-windows-msvc\debug\kuru.exe"
