# 💻 Command line reference

`opengg` is both the CLI and the desktop application. Without a subcommand, Windows
starts the app (window, tray and daemon); every other platform prints the help.

```text
opengg [GLOBAL OPTIONS] [COMMAND]
```

Global options:

| Option | Effect |
|--------|--------|
| `-d`, `--debug` | Debug-level logging. |
| `--debug-hid` | HID diagnostics to `logs/opengg_hid_diagnostics_<timestamp>.log` and a summary at exit. |
| `-h`, `--help` | Help for the current command. |
| `-V`, `--version` | Version. |

Commands marked **Linux** or **feature** may not exist in your build. See
[feature flags](configuration.md#feature-flags).

## Discovery and status

### `opengg devices`

Prints one row per physical device: name, type, product ID, serial, battery when
available. Multiple HID collections of one keyboard are collapsed into one row.

### `opengg status`

```text
opengg status [--device <all|keyboard|headset>] [--refresh <ms>]
```

Continuously prints connection state. Defaults: `--device all`, `--refresh 1000`.
Stop with Ctrl+C.

### `opengg hid-logs`

```text
opengg hid-logs [--file] [--device <keyboard|headset>]
```

Enables HID logging and shows the filtered stream. `--file` also writes a timestamped
log under the configuration directory. Pair with `--debug-hid` to capture a session for
a bug report.

## RGB lighting

### `opengg rgb color <color>`

Static colour. Accepts `RRGGBB`, `#RRGGBB` or one of `red`, `green`, `blue`, `white`,
`black`, `off`, `cyan`, `magenta`, `yellow`, `orange`, `purple`, `pink`.

```bash
opengg rgb color ff4400
opengg rgb color purple
```

The command targets the first keyboard. The value is saved to `device_state.json` so
the daemon restores it on reconnect.

### `opengg rgb brightness <0-100>`

```bash
opengg rgb brightness 60
```

### `opengg rgb effect <name> [--speed <0.1-5.0>]`

```bash
opengg rgb effect breathing --speed 0.5
opengg rgb effect wave
```

`--speed` defaults to `1.0`. Names accepted by the CLI are `static`, `breathing`,
`spectrum`, `wave`, `off`. The desktop window also offers reverse wave, center wave and
gradient, where the keyboard supports them.

### `opengg rgb off`

Turns every LED off. Equivalent to `rgb color off`.

### `opengg rgb perkey …`

Requires a keyboard with a known key mapping. These commands write one frame; they do
not create a saved effect.

| Command | Purpose |
|---------|---------|
| `set-key <KEY> <COLOR>` | One key, case-insensitive name (`A`, `Enter`, `F1`, …). |
| `set-keys "K:C,K:C"` | Several keys in one frame, e.g. `"W:red,A:green,S:blue,D:yellow"`. |
| `set-region <START_HID> <COUNT> <COLOR>` | A run of HID codes. |
| `clear` | All keys black. |
| `test-matrix <HID_CODE> <COLOR>` | Address a single matrix position. |
| `test-pattern <rainbow\|checkerboard\|wave\|test>` | Fill a diagnostic pattern. |
| `show-mapping` | Print the key map the device family uses. |
| `status` | Report whether per-key is available. |

```bash
opengg rgb perkey set-keys "W:red,A:green,S:blue,D:yellow"
opengg rgb perkey show-mapping
```

`opengg rgb release` `[EXPERIMENTAL]` (Apex Pro TKL 2023 `0x1628`, unsafe mode) sends `00 41`: the keyboard leaves
direct lighting and shows its own profile's lighting again.

## Actuation

```text
opengg actuation set <mm>
opengg actuation set-value <1-40>
opengg actuation set-key <KEY=mm>...
opengg actuation clear-second | release-mode | rapid-trigger | rapid-tap | rapid-tap-pairs
```

`set` takes millimetres (`0.1`–`4.0`); `set-value` takes tenths of a millimetre.
Both apply to all keys. `set-key` sets single keys on top of the values opengg last sent. The other subcommands
(second layer, release mode, rapid-trigger sensitivity, rapid tap) need unsafe mode and `--yes`; see
`opengg actuation --help`.

```bash
opengg actuation set 1.2
opengg actuation set-value 25    # 2.5 mm
```

> [!WARNING]
> `[EXPERIMENTAL]` On the wired Apex Pro TKL 2023 (`0x1628`) this sends GG's live actuation frame (`00 38 61`,
> from GG's device specification), tested upstream and not here; the `0x1628` is off the whitelist, so it needs
> unsafe mode. Whether a setting survives a power cycle is unknown. Every other keyboard refuses it: GG sets
> actuation live on no other model. On the Apex Pro Gen 3 (`0x1640`), set the actuation point in the desktop
> window's Keybind page, which writes it the way GG does.

## Headsets `[EXPERIMENTAL]`

The headsets of the Nova table: Arctis Nova 4, Nova 5 / Nova 3 Wireless, Nova 7, Nova Pro, Arctis 7+. None is on
the whitelist, so every command needs unsafe mode.

| Command | Range | Notes |
|---------|-------|-------|
| `headset status` | — | Battery, connection, charging and ChatMix. |
| `headset sidetone <0-100>` | 0–100 | Mapped onto the model's own steps (4 on a Nova 7, 11 on a Nova 5). |
| `headset auto-off <minutes>` | 0–255 | `0` disables the timeout. |
| `headset mic-volume <0-100>` | 0–100 | Mapped onto the model's own steps (8 on a Nova 7, 16 on a Nova 5, 10 on a Nova Pro, 7 on an Arctis 7+). |

Untested here; upstream tested the Nova 7 Gen 2 `0x227E`. See
[Headsets and mice](headsets-and-mice.md).

## Mice `[EXPERIMENTAL]`

Modern family (Aerox, Prime Mini/Wireless, Rival 3 Gen 2, Rival 5) and the Rival 600. None is on the whitelist,
so every command needs unsafe mode.

| Command | Purpose |
|---------|---------|
| `mouse status` | Battery level of a wireless model. |
| `mouse dpi <dpi>... [--active n] [--preset n] [--yes]` | DPI; range and step depend on the model (for example 100–18000 in steps of 100). Up to 5 values set DPI stages (Rival 3 Gen 2); `--preset` picks a Rival 600 preset. `--yes` is needed on a mouse that keeps a DPI change with no save (Rival 3 Gen 2). |
| `mouse poll-rate <125\|250\|500\|1000>` | Polling rate of the mouse itself, not the OS. |
| `mouse color <color> [--zone n]` | Every LED zone, or one, to one colour. |
| `mouse info [--poll-rate]` | Model, firmware and the polling rate read back (wired Modern models only). |
| `mouse save --yes` | Rival 600 only: write the running settings to the mouse's memory (**persistent**). |

Untested here; upstream tested the wired Rival 3 Gen 2 `0x1870` and the Rival 600 `0x1724`.

## Profiles

Profiles are JSON files under `profiles/` in the configuration directory.

```text
opengg profile list
opengg profile load <name>
opengg profile save <name>
opengg profile delete <name>
```

`save` captures the current keyboard and headset settings. `load` applies a stored
profile to connected devices.

## On-board profiles

The full workflow, evidence and safety gates are in
[On-board profiles](onboard-profiles.md). Summary:

```text
opengg onboard read    [--profile <n>] [--device <pid>] [--out <json>] [--bin <file>]
                       [--report <json>] [--hex] [--verify]
opengg onboard decode  <file> [--out <json>] [--hex] [--hex-from <n>] [--hex-len <n>]
opengg onboard encode  <file> [--out <bin>] [--check <bin>] [--hex] [--hex-from <n>]
                       [--hex-len <n>]
opengg onboard backup  --out <dir> [--device <pid>] [--pulls <n>] [--verify]
opengg onboard write   [<json>] [--bin <file>] --profile <n> [--device <pid>]
                       [--dry-run] [--yes]
opengg onboard load    --profile <n> [--device <pid>]
opengg onboard gen3-read [--slot <0-4>] [--bin <file>] [--dry-run]
```

- `read` and `backup` are read-only.
- `decode` and `encode` are file-only and never open a device.
- `write` sends frames only with `--yes`; `--dry-run` prints the plan without a device.
- `load` makes the keyboard run the chosen slot. It changes what the keyboard is using
  now.
- `gen3-read` `[EXPERIMENTAL]` reads one slot of the Apex Pro TKL 2023 (`0x1628`) with GG's `00 83 01` (read-only,
  tested upstream, not here, unsafe mode).
- `canary` `[EXPERIMENTAL]` writes a non-active slot of the Apex Pro 2024 from two identical reads and verifies it;
  see `opengg onboard canary --help`.

## Apex Pro TKL 2023 (`0x1628`) extras `[EXPERIMENTAL]`

From GG's device specification, tested upstream and not here. The `0x1628` is off the whitelist, so all of these
need unsafe mode.

```text
opengg oled show <file> | test-pattern | reset     # 128x40 PBM (P4) or raw 640 bytes
opengg device info                                 # firmware, layout, region (read-only)
opengg device macros                               # 9600 bytes of macro data to a file (read-only)
opengg device meta-key <key> --yes                 # assign the SteelSeries key
opengg device region <id> --yes                    # **persistent**: writes flash
```

## System monitor and daemon

### `opengg stats`

```text
opengg stats [--json] [--watch] [--interval <seconds>]
```

Prints CPU, memory, GPU and temperature. `--watch` refreshes until interrupted;
`--interval` defaults to `2` seconds.

### `opengg screen`

```text
opengg screen preview [--png <file>] [--event <cpu|gpu|ram|temp>]
opengg screen pattern [--device <pid>]
opengg screen pattern-filled [--device <pid>]
opengg screen show [--event <cpu|gpu|ram|temp>] [--device <pid>]
```

- `preview` renders to the terminal and optionally to a PNG. It does not touch hardware.
- `pattern` and `pattern-filled` draw test images on a keyboard's 128×40 panel.
- `show` draws one live statistic on the panel.

`screen raw --bytes <hex,comma,separated>` is a hidden development command.

### `opengg daemon`

```text
opengg daemon [--hidden]
```

Runs the long-lived process: hot-plug handling, lighting animation, device state
restore, the OLED screen writer, saved polling rates and the GameSense server. On
Windows a per-login mutex normally prevents a second instance; Linux has no such lock.

`--hidden` hides the console window. The Windows autostart entry passes it.

### `opengg autostart`

```text
opengg autostart enable
opengg autostart disable
opengg autostart status
```

On Windows: writes or removes a per-user `Run` registry entry that starts
`opengg daemon --hidden` at login. On Linux (builds with the window): writes or removes
`~/.config/autostart/opengg.desktop`, which starts `opengg gui --tray`, the window in the
tray; the daemon there is the systemd user unit, which the window enables. `enable`
records the path of the executable that ran the command; re-run it after moving the
binary. Other hosts report that there is nothing to do.

### `opengg server`

```text
opengg server [--port <27301>]
```

Runs only the GameSense HTTP server, without the daemon's device handling.

## Polling rate (operating system)

```text
opengg pollrate mouse <rate> [--persistent]
opengg pollrate keyboard <rate> [--persistent]
opengg pollrate status
```

Allowed rates: 125, 250, 500, 1000, 2000, 4000. Changing the kernel parameter requires
elevation (`sudo` on Linux, an elevated prompt on Windows). Rates above 1000 Hz cannot
be set through the Linux kernel parameter.

`--persistent` stores the value in `config.toml`; the daemon applies it at startup.
`mouse poll-rate` is different: it changes the mouse's own setting over HID.

## Remapping **Linux**, feature `remap` `[EXPERIMENTAL]`

```text
opengg remap run
opengg remap list
```

`run` grabs the keyboard and applies `[remap.bindings]` from `config.toml` until
Ctrl+C or the escape chord: hold **both Ctrl and both Shift keys for two seconds**.
`list` validates and prints the configured bindings without grabbing anything.

The feature needs the `remap` Cargo feature, `uinput` loaded and permission to read
`/dev/input/event*`. See [Key remapping](key-remapping.md).

## Audio mixer **Linux**, feature `audio`

```text
opengg audio status
opengg audio volume <channel> <0-100>
opengg audio mute <channel> [--state <true|false>]
opengg audio chat-mix <balance>
```

Channels: `master`, `game`, `chat`, `media`, `aux`, `mic`. `chat-mix` takes `-100`
(all game) through `100` (all chat); `0` is balanced. Omitting `--state` toggles mute.

## Sonar, feature `sonar`

```text
opengg sonar status
opengg sonar discover
opengg sonar devices
opengg sonar mode
opengg sonar volume <channel> <0-100>
opengg sonar chat-mix
opengg sonar streamer monitoring <channel> <0-100>
opengg sonar streamer streaming <channel> <0-100>
opengg sonar configs
```

`sonar discover` prints the local Sonar API port. The other commands talk to that API;
they do not touch the keyboard.

## Diagnostics and benchmarks

| Command | Purpose |
|---------|---------|
| `opengg validate [--benchmark] [--timeout <s>] [--output <file>] [--json]` | Runs validation checks against connected devices. Default timeout 30 s. |
| `opengg test-device <name-or-path> [--benchmark] [--verbose]` | Automated responsiveness test for one device. |
| `opengg bug-report [--output <file>] [--include-hid-logs] [--include-performance]` | Writes a JSON report (default `opengg_bug_report.json`). Performance metrics are not collected yet; the flag adds a warning. |
| `opengg performance stats [--monitor <s>] [--output <file>] [--json]` | RGB performance counters. |
| `opengg performance enable` / `disable` / `cleanup` | Toggle or clear the optimization caches. |
| `opengg performance benchmark [--duration <s>] [--output <file>]` | Benchmark, default 10 s. |
| `opengg verify-performance [--duration <s>] [--effect <name>] [--output <file>]` | Measure an animated effect over time; defaults 30 s and `breathing`. |

The bug report includes system information and, on request, HID logs. Review it before
sharing: it can contain device serial numbers and paths.

Hidden developer commands `fuzz` and `screen raw` exist in every build but are not part
of the supported interface. They can send arbitrary frames to hardware.

## Exit and errors

Errors print to stderr and the process exits non-zero. A command that finds no matching
device fails before sending anything. `--debug` adds context to a failure; `--debug-hid`
records the frames.

No command requests elevation except `pollrate` (kernel parameter) and the Windows CPU
sensor helper started from the desktop app.
