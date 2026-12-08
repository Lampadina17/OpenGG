@echo off
setlocal
pushd "%~dp0.." || exit /b 1
cargo build --locked --bin opengg %*
set "result=%errorlevel%"
popd
exit /b %result%
