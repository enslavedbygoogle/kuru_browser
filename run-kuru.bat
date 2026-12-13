@echo off
setlocal
set "EXE=D:\antigravity_project\apps\kuru_browser\assets\target\x86_64-pc-windows-msvc\debug\kuru.exe"

if not exist "%EXE%" (
    pushd "%~dp0"
    cargo build -p kuru-app
    if errorlevel 1 (
        popd
        exit /b %errorlevel%
    )
    popd
)

start "" "%EXE%" %*
