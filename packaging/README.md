# Packaging

OpenGG is distributed as source builds and, on Windows and Linux, as installers built
by the [Tauri bundler](https://v2.tauri.app/distribute/). **macOS is not packaged**: it
is untested and would require Apple signing and notarization.

## Prerequisites

- The platform requirements from [Getting started](../docs/opengg/getting-started.md).
- The Tauri CLI, installed once:

  ```bash
  cargo install tauri-cli --version "^2" --locked
  ```

- Internet access on the first bundle: Tauri downloads NSIS/WiX and the WebView2
  bootstrapper on Windows, and the AppImage tooling on Linux, into its cache.

Both package scripts forward extra arguments to `cargo tauri build`. Do not add
`--locked`: the Tauri CLI does not accept it. Put Cargo arguments after `--`.

## Targets

`tauri.conf.json` enables the bundler and lists exactly four formats:

```json
"targets": ["deb", "appimage", "nsis", "msi"]
```

Each host builds only its own subset. The scripts select it explicitly:

| Host | Script | Formats |
|------|--------|---------|
| Windows | `scripts\package.cmd` | `nsis`, `msi` |
| Linux | `bash scripts/package.sh` | `deb`, `appimage` |
| macOS | — | refused |

## Windows

```bat
scripts\package.cmd
```

Output in `target\release\bundle\`:

| File | Install scope | Notes |
|------|---------------|-------|
| `nsis\OpenGG_<version>_x64-setup.exe` | Current user | No administrator rights. |
| `msi\OpenGG_<version>_x64_en-US.msi` | Machine | Requires administrator rights. |

- The installers embed the WebView2 **bootstrapper** in silent mode. Internet is needed
  only when WebView2 is missing, which is unusual on Windows 10/11.
- The CPU sensor helper is compiled into `opengg.exe`; no side files are installed.
- The probes and benchmarks in `src/bin/` need `dev-tools` and are never bundled.
- The NSIS installer is per-user because `installMode` is `currentUser` in
  `tauri.conf.json`.

## Linux

```bash
bash scripts/package.sh
```

The script refuses non-Linux hosts, including macOS. Output in
`target/release/bundle/`:

| File | Contents |
|------|----------|
| `deb/*.deb` | Binary, desktop entry, icon, udev rules and the systemd **user** unit. |
| `appimage/*.AppImage` | One executable. It cannot install udev rules or the user unit. |

`.deb` details:

- Declared dependencies: `libwebkit2gtk-4.1-0`, `libgtk-3-0`,
  `libayatana-appindicator3-1`, `libudev1`.
- Installs `assets/70-steelseries.rules` to `/usr/lib/udev/rules.d/` and
  `assets/opengg.service` to `/usr/lib/systemd/user/`.
- The post-install hook reloads udev. It does **not** enable the user unit: the window
  (`opengg gui`) enables and starts it the first time it opens, and restarts it when the
  running daemon is older than the window. `systemctl --user enable --now opengg.service`
  does the same by hand.
- The post-remove hook reloads udev again.

AppImage details:

- Bundles its own libraries but cannot place files outside the image.
- Copy `assets/70-steelseries.rules` and `assets/opengg.service` by hand for device
  access and the background daemon.

The desktop entry comes from `packaging/linux/opengg.desktop.hbs`, which runs
`opengg gui`. The plain `opengg` entry would print help on Linux instead of opening the
window.

## Arch Linux

```bash
cd packaging/arch
makepkg -si
```

`PKGBUILD` builds the release tag with `cargo build -r --frozen --bin opengg` and
installs the binary, desktop entry, icon, udev rules, systemd user unit, license and
README.

Before a release:

1. Set `pkgver` to the tag without the leading `v`.
2. Replace `sha256sums=('SKIP')` with the real checksum.
3. `opengg.install` reloads udev and prints the `input` group and `systemctl --user`
   steps.

`OPENGG_TARGET_CPU=x86-64` overrides the default `x86-64-v3` build for older CPUs.

## What has been verified

| Format | Verified on this repository |
|--------|-----------------------------|
| NSIS | Built and checked on Windows. |
| MSI | Built and checked on Windows. |
| `.deb` | Not built here; build on Linux and smoke-test before publishing. |
| AppImage | Not built here; build on Linux and smoke-test before publishing. |
| Arch recipe | Not built here. |

Only the installers built on the matching host are meaningful. A cross-built Linux
package is not a test.

## Signing and distribution

No code-signing certificate is configured.

- **Windows** — SmartScreen warns about an unknown publisher. Sign the `.exe` and
  `.msi` before a public release.
- **Linux** — packages are unsigned; publish a checksum or sign the repository
  metadata if you distribute through one.
- **macOS** — out of scope. A signed and notarized build would need an Apple
  developer identity and a separate packaging path.

Unsigned packages are suitable for local testing and for users who build from source,
not for a public release.

## Files in this directory

| Path | Purpose |
|------|---------|
| `arch/PKGBUILD` | Arch Linux recipe. |
| `arch/opengg.install` | Arch post-install message and udev reload. |
| `linux/deb-postinst.sh` | Debian/Ubuntu post-install udev reload. |
| `linux/deb-postrm.sh` | Debian/Ubuntu post-remove udev reload. |
| `linux/opengg.desktop.hbs` | Desktop entry template used by the `.deb`. |

The remaining bundle configuration lives in `tauri.conf.json` at the repository root.
