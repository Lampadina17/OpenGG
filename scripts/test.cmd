@echo off
setlocal
pushd "%~dp0.." || exit /b 1
set "frontend=node --test tests/frontend/*.test.cjs"
node -e "process.exit(Number(process.versions.node.split('.')[0]) < 22)" >nul 2>nul
if not errorlevel 1 goto tests
bun --version >nul 2>nul
if errorlevel 1 goto missing_runtime
set "frontend=bun test tests/frontend"
:tests
cargo test --workspace --locked %*
if errorlevel 1 goto done
%frontend%
:done
set "result=%errorlevel%"
goto cleanup
:missing_runtime
>&2 echo Frontend tests require Node.js 22+ or Bun. Use cargo test --workspace --locked for Rust tests only.
set "result=1"
:cleanup
popd
exit /b %result%
