<div align="center">

<img src="docs/images/opengg-mark.svg" alt="OpenGG" width="120">

# OpenGG

**An open-source replacement for SteelSeries GG, on Windows and Linux.**

![Rust](https://img.shields.io/badge/Rust-1.97%2B-CE422B?logo=rust&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri-2-24C8DB?logo=tauri&logoColor=white)
![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20Linux-4B5563)
![Status](https://img.shields.io/badge/status-experimental-F59E0B)
![License](https://img.shields.io/badge/license-MIT-43A047)
![Engineering Confidence: 3/10](https://img.shields.io/badge/Engineering%20Confidence-3%2F10-FB8C00)

</div>

---

## 📃 Description

**OpenGG** drives SteelSeries keyboards, headsets and mice directly over HID, with no account, no telemetry and no
cloud. It ships a **desktop window** built with Tauri 2 and a full **command line**, both from one binary: `opengg`.

Nothing runs in the background unless you ask for it: the daemon is a normal process you start, or add to your login
with `opengg autostart enable` on Windows.

> [!WARNING]
> **Experimental software.** One keyboard is tested end to end; the rest is not. A wrong write can leave a device
> in a state the official software has to repair, so keep SteelSeries GG installed. Read
> [supported devices](docs/opengg/reference/supported-devices.md) before writing anything to a keyboard.

## ⚡ Features

Tested end to end on the reference keyboard, the **Apex Pro Gen 3 (2024, `0x1640`, firmware 4.16.8)**:

* ✅ **Key bindings**: remap any normal key, per config
* ✅ **META bindings**: bind a key or a media key to META + key
* ✅ **Actuation**: each key's actuation point, 0.1–4.0 mm, or every key at once
* ✅ **Dual actuation**: a second key or media key when pressed deeper, and where
* ✅ **Rapid Trigger** on or off per key
* ✅ **Configs**: read the five on-board configs and switch between them
* ✅ **Lighting**: effects, brightness and per-key colours
* ✅ **OLED**: System Monitor screens (CPU, GPU, RAM, temperatures) and your own images
* ✅ **Backup** of the five configs to disk

Also included:

* ✅ **GameSense server** on port `27301`
* ✅ **System monitor** with CPU, GPU, RAM and temperatures
* ✅ **Light and dark themes** that follow the system accent colour
* ⚠️ **Linux key remapper** (`remap` feature, never run on hardware)
* ⚠️ **Audio mixer** on Linux (`audio`) and a **Sonar client** (`sonar`)

> [!NOTE]
> Rapid Trigger sensitivity is shown but not changed yet. Each write goes to a config that is not running, is read
> back twice, and only then is the keyboard switched back to it.

## 🧠 Engineering confidence

**3/10 — Mostly AI-written, one keyboard tested end to end**

Most of OpenGG has been written with AI assistance, on top of a codebase inherited from other developers. The
direction, the decisions and every hardware test are manual.

The Apex Pro Gen 3 (2024) support is tested end to end on a real board: every write is checked byte for byte
against captures of official GG and read back from the keyboard before it is used. Everything else is inherited
and has never run on hardware here, which is why it sits behind the whitelist and unsafe mode.

A tool that writes to a keyboard's on-board memory can leave a device in a state the official software has to
repair. The score reflects the **engineering process, code ownership, verification depth and the risk of writing
to hardware**, not simply whether the program works on the tested keyboard.

## 🛡️ Tested and inherited

OpenGG works from a **whitelist** of devices tested end to end; today it holds the Apex Pro Gen 3 only. Every other
keyboard gets the lighting only: in the window its Keybind tab is greyed out, its OLED tab too unless unsafe mode
is on, and a banner says why. Headsets and mice are not on the whitelist.

**Unsafe mode** (the switch in the sidebar) unlocks the untested support inherited for the other keyboards, the
Nova-table headsets and the Modern and Rival 600 mice. Adding a model to the whitelist means testing it end to end,
as the Apex Pro Gen 3 was.

## ⌨️ Keyboards

✅ **Tested** works without any switch. 🧪 **Inherited** is support other developers wrote, brought in line with the
device specifications that ship with official GG (GG 125, 2026-12-09), but not tested on hardware here: it is
`[EXPERIMENTAL]`. On an inherited keyboard the lighting is always on; everything else needs **unsafe mode** (the
switch in the window's sidebar, or `unsafe_mode` in `config.toml`), and its OLED is driven only after you pick an
OLED mode for it.

| Keyboard | Product ID | Lighting | OLED | Other | Status |
|----------|------------|----------|------|-------|--------|
| **Apex Pro Gen 3 (2024)** | `1640` | ✅ | ✅ | Key bindings, META, actuation, dual actuation, Rapid Trigger, configs, backup | ✅ **Tested** end to end |
| Apex Pro (2019) | `1610` | ✅ | ✅ | — | 🧪 Inherited |
| Apex 7 | `1612` | ✅ | ✅ | On-board profile read, write and deploy (tested earlier on hardware) | 🧪 Inherited |
| Apex Pro TKL | `1614` | ✅ | ✅ | — | 🧪 Inherited (lighting tested by another project) |
| Apex 7 TKL | `1618` | ✅ | ✅ | — | 🧪 Inherited |
| Apex 5 | `161C` | ✅ | ✅ | — | 🧪 Inherited |
| Apex 5 (2024) | `1650` | ✅ | ✅ | — | 🧪 Inherited |
| Apex 7 (2024) | `1652` | ✅ | ✅ | — | 🧪 Inherited |
| Apex Pro TKL (2023) | `1628` | ✅ | ✅ | Live actuation, device info, macros, profile read (command line only) | 🧪 Inherited (lighting replayed on hardware here, the rest tested by another project) |
| Apex Pro TKL Gen 3, Cyberpunk, Steel | `1642`, `1660`, `1662` | ✅ | ✅ | — | 🧪 Inherited |
| Apex Pro TKL Wireless (2023) | `1630` receiver, `1632` cable | ✅ | ✅ | — | 🧪 Inherited |
| Apex Pro TKL Wireless Gen 3 | `1644` receiver, `1646` cable | ✅ | ✅ | — | 🧪 Inherited |
| Apex Pro Mini, Apex Pro Mini Gen 3, Apex 9 Mini | `161E`, `1648`, `1620` | ✅ US layout | — | — | 🧪 Inherited |
| Apex Pro Mini Wireless | `1624` receiver, `1626` cable | ✅ US layout | — | — | 🧪 Inherited |
| Apex 9 TKL | `1634` | ✅ | — | — | 🧪 Inherited |
| Apex 3, Apex 150 | `161A`, `1616` | ✅ 10 zones | — | — | 🧪 Inherited |
| Apex 3 TKL | `1622` | ✅ 8 zones | — | — | 🧪 Inherited |
| Apex M750 | `0616` | ✅ one colour | — | — | 🧪 Inherited |

A keyboard not in this table is not driven.

## 🎧 Headsets and mice

| Devices | What OpenGG does | Status |
|---------|------------------|--------|
| Aerox 3/5/9, Prime Mini, Prime Wireless, Rival 3 Gen 2, Rival 5 | DPI, polling rate, colour and battery, matching GG (command line) | 🧪 Inherited |
| Rival 600 | DPI, polling rate, colour and a save to the mouse, from rivalcfg (command line) | 🧪 Inherited |
| Arctis Nova 4, Nova 5 / Nova 3 Wireless, Nova 7, Nova Pro, Arctis 7+ | Sidetone, mic volume, auto-off and status from GG's specifications (command line) | 🧪 Inherited |

The per-device detail is in [supported devices](docs/opengg/reference/supported-devices.md); the per-command
evidence in [protocol status](docs/opengg/reference/protocol-status.md).

macOS is not supported.

## 📦 Installation

Prebuilt packages are produced by the Tauri bundler and are **unsigned**. Windows has a
per-user NSIS installer and a per-machine MSI; Linux has a `.deb` and an AppImage, plus
an Arch recipe.

| Platform | Package | Notes |
|----------|---------|-------|
| Windows 10/11 | `OpenGG_<version>_x64-setup.exe` | Per-user, no administrator rights. |
| Windows 10/11 | `OpenGG_<version>_x64_en-US.msi` | Per-machine, requires administrator rights. |
| Debian/Ubuntu | `opengg_<version>_amd64.deb` | Installs the binary, desktop entry, udev rules and systemd **user** unit. |
| Any Linux | `OpenGG_<version>_amd64.AppImage` | Single file. Install udev rules and the user unit by hand. |
| Arch Linux | `packaging/arch/PKGBUILD` | `makepkg -si`; bump `pkgver` and fill `sha256sums` first. |

No code-signing certificate is configured, so SmartScreen and browser download prompts
may warn about an unknown publisher. Build the packages yourself or sign them before
publishing. Full details are in [packaging/README.md](packaging/README.md).

To build from source, including the Linux udev setup, see
[docs/opengg/getting-started.md](docs/opengg/getting-started.md).

## 🚀 First run

```text
opengg devices                 # one row per physical device
opengg gui                     # the desktop window only
opengg                         # Windows: window + tray + daemon
opengg daemon                  # daemon: screens, GameSense, saved lighting
opengg stats                   # CPU, memory, GPU and temperatures
```

On Windows, launching `opengg` with no subcommand starts the window, the tray icon and
the device control behind them; closing the window leaves the app in the tray. On Linux,
no subcommand prints the help instead, because there is no tray app mode. `opengg gui`
starts the window alone, without the daemon needed for live OLED statistics.

Exit official SteelSeries GG before controlling hardware: its engine rewrites the
keyboard about 19 times a second and will overwrite OpenGG's lighting. OpenGG warns when
it detects the GG engine on Windows.

On Windows, a second daemon in the same login session normally exits and leaves the
keyboards and GameSense port to the first. Linux has no equivalent single-instance lock.

## 💻 Command line at a glance

| Group | Commands |
|-------|----------|
| Discovery | `devices`, `status`, `hid-logs` |
| Lighting | `rgb color`, `rgb brightness`, `rgb effect`, `rgb off`, `rgb perkey …` |
| Keyboards | `onboard …` (read, decode, backup). Key bindings and actuation are set in the desktop window. Apex Pro TKL (2023) `0x1628`, `[EXPERIMENTAL]`, unsafe mode only: `actuation …` (GG's live `38 61` frame), `onboard gen3-read`, `oled …`, `device …`, `rgb release` |
| Headsets | `headset status`, `headset sidetone`, `headset auto-off`, `headset mic-volume` |
| Mice | `mouse status`, `mouse dpi`, `mouse poll-rate`, `mouse color`, `mouse info`, `mouse save` |
| Profiles | `profile list`, `profile load`, `profile save`, `profile delete` |
| System | `stats`, `screen preview`, `screen show`, `daemon`, `autostart …`, `server` |
| Input | `remap run`, `remap list` (Linux, `remap` feature) |
| Diagnostics | `validate`, `test-device`, `performance …`, `verify-performance`, `bug-report` |

Every command has its own help: `opengg <command> --help`. The complete reference,
including options and defaults, is [docs/opengg/guides/command-line.md](docs/opengg/guides/command-line.md).

Examples:

```bash
opengg rgb color ff4400
opengg rgb effect wave --speed 0.5
opengg rgb perkey set-keys "W:red,A:green,S:blue,D:yellow"
opengg onboard backup --out backups/apex2024
opengg screen preview --event cpu --png cpu.png
```

## ⚙️ Configuration and files

Settings live in one TOML file; state and profiles live beside it.

| File | Purpose |
|------|---------|
| `config.toml` | GameSense, lighting, polling rate, remap, stats and device overrides. |
| `device_state.json` | Last lighting and brightness per physical device. |
| `profiles/*.json` | Profiles saved by `opengg profile`. |
| `logs/opengg_hid_diagnostics_*.log` | HID captures written when `--debug-hid` is used. |

The location is the operating system's per-application configuration directory
(`ProjectDirs::from("com", "opengg", "opengg")`): `%APPDATA%\opengg\opengg\` on Windows
and `$XDG_CONFIG_HOME/opengg/` (usually `~/.config/opengg/`) on Linux. A missing
`config.toml` falls back to the legacy `com.steelseries-gg/ssgg` directory once.

An annotated file and every section are documented in
[docs/opengg/guides/configuration.md](docs/opengg/guides/configuration.md).

## 🛠️ Building from source

```bat
scripts\build.cmd --release
scripts\test.cmd
```

```bash
bash scripts/build.sh --release
bash scripts/test.sh
```

The minimum Rust version is declared in `Cargo.toml`; `rust-toolchain.toml` selects the
stable channel. The default features include the desktop window (`gui`). `audio`,
`sonar`, `remap` and `dev-tools` are opt-in; `dev-tools` only builds the probes and
benchmarks in `src/bin/` and is never bundled. Do not use `--all-features` on Windows:
`audio` and `remap` pull Linux-only dependencies.

Requirements, platform packages, udev rules and build options are in
[docs/opengg/getting-started.md](docs/opengg/getting-started.md). The test suite is risk-focused;
its layout and focused checks are in [tests/README.md](tests/README.md).

## 📚 Documentation

| Start | |
|-------|--|
| [Getting started](docs/opengg/getting-started.md) | Build, install, udev permissions, first run |
| [Documentation map](docs/README.md) | Every guide and reference page |

**User guide** — [command line](docs/opengg/guides/command-line.md),
[configuration](docs/opengg/guides/configuration.md), [desktop app](docs/opengg/guides/desktop-app.md),
[lighting](docs/opengg/guides/lighting.md), [on-board profiles](docs/opengg/guides/onboard-profiles.md),
[system monitor](docs/opengg/guides/system-monitor.md),
[headsets and mice](docs/opengg/guides/headsets-and-mice.md), [key remapping](docs/opengg/guides/key-remapping.md),
[diagnostics](docs/opengg/guides/diagnostics.md), [troubleshooting](docs/opengg/guides/troubleshooting.md).

**Reference** — [supported devices](docs/opengg/reference/supported-devices.md),
[protocol status](docs/opengg/reference/protocol-status.md), [file formats](docs/opengg/reference/file-formats.md).

**Development** — [index](docs/opengg/development/README.md),
[architecture](docs/opengg/development/architecture.md), [workflow](docs/opengg/development/workflow.md),
[new device captures](docs/opengg/development/adding-a-device.md), [roadmap](docs/opengg/development/roadmap.md),
[desktop app internals](docs/opengg/development/desktop-app.md).

**How GG works (reverse-engineered)** — [index](docs/reconstructed/README.md):
[engine](docs/reconstructed/engine.md), [keyboards](docs/reconstructed/devices/keyboards.md),
[mice](docs/reconstructed/devices/mice.md), [headsets](docs/reconstructed/devices/headsets.md),
[other devices](docs/reconstructed/devices/other-devices.md), [firmware](docs/reconstructed/firmware.md).

[Changelog](docs/changelog.md) · [MIT license](LICENSE).

## 🗂️ Project layout

```text
src/            Rust library, CLI and daemon
src-tauri/      Tauri window and frontend assets
tools/cpu-sensors/  Windows CPU sensor helper (workspace member)
scripts/        Build, test and package entry points
assets/         Linux udev rules, desktop entry, systemd user unit
packaging/      Bundler assets and the Arch recipe
tests/          Integration and frontend tests, profile fixtures
examples/       Hardware read-back experiments
docs/           opengg/: guides, reference, development; reconstructed/: how GG works
```

`target/` and `gen/` are generated by the build and can be deleted.

## 🙏 Credits

OpenGG stands on the work of many people.

| Who | What |
|-----|------|
| [ScepticDope](https://github.com/ScepticDope) | Started the project in 2024; the MIT license is theirs |
| [Ven0m0](https://github.com/Ven0m0/steelseriesgg-rs) | `steelseriesgg-rs`, which this repository continues: most of the inherited device support, its reverse-engineering notes and hardware tests on their own boards |
| [szukar](https://github.com/szukar) | Contributions to the upstream project |
| [Lampadina17](https://github.com/Lampadina17) | OpenGG: the Apex Pro Gen 3 support tested end to end, and the inherited support brought in line with GG's specifications |
| The upstream contributors | Hardware tests of the Rival 3 Gen 2, Nova 7 Gen 2, Apex Pro TKL and Apex 5 (2024) reported upstream |
| [SarhanSoft](https://github.com/SarhanSoft/steelseriesgg-rs) and [JaimeMarques](https://github.com/JaimeMarques/steelseriesgg-rs) | Forks whose fixes were re-applied here |

Protocol knowledge also comes from these projects:

* [OpenRGB](https://gitlab.com/CalcProgrammer1/OpenRGB): SteelSeries keyboard controllers
* [rivalcfg](https://github.com/flozz/rivalcfg): SteelSeries mice
* [apex-tux](https://github.com/not-jan/apex-tux), [apex7tkl_linux](https://github.com/FrankGrimm/apex7tkl_linux) and
  [apexctl](https://github.com/AstroSnail/apexctl): Apex lighting and OLED
* [msi-perkeyrgb](https://github.com/Askannz/msi-perkeyrgb): per-key protocol notes
* [GGSonarRev](https://github.com/PrzemekkkYT/GGSonarRev), [sonar-rev](https://github.com/wex/sonar-rev) and
  [steelseries-sonar-py](https://github.com/Mark7888/steelseries-sonar-py): the Sonar API
* [nova-chatmix-linux](https://github.com/Dymstro/nova-chatmix-linux) and [linuxmix](https://codeberg.org/Birbwell/linuxmix):
  Arctis Nova audio on Linux

> [!NOTE]
> OpenGG is not affiliated with or endorsed by SteelSeries. SteelSeries, SteelSeries GG, Apex, Arctis, Aerox, Rival
> and Prime are trademarks of SteelSeries ApS. The device protocols were learned by reverse engineering, from
> captures and from the device specifications that ship with GG.
