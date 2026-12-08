#!/bin/sh
set -eu

# The package installs udev rules and a systemd user unit. Reload the rules
# after unpacking; user units are picked up at the next login.
if command -v udevadm >/dev/null 2>&1; then
    udevadm control --reload-rules || true
    udevadm trigger || true
fi
