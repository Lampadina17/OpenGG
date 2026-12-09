# 🏗️ Architecture

One Cargo workspace, one binary, one library. The binary is the user interface; the
window and the daemon are built on the same library.

```text
opengg (workspace)
├── Cargo.toml            root package: lib + bin
├── src/                  library and binary
├── src-tauri/            Tauri window, capabilities and frontend assets
├── tools/cpu-sensors/    workspace member: Windows CPU sensor helper
├── scripts/              build, test, package, Windows launcher
├── assets/               udev rule, desktop entry, systemd user unit, uinput module
├── packaging/            Tauri bundler assets and the Arch recipe
└── tests/                integration tests, frontend tests, profile fixtures
```

## Crates and features

| Target | Contents |
|--------|----------|
| `opengg` library (`src/lib.rs`) | Everything reusable: devices, RGB, profiles, GameSense, screens, statistics, configuration, validation. |
| `opengg` binary (`src/main.rs`) | clap command tree, command handlers, daemon, per-login instance claim. |
| `tools/cpu-sensors` | A Rust helper that hosts the .NET CLR and reads LibreHardwareMonitor; consumed by the library on Windows only. |

Features:

| Feature | Default | Adds |
|---------|---------|------|
| `gui` | yes | `src/gui/`, Tauri window, tray |
| `audio` | no | PulseAudio/PipeWire mixer (`src/audio/pulse.rs`) |
| `sonar` | no | Sonar HTTP client (`src/audio/sonar.rs`) |
| `remap` | no | evdev/uinput remapper (`src/input/`) |
| `dev-tools` | no | binaries under `src/bin/` |

Experimental protocol paths are **not** generally feature-gated. Some operations are
guarded at run time by explicit confirmation, device selection or a refusal constant;
the experimental label itself does not imply a safety gate.

## Library modules

| Module | Responsibility |
|--------|----------------|
| `config` | `config.toml` schema, platform paths, legacy migration, atomic save. |
| `device_state` | `device_state.json`: last lighting and headset settings per physical device. |
| `devices` | Enumeration, fingerprints, HID reports, drivers, on-board codecs, backups. |
| `rgb` | `Color`, `Effect`, effects rendering and `RgbController`. |
| `profiles` | Local profile documents (`profiles/*.json`). |
| `gamesense` | Axum HTTP server and the event/Chroma protocol. |
| `screen` | 128×40 bitmap, font, icons and PNG output. |
| `stats` | CPU, memory, GPU and temperature collection. |
| `diagnostics_export` | Bug-report collection and serialization. |
| `performance` | RGB timing counters and the optimization layer. |
| `pollrate` | OS-level keyboard/mouse polling-rate changes. |
| `validation` | `RgbValidator`, used by `opengg validate`. |
| `fs_utils` | Secure file and directory creation. |
| `input` | `remap` feature: bindings, text, commands, macros, evdev/uinput. |
| `gui` | `gui` feature: Tauri commands, document model, lighting panel, OLED. |

### `devices` in detail

```text
devices/mod.rs           VID/PID tables, DeviceInfo, DeviceManager, deduplication,
                         zone counts, control-endpoint ranking
devices/discovery.rs     hot-plug events, fingerprints, onboard-candidate selection
devices/hid_reports.rs   report builders and command codes
devices/keyboards/       per-family drivers, the on-board profile stack, and models.rs
                         (KEYBOARD_MODELS: class, frame and interface per keyboard PID)
devices/headsets/        generic headset plus nova7.rs
devices/mice/            modern.rs, dpi_tables.rs and rival600.rs
```

The keyboard stack is layered so a protocol change does not reach the CLI:

1. **Driver** — `apex_7/mod.rs`, `apex_pro/tkl_2023/mod.rs`, `apex_m/m750.rs`, `apex_3/tkl.rs`. Owns
   the report layout of one family.
2. **Codec** — `onboard.rs`, `protocol/macho/transfer.rs`, `protocol/macho/profile.rs`,
   `apex_pro/gen3/schema_f.rs`. Framing, payload geometry, checksum, decode and encode.
3. **Safety** — `io_gate.rs`, `backup.rs`, `protocol/apex_2022/profile_config.rs`. Transaction lease,
   backup verification and the recovery/qualification gates.
4. **Tables** — `protocol/macho/key_tables.rs`, `protocol/apex_2022/key_tables.rs`, `mappings.rs`, `macros.rs`.
   Static data that maps HID usages to names and on-board structures.

`DeviceManager` returns raw HID collections; `deduped_devices` in the binary folds them
into one row per physical device for display. `fingerprint` is the identity used by hot
plug and by `device_state.json`.

## Binary modules

| Module | Responsibility |
|--------|----------------|
| `cli.rs` | clap types; the authoritative command names, options and defaults. |
| `main.rs` | dispatch, device-manager construction, the `cmd_*` handlers that stayed in the binary. |
| `commands/` | `onboard`, `actuation`, `device`, `mouse`, `oled`, `screen`, `stats`, `diagnostics`, `performance`, `app`, `gui`. |
| `daemon.rs` | long-running device loop, hot plug, lighting animation, screen writer, GameSense. |
| `autostart.rs` | Windows `Run` entry, console hiding, Linux no-op status. |
| `instance.rs` | Per-login single-instance claim for the daemon. |

## Startup paths

```text
opengg [no subcommand]
├── Windows  → cmd_app(): window + tray on the main thread,
│              daemon on its own thread and Tokio runtime
└── else     → help

opengg gui             → gui::run(None): window only, no daemon
opengg daemon          → cmd_daemon(): no window
opengg server          → GameSense only
opengg <command>       → command handler, then exit
```

`cmd_app` checks `instance::daemon_is_running()` first. If a daemon is already running,
the window does not start a second one; it talks to the hardware directly for lighting
and leaves the screens and the GameSense port to the daemon.

## Data flow

### Lighting

```text
CLI rgb … ──► DeviceManager::keyboards() ──► driver frame ──► HID
   │
   └──► device_state.json

GUI RGB page ──► LightingPanel ──► daemon channel (when a daemon owns lighting)
                              └──► driver frame (when it does not)

daemon ──► animation loop ──► driver frame ──► HID
       └──► device_state.json (dirty flush, shutdown flush)
```

### On-board profiles

```text
opengg onboard read ──► codec.read_slot ──► decode ──► JSON report
opengg onboard decode ──► decode file ──► JSON report            (no device)
opengg onboard encode ──► JSON report ──► payload ──► bytes      (no device)
opengg onboard write  ──► encode or raw bytes ──► write plan ──► frames ──► HID
                                                                └── deploy
opengg onboard backup ──► read every slot twice ──► images + manifest
```

The Keybind page uses the same codec through `src/gui/keymap.rs`: it reads a config twice
(`apex_pro::gen3::editor::read_twice`), and writes only through the checked plan of `apex_pro::gen3::editor` and the session of `apex_pro::gen3::session`.
Backup and restore are CLI-only.

### Screens and statistics

```text
stats::collect() ──► ScreenEvent ──► screen::render() ──► ScreenBitmap
                                                   ├──► terminal / PNG (preview)
                                                   └──► keyboard panel (daemon or `screen show`)

stats::collect() ──► GameSense events ──► local HTTP server ──► clients
```

The daemon's screen writer receives the rendered bitmap over a channel, so a slow panel
write does not hold the sampling lock. The GameSense producer requires the server; with
`gamesense.enabled = false` the daemon warns and writes no screen updates.

### Window

```text
frontend JS ──► invoke(command) ──► #[tauri::command] in src/gui/
                                   ├── AppState (manager, lighting, document, reader, config)
                                   ├── operating-system telemetry (independent)
                                   └── file-only paths for offline documents
```

`AppState` keeps the device manager, the lighting panel, the open document, the on-board
reader, the configuration and the system monitor behind separate locks. A Tauri command
that does not need hardware must not take the manager lock.

## Safety boundaries

These are architectural, not cosmetic. Do not route around them.

| Boundary | Where | Behaviour |
|----------|-------|-----------|
| Single daemon | `src/instance.rs` | Named per-login mutex on Windows; no enforcement on other platforms. Mutex creation failure permits startup. |
| HID transaction lease | `devices/keyboards/io_gate.rs` | Cooperative, reentrant, model-wide lock; fails instead of interleaving. It cannot exclude GG. |
| Explicit write consent | `src/cli.rs`, `src/gui/` | `--yes`, or a confirmed Apply button. No default authorisation. |
| Write planning | `onboard.rs`, `protocol/apex_2022/profile_config.rs` | Frames are built before they are sent; unsupported geometry is an error. |
| Read-back | `commands/onboard.rs` | A restore is verified by reading the slot back. |
| Backup integrity | `devices/keyboards/backup.rs` | Format tag, plain names, containment, length, SHA-256, schema word, CRC-32/MPEG-2. |
| Recovery gate | `backup::ensure_deploy_allowed`, `RESTORE_HARDWARE_QUALIFIED` | Restore and deploy from a backup stay blocked. |
| Keybind scope | `gui/keymap.rs`, `apex_pro::gen3::editor::plan_region` | Apex Pro 2024 (`0x1640`, fw 4.16.8) only; only the bytes a GG capture verified may change. |
| Privileged sensor consent | `gui/enable_cpu_sensors(confirmed)` | Refuses without an explicit confirmation and checks PawnIO first. |
| Promptless sensor task | `stats/libre/task.rs` | Registered only from the switch, through one UAC prompt, for the account signed in. The task runs a helper copy under Program Files (paths read from HKLM, redirected folders refused), never one in a user-writable folder; OpenGG runs it only when that copy is of its own version. |
| Remapper escape | `input/remapper.rs` | Both Ctrl and both Shift for two seconds, checked before bindings. |

A refusal is part of the contract. Documentation must describe the refusal, not a flag
that would bypass it.

## Concurrency model

- The CLI is a Tokio program: `main` is `async`, and handlers await device work.
- Tauri owns the main thread on Windows. `cmd_app` starts the daemon on a named thread
  with its own multi-thread runtime because the window cannot block.
- The daemon uses `tokio::sync::RwLock` for shared state and channels for requests and
  rendered screens.
- Blocking HID work is done under a manager or panel lock, never while awaiting the
  frontend.
- `DeviceIoGate` is thread-reentrant but not handle-reentrant: two HID handles to the
  same VID/PID serialise or fail.

## File I/O

All persistent state goes through `Config::config_dir()` (`ProjectDirs`), except the
device transaction lock, which lives under the local data directory
(`OpenGG/device-locks/`). Directory and file permissions are tightened on Unix
(`0700`/`0600`) by `fs_utils`. Writes are atomic where a torn file would corrupt state.

## What is intentionally absent

- No background service installed by the program; autostart is a per-user entry.
- No telemetry, account or cloud API.
- No firmware update path.
- No macOS support.
- No CI/CD: checks are local scripts, and the lockfile is committed.
- No agent configuration required to build or test.
