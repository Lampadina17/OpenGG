@echo off
setlocal
pushd "%~dp0.." || exit /b 1
cargo tauri --version >nul 2>nul
if errorlevel 1 (
    >&2 echo Tauri CLI not found. Install it with:
    >&2 echo   cargo install tauri-cli --version "^2" --locked
    set "result=1"
    goto cleanup
)
cargo tauri build --bundles nsis,msi %*
set "result=%errorlevel%"
:cleanup
popd
exit /b %result%
