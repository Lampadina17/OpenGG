@echo off
setlocal
pushd "%~dp0.." || exit /b 1
rem No subcommand: start the Windows app with its daemon, not the window alone.
cargo run --locked --bin opengg -- %*
set "result=%errorlevel%"
popd
if not "%result%"=="0" (
    echo.
    >&2 echo OpenGG failed to build or run.
    pause
)
exit /b %result%
