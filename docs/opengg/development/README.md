# 🛠️ Development

Implementation details of OpenGG. **Source code wins over every page here.** Command status is in
[../reference/protocol-status.md](../reference/protocol-status.md); open work is in
[roadmap.md](roadmap.md).

Notes written before the rename to OpenGG use the old binary name `ssgg`. The binary is
`opengg`; the command syntax is unchanged. The old USB capture helper scripts are gone:
captures are recorded manually with Wireshark and USBPcap, as
[adding-a-device.md](adding-a-device.md) describes.

## Guides

| Page | Content | State |
|------|---------|-------|
| [architecture.md](architecture.md) | Crates, modules, data flow and the safety boundaries | Current |
| [workflow.md](workflow.md) | Local checks, conventions, feature flags and research rules | Current |
| [adding-a-device.md](adding-a-device.md) | Capture a new device with GG and turn it into a patch | Current |
| [system-monitor.md](system-monitor.md) | The daemon's screen cycle, the `0x61` frame, Windows telemetry (DXGI, ADL/PMLOG, CPU sensor helper) | 2026-12-07 |
| [desktop-app.md](desktop-app.md) | Profile model, key bindings, actuation, macros, Rapid Tap, write path | Current (files checked 2026-11-16) |
| [roadmap.md](roadmap.md) | Open work and dated validation records | Historical entries are not current build instructions |

## Notes on GG itself

How official GG drives the devices, the USB captures of GG at work, the GG database and the decrypted
device specifications are in [../../reconstructed/](../../reconstructed/README.md). Those pages describe
GG, not OpenGG; what OpenGG sends and how far it is checked is in
[../reference/protocol-status.md](../reference/protocol-status.md) and
[../reference/supported-devices.md](../reference/supported-devices.md).

## Where the code is

| Path | Role |
|------|------|
| `src/cli.rs` | clap types and argument parsing |
| `src/main.rs` | dispatch and the `cmd_*` handlers that stayed in the binary |
| `src/commands/` | on-board, actuation, device, mouse, OLED, screen, stats, diagnostics and performance handlers |
| `src/devices/` | enumeration, HID reports, keyboard/headset/mouse drivers |
| `src/daemon.rs` | daemon loop, hot-plug, GameSense, screen writer |
| `src/gui/` | Tauri commands and profile document model |
| `src-tauri/frontend/` | the page: HTML, CSS, JS, icons |
| `src/screen/`, `src/stats/` | 128×40 rendering and sensor collection |
| `src/input/` | `remap` feature: remapper core and evdev/uinput backend |
| `src/bin/` | probes and benchmarks, built only with `dev-tools` |
| `tools/cpu-sensors/` | Windows CPU sensor helper (workspace member) |

See [architecture.md](architecture.md) for how those pieces talk to each other.

## Documentation rules

- Keep the evidence label on every protocol claim: model, PID, date, what was observed.
- Never promote an `[EXPERIMENTAL]` path because a command exited zero.
- A safety gate that refuses is a feature. Do not document a bypass.
- Update [../reference/protocol-status.md](../reference/protocol-status.md) when a
  command's status changes, in the same change as the code.
