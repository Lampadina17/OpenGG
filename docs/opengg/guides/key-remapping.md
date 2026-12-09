# ⌨️ Key remapping (Linux)

> [!WARNING]
> `[EXPERIMENTAL]` and **never run on hardware**. The feature compiles and its core is
> unit-tested, but grabbing a real keyboard has not been validated in this repository.
> A bug can leave keys stuck until the process exits; the escape chord is the way out.

The remapper is Linux-only, behind the non-default `remap` Cargo feature. It grabs the
keyboard's evdev device and emits through `uinput`, so the rest of the desktop sees
ordinary key events.

## Build and permissions

```bash
bash scripts/build.sh --release --features remap
```

Requirements:

1. `uinput` loaded at boot:

   ```bash
   sudo cp assets/opengg-uinput.conf /etc/modules-load.d/
   ```

   Or load it for the current session with `sudo modprobe uinput`.

2. Read access to `/dev/input/event*` for the keyboard. Membership in the `input` group
   is the usual way; log out and back in after changing groups.

3. Write access to `/dev/uinput`, for the `input` group:

   ```bash
   sudo cp assets/70-steelseries-uinput.rules /etc/udev/rules.d/
   sudo udevadm control --reload && sudo udevadm trigger
   ```

   It is a separate file, and no package installs it: it lets every member of the
   `input` group inject keystrokes, so it belongs only on a machine that runs the remapper.

The hidraw udev rules in `assets/70-steelseries.rules` are for lighting and profiles;
they are not sufficient for evdev access.

## Commands

```text
opengg remap list
opengg remap run
```

`list` parses `[remap]` from `config.toml`, validates every key name and prints the
bindings. It does not grab the keyboard. Run it first: a typo is a configuration error,
not a silent no-op.

`run` grabs the matching keyboard and applies the bindings until:

- Ctrl+C;
- SIGTERM;
- the **escape chord**: hold **left Ctrl + right Ctrl + left Shift + right Shift for two
  seconds**.

The escape chord is checked on the physical keys, before the bindings are applied, so a
binding on one of those keys cannot hide it.

## Configuration

```toml
[remap]
device = "0x1628"          # optional: only grab this keyboard

[remap.bindings]
CAPS = "ESC"
"LEFTALT" = ["LEFTCTRL", "LEFTALT", "DELETE"]
"F13" = { text = "hello", hold_ms = 8, pause_ms = 8 }
"F14" = { command = ["notify-send", "OpenGG", "ready"] }
"F15" = { macro = [
  { keys = ["LEFTCTRL", "C"], hold_ms = 20, pause_ms = 40 },
  { keys = ["LEFTCTRL", "V"], hold_ms = 20, pause_ms = 40 },
] }
```

| Value | Behaviour |
|-------|-----------|
| `"ESC"` | Emit another key. |
| `["LEFTCTRL", "C"]` | Emit a chord. The length is capped by `input::MAX_COMBO_LEN`. |
| `{ text = "…", hold_ms, pause_ms }` | Type text, one character at a time. |
| `{ command = ["program", "arg"] }` | Spawn a program directly; no shell, no quoting. |
| `{ macro = [ { keys = [...], hold_ms, pause_ms }, … ] }` | Replay a recorded sequence. |

Key names are Linux input names without the `KEY_` prefix (`ESC`, `A`, `LEFTCTRL`,
`F13`, …). `opengg remap list` is the authoritative check for a name.

`device` accepts an integer or a hex string. Without it, every SteelSeries keyboard that
matches is grabbed. With several keyboards connected, pinning the PID avoids grabbing
the wrong one.

## Limitations

- Wayland compositors may intercept or re-route input; evdev grabbing behaves differently
  from X11.
- The remapper cannot reach keys the kernel does not expose, and it does not implement
  GG's Windows-only engine actions beyond text, commands and macros.
- Profiles and on-board bindings are separate. This feature changes what the **host**
  receives; the Keybind page changes what the **keyboard** stores.
- The feature is independent of `audio`, `sonar` and `gui`.

See [Configuration](configuration.md#remap-bindings) for the binding schema.
