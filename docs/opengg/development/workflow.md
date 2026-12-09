# 🔁 Development workflow

No CI/CD or agent setup is required. Build with `scripts/build.cmd` on Windows or
`bash scripts/build.sh` on Linux; pass `--release` for an optimized build.

## Project context

Open-source SteelSeries GG replacement for Linux and Windows. Controls SteelSeries keyboards,
headsets and mice via USB HID: RGB lighting effects, a GameSense-compatible HTTP server
(port 27301), device profiles, an OLED screen and optional PulseAudio/PipeWire mixer and
Sonar integration.

- **Language**: Rust 2024 edition (MSRV and toolchain: see Source-of-truth files)
- **Primary binary and library crate**: `opengg` (`src/main.rs`, `src/lib.rs`)
- **Platform**: Linux and Windows; Windows installers verified, Linux packages must be built and tested on Linux
- **Config**: %APPDATA%\opengg\opengg\config.toml on Windows and $XDG_CONFIG_HOME/opengg/config.toml on Linux
- **Repo**: `https://github.com/Ven0m0/steelseriesgg-rs`

---

## Quick orientation

Use `rg --files src/` for the full tree. Non-obvious entry points:

```
src/main.rs                    main() and the cmd_* handlers that stayed there (rgb, profile, headset, remap, ...)
src/commands/                  cmd_* families out of main.rs: onboard, actuation, device, mouse, oled, screen,
                               stats, diagnostics, performance, app, gui
src/input/                     feature `remap`: key remapper (remapper.rs pure core, linux.rs evdev/uinput)
src/cli.rs                     clap types (Cli, Commands, *Action) and argument parse helpers
src/daemon.rs                  daemon loop, hot-plug monitoring, GameSense startup
src/error.rs                   crate::error::Error (thiserror) + Result alias
src/devices/hid_reports.rs     HidReportBuilder and typed HID commands - use this, not raw bytes
src/devices/discovery.rs       DeviceManager: enumeration, hot-plug, fingerprinting
src/devices/keyboards/         Keyboard impls (apex_3/tkl.rs, apex_7/mod.rs, apex_pro/tkl_2023/mod.rs = experimental, apex_m/m750.rs)
src/devices/headsets/          generic headset + nova7.rs (Nova 4/5/7, Nova Pro, Arctis 7+ table, experimental)
src/devices/mice/              rivalcfg mice: Modern family (modern.rs, dpi_tables.rs) and Rival 600 (rival600.rs); experimental
src/gamesense/server.rs        Axum HTTP server (port 27301)
src/audio/                     feature `audio` (pulse.rs) and `sonar` (sonar.rs)
src/gui/                     the window of the keyboard: the RGB page, the key bindings, the commands of the page (feature `gui`)
src-tauri/                   the page (HTML/CSS/JS) and icons; tauri.conf.json and capabilities/ are at the root
src/bin/                       developer binaries, built only with `--features dev-tools` (discover_actuation
                               probes actuation firmware; the others are benchmarks and probes)
examples/                      device_readback.rs, keybind_readback.rs, apex2024_threshold_test.rs (hardware read-backs)
scripts/                       local build/test commands and the Windows GUI launcher
assets/                        udev rules, desktop entry, systemd user unit, uinput config
tests/                         integration tests
docs/opengg/                   OpenGG's docs; development index in docs/opengg/development/README.md
docs/reconstructed/            how GG works (reverse-engineered), captures of GG
packaging/                     installer assets: Arch recipe, Linux desktop/udev hooks
```

---

## Source-of-truth files

When prose docs and code disagree, always trust these files. Do not quote toolchain, MSRV, or pinned dependency versions from memory or from this document; read them.

| File | What it controls |
|------|-----------------|
| `Cargo.toml` | dependency versions and pins, features, MSRV, edition |
| `rust-toolchain.toml` | toolchain channel and components |
| `src/devices/hid_reports.rs` | HID command codes and report layouts |

---

## Local checks

### Local commands

Run the smallest relevant subset for any given change.

| Step | Command |
|------|---------|
| Format check | `cargo fmt --all -- --check` |
| Lint | `cargo clippy --all-targets --locked -- -D warnings` |
| Test (Rust + frontend) | `scripts\test.cmd` / `bash scripts/test.sh` |
| Test (Rust workspace only) | `cargo test --workspace --locked` |
| Release build | `cargo build --release --locked` |
| Installers (Windows/Linux) | `scripts\package.cmd` / `bash scripts/package.sh` |

`.cargo/config.toml` builds for `x86-64-v3` by default. Set `RUSTFLAGS=-Ctarget-cpu=x86-64`
for older CPUs (`OPENGG_TARGET_CPU=x86-64` does the same in `packaging/arch/PKGBUILD`).
Add `--features <flag>` when touching feature-gated code. The `audio` feature needs `libpulse-dev` on
Debian/Ubuntu. On Windows, `--features audio` does not link (`LNK1181: cannot open input file ':libpulse-0.dll.lib'`);
check that feature on Linux instead.

See [tests/README.md](../../../tests/README.md) for suite layout, focused checks and
hardware-test boundaries.

### Scripts

The scripts resolve the project directory from their own location and preserve
command exit codes. No installation, elevation or USB capture is performed by them.

| Script | Purpose |
|--------|---------|
| `scripts/build.cmd` / `scripts/build.sh` | Build only `opengg` using `Cargo.lock`; forwards Cargo build arguments |
| `scripts/test.cmd` / `scripts/test.sh` | Run workspace Rust tests, then frontend tests; forwards Cargo test arguments |
| `scripts/package.cmd` / `scripts/package.sh` | Build NSIS/MSI on Windows or deb/AppImage on Linux; needs `tauri-cli` |
| `scripts/OpenGG-GUI.cmd` | Build and launch the Windows app with its daemon; forwards application arguments |

Run `.sh` files with Bash. Test scripts prefer Node.js 22+ and fall back to Bun
if Node is missing or too old. They fail before running Rust if neither is available.
For example, `scripts\OpenGG-GUI.cmd --help` displays application help without opening
the GUI. The launcher pauses on failure so double-click users can read the error.
The Windows build's sensor dependency preparation remains in
`tools/cpu-sensors/build.ps1`, called automatically by `build.rs`.

Installers need `cargo install tauri-cli --version "^2" --locked`. The package
scripts write to `target/release/bundle/`; formats, signing and manual Linux
steps are in [packaging/README.md](../../../packaging/README.md). macOS is not
packaged.

---

## Feature flags

| Flag | Enables | Extra dep |
|------|---------|-----------|
| *(none)* | Core RGB, GameSense, profiles | — |
| `gui` (default) | The window of the keyboard: the RGB page, the key bindings, the tray | `tauri`; Linux needs `libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `patchelf` |
| `audio` | AudioMixer, PulseAudio/PipeWire backend | `libpulse-dev` |
| `sonar` | SonarClient HTTP integration | `reqwest` |
| `remap` | `opengg remap run`: evdev key remapper (Linux only) | `evdev` (Linux target), `rustix/event` |
| `dev-tools` | The probes and benchmarks in `src/bin/`; never enabled by the build or package scripts | — |

`gui`, `audio`, `sonar`, `remap` and `dev-tools` are independent; do not couple them. Experimental protocol paths are not feature-gated; they carry
`[EXPERIMENTAL]` labels instead (see `docs/opengg/reference/protocol-status.md`).

---

## Hard constraints

1. **HID reports**: always use `HidReportBuilder` and typed helpers in `src/devices/hid_reports.rs`. Never build raw byte arrays by hand.
2. **hidapi pin**: keep the exact `=` pin on `hidapi` in `Cargo.toml`; changing it requires explicit task justification.
3. **GameSense CORS**: enforce localhost-only origin; the policy may only be tightened, never relaxed.
4. **Propagate errors**: use `?` or return an explicit `Err` value — no `unwrap` or `expect` in production paths.
5. **Error types**: `crate::error::Error` with `thiserror` at library boundaries; `anyhow` with `context()` in `src/main.rs` and binaries.
6. **Protocol accuracy**: label new protocol work clearly; never state it as confirmed unless tested on hardware. See `protocol-status.md` for per-device evidence. Apex Pro profile writes remain blocked after an unsafe hardware result; do not bypass the safety gates.
7. **Minimal scope**: fix what the task asks, nothing more. No opportunistic refactors.
8. **No mutable global state**, no panics in non-test code (unless explicitly fatal and documented), no ignored `Result`s.
9. **`unsafe` blocks** must have an inline `// SAFETY:` comment stating the concrete invariant, including relevant memory, aliasing and FFI preconditions. Verify that the invariant is enforced and prefer safe abstractions when available.
10. **Platform-gated deps**: Unix-only crates (`rustix`) live under `[target.'cfg(unix)'.dependencies]`; keep uses behind matching `cfg`.

---

## Rust conventions

- Naming: `snake_case` for functions and modules, `PascalCase` for types and traits, `SCREAMING_SNAKE_CASE` for constants.
- `rustfmt.toml`: edition 2024 style, max 120 columns, 4-space indentation.
- Prefer `&T` borrows over owned values when ownership is not needed.
- New dependencies require justification; avoid heavy transitive deps.
- No comments that restate what the code does — comment only non-obvious invariants or workarounds.

---

## Working rules

- **Search before reading**: `rg 'TypeName|fn_name' src/`, then read only the relevant lines. Large files: `src/main.rs`, `src/devices/hid_reports.rs`.
- **Documents**: only create planning or analysis documents when explicitly requested.

---

## Protocol research notes

The following captures and observations are dated research context, not authorization to write
profiles. Current source safety gates and per-device status in `../reference/protocol-status.md` take precedence.

- `docs/opengg/development/` was checked against source on 2026-10-15 (`docs/opengg/development/README.md` lists each
  file and its state). Source still wins; verify before acting on a doc claim.
- Command-code status (confirmed / experimental / placeholder): `docs/opengg/reference/protocol-status.md`.
- Apex Pro TKL 2023 wired (PID `0x1628`, firmware `1.19.7`): transport, lighting frame, profile blob, slot map,
  checksum, 64-byte commands, GG's stored config and the Frida trace are in
  `docs/reconstructed/captures/apex-pro-tkl-2023.md`. All `[EXPERIMENTAL]`. Invariants to keep in mind:
  - **Hardware evidence is thin**: `opengg rgb color FF0000` turned the board solid red (2026-10-14, GG stopped,
    user-confirmed) and one per-key frame lit one key (2026-10-21). Other colours, Linux hidraw and actuation are untested.
  - **The profile is written the way GG writes it**: the application holds the configuration of the
    profile and pushes the whole blob whenever a setting changes. Two families, two paths:
    - The **2022+ family**: the configuration becomes the blob with GG's own conversion
      (`convert-config-to-onboard`, in `src/devices/keyboards/protocol/apex_2022/profile_config.rs`) and the blob goes in
      with GG's frames - erase, 25 chunks, validate, deploy. The file of a profile is `0x80` plus the
      slot. The macro block is *not* converted: GG's engine does that with a function of its own that is
      not in the specification, so a profile with macros loses them.
    - The **legacy platform** (the Apex 7 and the Apex Pro family): the keyboard's own profile is read,
      the bindings go into it, and it is written back and deployed. What the keyboard keeps - its
      lighting, its GUID, its macro block - stays the keyboard's. On the Apex Pro 2024 only the Keybind
      page writes, and only the bytes GG captures verified (`src/devices/keyboards/apex_pro/gen3/editor.rs`).
  - **The on-board profile of the legacy platform does not have one shared layout**: the Apex 7 carries
    the Rapid Tap block in its profile (schema A: 11,648 bytes, schema B: 11,696), while the Apex Pro
    family names a **different layout per schema word** - A: 11,788, B/C: 12,348, D/E: 12,508,
    F: 12,560 (`base_apex_pro.lisp:135-386`). The schema word is not just a revision of one layout.
    The frames are the same for both families; the codec decides the layout.
  - **The Keybind page holds no document** (2026-12): it reads a config from the keyboard, collects changes and
    writes them over the config it read. The former document editor (local libraries, GG import, files) was
    removed.
  - **The live mapping table (`00 36`) is the fallback, not the way GG works**: GG rewrites the profile
    instead. The live frames are implemented and the write verifies itself against a read-back, but a
    live binding does not survive a reset.
  - **No actuation or lighting read-back exists on this firmware** (Frida trace, 2026-10-21: GG never issues
    `GET_FEATURE`). Do not add read-back commands for the actuation or the lighting blocks.
  - **GG overwrites OpenGG** at about 19 fps while `SteelSeriesEngine.exe` runs. Stop GG before any hardware test.

### Verification tooling (Windows)

Use these to check protocol claims against what official GG really does, before promoting any status. Never modify
the target process or GG's files. Record device, firmware and date for every result.

| Question | Tool | How |
|----------|------|-----|
| What bytes does GG put on the wire? | USBPcap + tshark | `C:\Program Files\USBPcap\USBPcapCMD.exe -d \\.\USBPcap1 -o <file> -A` (no args = interactive, hangs). Read with `C:\Program Files\Wireshark\tshark.exe -e frame.time_epoch -e usb.data_fragment`; filter `usb.setup.bRequest==9 && usb.bmRequestType==0x21 && usb.setup.wValue==0x0300` (`0x0200` = output reports). Re-check the device address after changing ports. |
| Which HID calls does the engine make, and does a UI action trigger a command? | Frida (`frida`, `frida-trace` in `~/.venv`; or `rea` MCP `start_frida_session` / `instrument_with_frida`) | Attach read-only to `SteelSeriesEngine.exe`; hook kernel32 `ReadFile` / `WriteFile` / `DeviceIoControl` for small buffers only (large-buffer hooks coincided with engine restarts). Heap reads (`ReadProcessMemory`) recover the decoded live settings JSON; `*.edevice` files are encrypted and need no decryption. |
| What does a GG binary do (`HIDDLL.dll`, `SSEdevice.dll`)? | Ghidra, else `rea` MCP (Rizin/Cutter tools) | Ghidra is not on PATH on this machine; use `analyzeHeadless` if installed. Prefer Frida first, static analysis only when runtime tracing cannot answer. |
| What config does GG store? | SQLite, read-only | `C:\ProgramData\SteelSeries\GG\apps\engine\db\database.db`, table `configurations`, column `settings`, `device_id` 242. Open with GG stopped. |

A capture or trace proves what GG sends; it does not make an `opengg` frame Confirmed. Confirmed needs the frame
replayed from `opengg` on hardware (see `docs/opengg/reference/protocol-status.md`).

Gotchas:
- Stop GG: kill every `SteelSeries*` process, or the engine respawns. Restart from `C:\Program Files\SteelSeries\GG`
  with `SteelSeriesGGEZ.exe -dataPath="C:\ProgramData\SteelSeries\GG" -dbEnv=production`
  (`SteelSeriesGG.exe` alone exits with code 2).
- Never launch GUI capture prompters with `-WindowStyle Hidden`; it hides the form.
- `ctx_execute_file` refuses paths outside the project; run analysis scripts with `python -I <script> <args>`.
- Capture artifacts are stored outside the repo in a local `gg-capture-artifacts/` directory: `blobs.bin` / `blobs3.bin`
  (12,500-byte profile blobs, 8 distinct) and `profile_crc_check.py <blob files>`. The original pcaps are gone.

---

## Backlog

Tracked in [roadmap.md](roadmap.md) only. Do not duplicate status here.
