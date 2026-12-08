#!/usr/bin/env bash
set -euo pipefail

cd -- "$(dirname -- "$0")/.."
if node -e 'process.exit(Number(process.versions.node.split(".")[0]) < 22)' >/dev/null 2>&1; then
    frontend=(node --test tests/frontend/*.test.cjs)
elif bun --version >/dev/null 2>&1; then
    frontend=(bun test tests/frontend)
else
    echo "Frontend tests require Node.js 22+ or Bun. Use cargo test --workspace --locked for Rust tests only." >&2
    exit 1
fi
cargo test --workspace --locked "$@"
exec "${frontend[@]}"
