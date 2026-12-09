# 📊 System monitor, daemon and screens

OpenGG renders GG's **System Monitor** on the 128×40 OLED of the Apex keyboards and
publishes the same figures as GameSense events. The pieces are:

- `opengg stats` — print the figures in a terminal.
- `opengg screen` — draw a preview, a test pattern or one statistic on a panel.
- `opengg daemon` — keep devices, screens, lighting and the GameSense server running.
- `opengg server` — run only the GameSense HTTP server.

## Figures and sources

| Figure | Source |
|--------|--------|
| CPU load | `sysinfo` |
| Memory | `sysinfo`, in the format GG uses |
| GPU load, memory, temperature | DXGI/PDH on Windows; `nvidia-smi` or DRM sysfs/hwmon on Linux; missing readings stay missing |
| CPU temperature | Linux: hwmon (`coretemp`, `k10temp`, `zenpower`); Windows: the optional LibreHardwareMonitor helper over a local per-user pipe |

OpenGG reports `N/A` rather than inventing a number. A GPU with no readable sensor, a
virtual machine or a container without `/sys` will simply show fewer lines.

### `opengg stats`

```text
opengg stats [--json] [--watch] [--interval <seconds>]
```

`--interval` defaults to `2` seconds; `--watch` refreshes until Ctrl+C. `--json` prints
the same snapshot as an object, suitable for scripting.

```bash
opengg stats
opengg stats --json
opengg stats --watch --interval 1
```

### Windows CPU temperatures and PawnIO

CPU package temperature needs elevated access. OpenGG uses LibreHardwareMonitor 0.9.6
through a small Rust helper that hosts the .NET Framework CLR, and PawnIO as the kernel
driver.

1. Install the **official signed PawnIO 2.0 or newer** from
   [pawnio.eu](https://pawnio.eu/). OpenGG does not bundle or run the installer.
2. Use **Enable CPU sensors** in the desktop app, or the same control in the OLED page.
3. The app checks the installed driver **before** asking for UAC. A missing or outdated
   driver opens an in-app dialog; **OK** opens the official website. Nothing is installed
   by that dialog.
4. If OpenGG is already elevated, the helper starts without a second prompt.
5. **Start CPU sensors automatically** (under the Monitor preview) asks once, then lets OpenGG start the helper
   without a prompt: the helper is copied to `C:\Program Files\OpenGG\cpu-sensors\` and run by the hidden
   scheduled task `\OpenGG\CPU sensors`. Turning it off removes both. After an OpenGG update, turn it on again. See
   [Desktop app](desktop-app.md#monitor).

Windows or antivirus may block the helper. OpenGG does not disable security settings and
does not add exclusions. CPU temperature is optional: everything else works without it.

## The screen

The panel is 128×40 monochrome pixels. OpenGG draws the same layout as GG:

- a 32-pixel icon column, then text;
- an 8×16 Unifont glyph set (the font GG ships);
- the event icons extracted from GG (`CPU`, `GPU`, `RAM`, `temperature`).

### `opengg screen preview`

```text
opengg screen preview [--png <file>] [--event <cpu|gpu|ram|temp>]
```

Renders to the terminal as ASCII art and optionally writes a PNG. It reads sensors but
never opens a keyboard.

### `opengg screen show`

```text
opengg screen show [--event <cpu|gpu|ram|temp>] [--device <pid>]
```

Draws one statistic on a connected keyboard of GG's GameSense OLED family (the `0x61` screener: Apex Pro, Apex 7,
Apex Pro TKL, Apex 7 TKL, Apex 5 and their 2024 models). Without `--device`, the first such keyboard is used.
`[EXPERIMENTAL]` on every keyboard but the Apex Pro 2024 (`0x1640`).

### `opengg screen pattern` and `pattern-filled`

Draw diagnostic test images. `pattern-filled` fills the top of the panel, which makes
bit-order or layout problems obvious. Both accept `--device <pid>`.

A wrong bitmap layout is a display bug, not a hardware fault. The two commands exist so
the layout can be checked without running the daemon.

## The daemon

```bash
opengg daemon
opengg daemon --hidden    # Windows autostart: no console window
```

What it does:

1. On Windows, takes a per-login mutex; a second daemon normally exits. Linux does not
   enforce a single daemon, and Windows continues without the claim if mutex creation fails.
2. Loads `config.toml` and applies saved polling rates.
3. Restores `device_state.json` lighting for every keyboard and headset that connects.
4. Watches hot-plug events and opens new devices.
5. Starts the GameSense server when `gamesense.enabled = true`.
6. Publishes `UPDATE-CPU-STATS`, `UPDATE-GPU-STATS`, `UPDATE-RAM-STATS` and
   `UPDATE-TEMP-STATS` when `stats.enabled = true`.
7. Runs the screen writer: it renders the current statistic and writes it to the panel
   on `screen_interval_secs`, switching events every `screen_switch_secs`.
8. Runs the lighting animation loop.
9. On Ctrl+C or SIGTERM, stops hot-plug monitoring, saves final device states and exits.

The daemon is the only component that paints the panel. The desktop app shows a preview;
it does not feed the screen in the background. If the app says the live screen has not
started, the daemon is not running or the GameSense server is disabled.

`opengg server --port <n>` starts only the GameSense HTTP server. It is useful when you
want events for an overlay but do not want device control.

### Autostart

```text
opengg autostart enable
opengg autostart disable
opengg autostart status
```

On Windows this writes or removes a per-user `Run` entry that starts
`opengg daemon --hidden`. No administrator right and no service are involved. The entry
records the absolute path of the executable that ran `enable`; re-run it after moving or
updating the binary. `status` compares the recorded command with the current binary and
says when they differ.

On Linux, use the systemd **user** unit instead:

```bash
systemctl --user enable --now opengg.service
```

The unit runs `/usr/bin/opengg daemon` and restarts on failure. The `.deb` installs it
but does not enable it; the window (`opengg gui`) enables and starts it when it opens.

## GameSense contract

The server listens on `127.0.0.1:27301` by default and exposes the event names GG's own
System Monitor uses:

| Event | Lines |
|-------|-------|
| `UPDATE-CPU-STATS` | title, percent, data |
| `UPDATE-GPU-STATS` | title, percent, data |
| `UPDATE-RAM-STATS` | title, percent, data |
| `UPDATE-TEMP-STATS` | title, celsiusCPU, celsiusGPU |

The pseudo-game is `STATS`, displayed as `System Monitor`. A client that already binds
those events can bind OpenGG's. Endpoints, CORS behaviour and the differences from
official GG are documented in [GameSense server notes](../development/gamesense-server.md).

## Cadence

```toml
[stats]
enabled = true
poll_interval_secs = 1     # sensor sampling and GameSense events
screen_interval_secs = 1   # panel refresh
screen_switch_secs = 5     # how long one event stays visible
screen_slot = 1            # profile slot used for the picture
```

The screen writer waits for the picture over a channel rather than holding the device
lock, so a slow panel write does not stretch the sampling period.

## Troubleshooting

| Symptom | Check |
|---------|-------|
| `stats` shows no temperature | Windows: PawnIO installed and helper enabled. Linux: `coretemp`/`k10temp` loaded and readable. |
| Panel stays on the old picture | Daemon running? `gamesense.enabled` true? `stats.enabled` true? |
| Two daemons, no error | On Windows the second normally exits; Linux has no single-instance enforcement. |
| Autostart does nothing | `opengg autostart status`; move the binary and re-enable if the path changed. |
| App preview works, panel does not | The app does not feed the panel; start `opengg daemon`. |
