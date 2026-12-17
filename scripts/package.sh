#!/usr/bin/env bash
set -euo pipefail

cd -- "$(dirname -- "$0")/.."

case "$(uname -s)" in
    Linux) ;;
    Darwin)
        echo "macOS packaging is not supported by this repository." >&2
        exit 1
        ;;
    *)
        echo "scripts/package.sh builds Linux packages only." >&2
        exit 1
        ;;
esac

if ! cargo tauri --version >/dev/null 2>&1; then
    echo "Tauri CLI not found. Install it with:" >&2
    echo "  cargo install tauri-cli --version \"^2\" --locked" >&2
    exit 1
fi

exec cargo tauri build --bundles deb,appimage "$@"
