# ⚙️ Configuration and data files

OpenGG keeps everything under the operating system's application configuration
directory, resolved with `ProjectDirs::from("com", "opengg", "opengg")`:

| Platform | Directory | Example |
|----------|-----------|---------|
| Windows | `%APPDATA%\opengg\opengg\` | `C:\Users\you\AppData\Roaming\opengg\opengg\` |
| Linux | `$XDG_CONFIG_HOME/opengg/` | `~/.config/opengg/` |

```text
opengg/                      (or opengg\opengg\ on Windows)
├── config.toml
├── device_state.json
├── profiles/
│   └── <name>.json
└── logs/
    └── opengg_hid_diagnostics_<date>_<time>.log
```

If `config.toml` is missing, OpenGG reads the legacy path
`com.steelseries-gg/ssgg/config.toml` once. It does not copy or rewrite the legacy
file; the next save writes the new location.

On Unix, a directory OpenGG creates is `0700` and existing group/other permission bits
are tightened to `0700`. Configuration and profile files are written with `0600`.

## `config.toml`

Every section is optional in the sense that a missing file yields the defaults below.
If you write a file by hand, include the sections you rely on: `poll_rate`, `device` and
the other non-`Option` sections must be present, otherwise TOML parsing fails.

```toml
# Optional profile loaded by the daemon at startup.
default_profile = "desk"

# Debug-level logging in addition to --debug.
debug = false

# Unsafe mode: lift the whitelist (see below). Off unless you turn it on.
unsafe_mode = false

[gamesense]
enabled = true
bind_address = "127.0.0.1"
port = 27301

[poll_rate]
# Applied by the daemon at startup. Requires the same privileges as `opengg pollrate`.
# Omit a key to leave that device alone.
mouse_hz = 1000
keyboard_hz = 1000

[device]
# Pin the HID control collection when auto-detection picks the wrong one.
# `control_path` wins over `control_usage_page`.
# control_path = "\\\\?\\hid#vid_1038&pid_1628..."
# control_usage_page = 0xFFC0

[lighting]
# Another program (OpenRGB, for example) drives the lights. OpenGG then paints nothing
# and the RGB page shows that instead of controls that would not work.
external = false

[stats]
enabled = true
poll_interval_secs = 1     # how often sensors are sampled
screen_interval_secs = 1   # how often the panel picture is refreshed
screen_switch_secs = 5     # how long one statistic stays on the panel
screen_slot = 1            # profile slot the picture is written into
screen_mode = "monitor"    # the OLED page's mode: "off", "monitor" or "image"
screen_event = "auto"      # Monitor's statistic: "auto" or one GameSense event
# screen_image = "…"       # Image's picture: 640 bytes as hex, written by the window
screen_animated = false    # Image shows the animation in oled-animation.bin instead

[remap]
# Only grab this keyboard. Omit to grab every SteelSeries keyboard.
device = "0x1628"

[remap.bindings]
CAPS = "ESC"
"LEFTALT" = ["LEFTCTRL", "LEFTALT", "DELETE"]          # a chord
"F13" = { text = "hello", hold_ms = 8, pause_ms = 8 } # type text
"F14" = { command = ["notify-send", "OpenGG", "hi"] } # run a program
"F15" = { macro = [                                   # recorded macro
  { keys = ["LEFTCTRL", "C"], hold_ms = 20, pause_ms = 40 },
  { keys = ["LEFTCTRL", "V"], hold_ms = 20, pause_ms = 40 },
] }
```

### Sections

| Section | Keys | Defaults |
|---------|------|----------|
| top level | `default_profile`, `debug`, `unsafe_mode` | none / `false` / `false` |
| `gamesense` | `enabled`, `bind_address`, `port` | `true`, `127.0.0.1`, `27301` |
| `poll_rate` | `mouse_hz`, `keyboard_hz` | unset |
| `device` | `control_path`, `control_usage_page` | unset (auto-detect) |
| `lighting` | `external`, `follow_accent` (defaults for a device without a section) | `false`, `false` |
| `devices."<key>"` | `external`, `follow_accent`, `lighting` | from `[lighting]` |
| `stats` | `enabled`, `poll_interval_secs`, `screen_interval_secs`, `screen_switch_secs`, `screen_slot` | `true`, `1`, `1`, `5`, `1` |
| `remap` | `device`, `bindings` | all keyboards, empty |
| `audio` (feature `audio`) | `enabled`, `master_volume`, `channels.*` | `true`, `1.0`, all `1.0` |

The audio section is compiled only with the `audio` feature:

```toml
[audio]
enabled = true
master_volume = 1.0

[audio.channels]
game = 1.0
chat = 1.0
media = 1.0
aux = 1.0
mic = 1.0
```

### `unsafe_mode` — lift the whitelist

OpenGG drives a device beyond its lighting only when it is on the whitelist of devices tested end to end (today the
Apex Pro Gen 3 (2024, `0x1640`)). With `unsafe_mode = true` the devices someone has worked on (a keyboard with a
class of its own, a headset of the Nova table (Nova 4/5/7, Nova Pro, Arctis 7+), a Modern family mouse or a
Rival 600) get the support the project inherited for them from
other developers, none of it tested on hardware by this project, **writes to the
device's own memory included**: a wrong one can leave a device unusable. A device nobody has worked on stays as
it was: a generic keyboard gets its lighting only, a generic headset or an unknown mouse is refused. The window, the daemon and the command line
read the same key; the desktop app sets it with the **Unsafe mode** switch at the foot of its sidebar. The Keybind
page stays the Apex Pro Gen 3's, unsafe mode or not. The OLED page reaches another keyboard with a screen OpenGG
knows (Apex Pro, Apex 7, Apex Pro TKL, Apex 7 TKL, Apex 5, Apex 5 (2024), Apex 7 (2024), the Apex Pro TKL
2022 and 2024 models, wired and wireless) in unsafe mode; OpenGG paints
it only once you pick an OLED mode or picture with that keyboard selected, and gives its screen back when unsafe
mode goes off.

A daemon running on its own reads a change when a device is plugged in or out, or at its next start.

### `[device]` — control endpoint override

hidapi can expose several collections for one keyboard. OpenGG ranks them by usage page
(`0xFFC0` on the Apex platforms) and picks the control endpoint. If that choice is wrong
on your model:

1. Run `opengg devices` and note the HID path.
2. Set `control_path` to that exact string, or `control_usage_page` to the right page.
3. Reconnect and retry.

A pinned path is machine-specific; remove it when you change hardware.

### `[remap]` — bindings

Only used by `opengg remap run` and `opengg remap list` (Linux, `remap` feature). A
binding value can be:

- a key name: `"ESC"`;
- an array of key names, emitted together as a chord;
- `{ text = "…", hold_ms = 8, pause_ms = 8 }`;
- `{ command = ["program", "arg1", "arg2"] }`;
- `{ macro = [ { keys = ["A"], hold_ms = 20, pause_ms = 40 }, … ] }`.

Key names are the Linux input-key names (`KEY_A`, `KEY_ESC`, … with the `KEY_` prefix
omitted). Invalid names are rejected when the configuration is loaded, before any
keyboard is grabbed.

A chord is limited by `input::MAX_COMBO_LEN`. A command is spawned directly, without a
shell. See [Key remapping](key-remapping.md).

### `[devices."<key>"]` — each device's own settings

Each device keeps its settings apart from every other device's. The key is the vendor and product ID, and the
serial number when the device has one: `1038:1640`, or `1038:1642:ABC123` so two keyboards of one model stay
apart. The window writes the section; a device without one takes `[lighting]`.

```toml
[devices."1038:1640"]
external = false        # another program lights this keyboard
follow_accent = false   # this keyboard follows the Windows accent

[devices."1038:1640".lighting]   # what the window last painted on it
effect = "wave"
color = [255, 255, 255]
second = [0, 0, 255]
speed = 0.5
brightness = 80
```

### `[stats]` — System Monitor cadence

- `poll_interval_secs` feeds the GameSense `UPDATE-*-STATS` events.
- `screen_interval_secs` repaints the panel with the current figures.
- `screen_switch_secs` changes which statistic is shown; GG's own monitor holds each for
  five seconds.
- `screen_slot` is the profile slot used for the picture.
- `screen_mode`, `screen_event`, `screen_image` and `screen_animated` hold the last choice of the OLED page; the
  window writes them and OpenGG starts the screen in it. `off` leaves the screen to the keyboard. An animation's
  frames are kept in `oled-animation.bin` beside `config.toml` (640 bytes per frame, one after the other).

The producer needs the GameSense server. With `gamesense.enabled = false` and
`stats.enabled = true`, the daemon logs a warning and writes no screen updates.

## `device_state.json`

Written by the CLI, the daemon and the window. It maps a physical device (vendor,
product, serial, path fallback) to its last known state:

- keyboard: effect and brightness;
- headset: sidetone, microphone volume and related settings.

The daemon restores the saved state when a device reconnects, unless
`lighting.external = true`. Deleting the file resets devices to their defaults on the
next daemon start.

## `profiles/*.json`

Local profiles created by `opengg profile save`. Names
are sanitized before becoming file names. A profile stores a name, optional description,
keyboard settings (effect, brightness, per-key data where present) and headset settings.

These are **not** on-board keyboard profiles. A saved local profile is applied by
OpenGG; an on-board profile lives in the keyboard's flash and is handled by
`opengg onboard` or the Keybind page. See [File formats](../reference/file-formats.md).

## Logs

`--debug-hid` creates `logs/opengg_hid_diagnostics_<date>_<time>.log` and prints a
summary at exit. The contents include raw HID traffic and device paths. Review before
attaching a log to an issue; `opengg bug-report --include-hid-logs` embeds it.

## Feature flags

| Flag | Effect | Platform / dependency |
|------|--------|-----------------------|
| *(default)* | `gui`: the Tauri window and tray | Needs WebKitGTK/GTK dev packages on Linux |
| `audio` | PulseAudio/PipeWire mixer and `opengg audio` | Linux; `libpulse-dev` |
| `sonar` | Sonar HTTP client and `opengg sonar` | Any; adds `reqwest` |
| `remap` | evdev/uinput remapper and `opengg remap` | Linux; `evdev`, `rustix/event`, `uinput` |
| `dev-tools` | Probes and benchmarks in `src/bin/` | Never bundled |

Build with `--no-default-features` for a CLI-only binary. `--all-features` is not
supported on Windows.

## Environment and toolchain

- `RUSTFLAGS=-Ctarget-cpu=x86-64` builds for older x86-64 CPUs; the default is
  `x86-64-v3`.
- `OPENGG_TARGET_CPU` does the same in `packaging/arch/PKGBUILD`.
- There are no OpenGG-specific environment variables for the configuration path.
