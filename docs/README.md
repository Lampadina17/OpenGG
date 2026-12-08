# OpenGG documentation

This page is the map. The [root README](../README.md) is the short version.

The documentation has two halves:

- **[opengg/](#opengg)**: how to use OpenGG and how it is built. Kept minimal and checked against the code.
- **[reconstructed/](#reconstructed)**: how official SteelSeries GG works inside, reverse-engineered from its
  device specifications, its database and USB captures. It describes GG, not OpenGG.

## OpenGG

### Start here

- [Getting started](opengg/getting-started.md) — requirements, build, install, udev rules and
  the first successful run.
- [Troubleshooting](opengg/guides/troubleshooting.md) — when a device is missing, a light stays
  dark or a permission is refused.

### User guide

| Page | Covers |
|------|--------|
| [Command line](opengg/guides/command-line.md) | Every command, option and default, grouped by device family. |
| [Configuration](opengg/guides/configuration.md) | `config.toml`, data files, legacy fallback and annotated example. |
| [Desktop app](opengg/guides/desktop-app.md) | The RGB, Keybind and OLED pages, tray behaviour, CPU sensors. |
| [Lighting](opengg/guides/lighting.md) | Effects, brightness, per-key frames, external lighting control. |
| [On-board profiles](opengg/guides/onboard-profiles.md) | Read, decode, encode, back up, write and deploy; safety gates. |
| [System monitor](opengg/guides/system-monitor.md) | `stats`, `screen`, the daemon, autostart and the GameSense screen writer. |
| [Headsets and mice](opengg/guides/headsets-and-mice.md) | Battery, ChatMix, sidetone, DPI and on-mouse polling rate. |
| [Key remapping](opengg/guides/key-remapping.md) | The Linux `remap` feature and its binding file. |
| [Diagnostics](opengg/guides/diagnostics.md) | `devices`, `status`, `hid-logs`, `bug-report`, `validate`, benchmarks. |

### Reference

- [Supported devices](opengg/reference/supported-devices.md) — every product ID, what is tested on hardware, and
  how each one compares with official GG.
- [Protocol status](opengg/reference/protocol-status.md) — source of truth for confirmed,
  experimental and placeholder HID commands.
- [File formats](opengg/reference/file-formats.md) — profile JSON, backup manifests, bug report
  and state files.

### Development

Implementation details. Source code wins over every page.

- [Development index](opengg/development/README.md)
- [Architecture](opengg/development/architecture.md) — crates, modules and data flow.
- [Workflow](opengg/development/workflow.md) — local checks, conventions and research rules.
- [Adding a device](opengg/development/adding-a-device.md) — capture with GG, then turn it into a patch.
- [Desktop app internals](opengg/development/desktop-app.md) — the pages, the Keybind commands and the
  verified write path.
- [GameSense server](opengg/development/gamesense-server.md) — OpenGG's endpoints, and GG's for comparison.
- [System monitor internals](opengg/development/system-monitor.md) — the screen cycle and the Windows telemetry.
- [Roadmap](opengg/development/roadmap.md) — open work and dated validation records.

## Reconstructed

How GG works, from GG 125.0.0. Index and evidence labels: [reconstructed/README.md](reconstructed/README.md).

| Page | Covers |
|------|--------|
| [The engine](reconstructed/engine.md) | How a device specification becomes HID traffic |
| [Keyboards](reconstructed/devices/keyboards.md) | Every keyboard family, its commands and on-board profiles; the Apex Pro Gen 3 in depth |
| [Mice](reconstructed/devices/mice.md) | The mouse command sets, wireless masks, resolution encoding |
| [Headsets](reconstructed/devices/headsets.md) | Transmitter and headset, the Nova families, EQ, the base-station screen |
| [Other devices](reconstructed/devices/other-devices.md) | Mousepads, speakers, controllers, MSI laptops and monitors |
| [Firmware](reconstructed/firmware.md) | Firmware images, updates and bootloaders |
| [Device specifications](reconstructed/specifications.md) | Decryption, the `0x1628` in depth, lighting engines, key-binding model, Apex Pro schemas |
| [System Monitor](reconstructed/system-monitor.md), [database](reconstructed/database.md), [product ids](reconstructed/product-ids.md) | GG's former stats app (from GG 80), its SQLite databases, product ids |
| Captures: [Apex 7](reconstructed/captures/apex-7.md), [Apex Pro TKL 2023](reconstructed/captures/apex-pro-tkl-2023.md) | GG's traffic, recorded |

## Project

- [Changelog](changelog.md) — manual entries; the latest release plus `Unreleased`.
- [Test guide](../tests/README.md) — what is tested and why.
- [Packaging guide](../packaging/README.md) — installers, signing and Linux notes.

## Documentation rules

1. Command names, defaults and safety gates must match `src/cli.rs` and the code paths
   they call. When they disagree, the code is right and the page is a bug.
2. Protocol claims carry their evidence, with the levels of
   [Supported devices](opengg/reference/supported-devices.md#what-the-evidence-levels-mean): tested, byte-exact with GG,
   matches GG's specification, differs from GG, not in GG. Use `[EXPERIMENTAL]` for anything not run on
   hardware, and state the model and PID that was tested.
3. Do not promote a blocked write to "supported" in prose. A gate that refuses is the
   current behaviour.
4. Historical capture notes keep their original wording, including the old `ssgg`
   binary name; the binary is `opengg` and the syntax is unchanged.
