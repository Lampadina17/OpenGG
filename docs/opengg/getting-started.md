# 🚀 Getting started

This page takes you from a clean machine to a running OpenGG build.

## Supported platforms

| Host | Support |
|------|---------|
| Windows 10/11, x86-64 | Built and tested. Windows is the primary development host. |
| Linux, x86-64, X11 or Wayland with a WebKitGTK desktop | Built on Linux. Device access needs udev rules. |
| macOS | **Not supported.** Untested, and distributing a signed app would need Apple signing and notarization. |

The default build targets **x86-64-v3** CPUs. On an older x86-64 processor, set
`RUSTFLAGS=-Ctarget-cpu=x86-64` (Windows PowerShell:
`$env:RUSTFLAGS="-Ctarget-cpu=x86-64"`) before building.

## Requirements

- Rust from [rustup](https://rustup.rs). The minimum version is in `Cargo.toml`;
  `rust-toolchain.toml` selects the stable channel.
- A C toolchain for the hidapi and SQLite dependencies.

### Windows

Install **Visual Studio Build Tools** with the **Desktop development with C++**
workload. No .NET SDK, C# compiler or WebView2 runtime download is required for the
build itself: the CPU sensor helper is a Rust binary and the WebView2 bootstrapper is
embedded in the installer.

The build script also downloads checksum-verified CPU sensor dependencies and compiles
the Rust helper that hosts the .NET Framework v4 CLR. It does not install a driver.

### Linux (Debian/Ubuntu)

```bash
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev \
  libayatana-appindicator3-dev librsvg2-dev patchelf
```

For the optional features:

```bash
sudo apt install libpulse-dev          # --features audio
sudo apt install libevdev-dev          # --features remap (evdev + uinput)
```

The window needs a running desktop session. A headless machine can build and use the
CLI, but `opengg gui` will fail to open a window.

## Build

```bat
scripts\build.cmd --release
target\release\opengg.exe --help
```

```bash
bash scripts/build.sh --release
./target/release/opengg --help
```

Both scripts build only the `opengg` binary, use `Cargo.lock`, and forward normal Cargo
arguments. Without `--release`, the output is in `target/debug/`.

Useful variations:

```bash
bash scripts/build.sh --release --no-default-features   # CLI, no desktop window
bash scripts/build.sh --release --features sonar        # Sonar API client
bash scripts/build.sh --release --features audio        # Linux PulseAudio/PipeWire mixer
bash scripts/build.sh --release --features remap        # Linux key remapper
```

Feature flags are independent. `dev-tools` builds the manual probes and benchmarks in
`src/bin/` and is never included by the scripts or installers:

```bash
cargo build --locked --features dev-tools --bin discover_actuation
```

Do **not** use `--all-features` on Windows: `audio` and `remap` bring Linux-only
dependencies and `audio` does not link there.

For a development loop on Windows, double-click `scripts\OpenGG-GUI.cmd` (or run it from
a terminal). It builds and launches the app without a subcommand, which starts the
window, tray icon and daemon together. Extra arguments are passed to `opengg`; for
example `scripts\OpenGG-GUI.cmd --help` prints the help without opening the window.

## Install a package

Windows and Linux packages are build outputs of the Tauri bundler. They are unsigned.

```bat
scripts\package.cmd
```

```bash
bash scripts/package.sh
```

Output is in `target/release/bundle/`:

- `nsis\OpenGG_<version>_x64-setup.exe` — per-user install, no elevation.
- `msi\OpenGG_<version>_x64_en-US.msi` — per-machine install, requires elevation.
- `deb\*.deb` — binary, desktop entry, icon, udev rules and the systemd user unit.
- `appimage\*.AppImage` — one executable; udev rules and the user unit are manual.

On Arch Linux, use `packaging/arch/PKGBUILD`. The complete matrix, dependencies and
signing notes are in [packaging/README.md](../../packaging/README.md).

### Linux device permissions

Both the `.deb` and a manual build need udev rules so a desktop user can open the HID
interfaces:

```bash
sudo cp assets/70-steelseries.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules
sudo udevadm trigger
```

Reconnect the device afterwards. The `.deb` installs the same file and reloads udev
from its post-install hook.

The systemd unit is a **user** unit, not a system service:

```bash
systemctl --user enable --now opengg.service
```

A daemon started outside an active desktop session may also need membership in the
`input` group. After adding yourself, log out and back in:

```bash
sudo usermod -aG input "$USER"
```

The AppImage cannot install either file. Copy the udev rule and the user unit by hand
from `assets/`.

For `--features remap`, load `uinput` at boot and give the `input` group write access to it (a
separate rule, not installed by any package, because it lets that group inject keystrokes):

```bash
sudo cp assets/opengg-uinput.conf /etc/modules-load.d/
sudo cp assets/70-steelseries-uinput.rules /etc/udev/rules.d/
```

## First run

1. Close the official SteelSeries GG. Its engine rewrites the keyboard continuously
   and will fight OpenGG for the lights.
2. Connect the device and list it:

   ```bash
   opengg devices
   ```

   On Windows, several HID collections belong to one physical device; `devices` prints
   one row per physical device.
3. Try a harmless read or preview first:

   ```bash
   opengg screen preview --event cpu
   opengg stats
   ```

4. Open the desktop window:

   ```bash
   opengg gui
   ```

5. Start the daemon when you want live OLED statistics and the GameSense server:

   ```bash
   opengg daemon
   ```

On Windows, enabling **Start the daemon at login** (or running
`opengg autostart enable`) writes a per-user `HKCU\...\Run` entry. It starts
`opengg daemon --hidden`, needs no administrator rights and installs no service.

## Where the files are

| Item | Windows | Linux |
|------|---------|-------|
| Config | `%APPDATA%\opengg\opengg\config.toml` | `$XDG_CONFIG_HOME/opengg/config.toml` (usually `~/.config/opengg/config.toml`) |
| Device state | `device_state.json` in the same directory | same |
| Profiles | `profiles\` in the same directory | `profiles/` in the same directory |
| HID logs | `logs\opengg_hid_diagnostics_*.log` | `logs/opengg_hid_diagnostics_*.log` |

The paths come from `ProjectDirs::from("com", "opengg", "opengg")`. A missing
`config.toml` is read once from the legacy `com.steelseries-gg/ssgg` directory. See
[Configuration](guides/configuration.md) for the sections and defaults.

## Update and uninstall

- **Source build:** rebuild with the same script and replace the binary.
- **Windows installers:** uninstall from **Apps & features**. The NSIS build is per-user;
  the MSI is per-machine.
- **Debian package:** `sudo apt remove opengg`. The user unit and configuration are not
  removed automatically; delete them if you want a clean slate.
- **AppImage:** delete the file.
- **Autostart:** `opengg autostart disable` before removing the binary, otherwise the
  login entry points at a missing executable.

## Next steps

- [Command line reference](guides/command-line.md)
- [Desktop app](guides/desktop-app.md)
- [Lighting](guides/lighting.md)
- [On-board profiles](guides/onboard-profiles.md)
- [Troubleshooting](guides/troubleshooting.md)
- [Supported devices](reference/supported-devices.md)
