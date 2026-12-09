# 🧯 Troubleshooting

Start with:

```bash
opengg --version
opengg devices
opengg --debug <the command that failed>
```

## No device is listed

| Check | Fix |
|-------|-----|
| Official SteelSeries GG is running | Exit it. Its engine continuously rewrites devices and can hold interfaces. |
| Linux udev rule | Install `assets/70-steelseries.rules`, reload udev, reconnect the device. The `.deb` does this for you. |
| AppImage without rules | The AppImage cannot install the rule; copy it by hand. |
| Permissions | The user needs access to the hidraw node. The rule sets group `input`, mode `0660`; add the user to `input` and log out/in. |
| USB hub or dock | Try a direct port. A hub that drops power can hide the device intermittently. |
| Wrong product ID | `opengg devices` prints the PID. A model not in the [supported table](../reference/supported-devices.md) is detection-only. |

On Windows, `opengg devices` collapses several HID collections into one row. A device
that appears in Device Manager but not in `opengg devices` is either not a SteelSeries
VID/PID or its interface is claimed exclusively by another program.

## "Permission denied" on Linux

```bash
ls -l /dev/hidraw*
```

The nodes should belong to group `input` with mode `0660`. If not, the udev rule did not
match: check the product ID in `70-steelseries.rules`, then:

```bash
sudo udevadm control --reload-rules
sudo udevadm trigger
```

Reconnect the device. A daemon started outside a desktop session may additionally need
`input` group membership; log out and back in after `usermod -aG input`.

For `remap`, `/dev/uinput` and `/dev/input/event*` are separate permissions. See
[Key remapping](key-remapping.md).

## Lighting changes are overwritten

The official GG engine rewrites the keyboard about 19 times a second. Exit GG, or let
one program own the lights:

```toml
[lighting]
external = true
```

An animated effect set by a one-shot command does not keep running without the daemon.
Start `opengg daemon` for breathing, spectrum and wave animation.

If the keyboard accepts a static colour but ignores per-key frames, per-key support for
that model is `[EXPERIMENTAL]` or absent. `opengg rgb perkey status` and
`opengg rgb perkey show-mapping` report what the selected class implements.

## The OLED panel does not update

Check, in order:

1. The **daemon** is running (`opengg daemon`). The window only draws a preview.
2. `gamesense.enabled = true`. The statistics producer needs the server.
3. `stats.enabled = true`.
4. The panel is the model's supported path. `opengg screen pattern` should draw a test
   image; if that works, the transport is fine and the issue is the data path.
5. `screen_interval_secs` and `screen_switch_secs` are not absurdly large.

`opengg screen preview` never touches hardware; use it to separate a rendering bug from a
device bug.

## Backup or profile operations are refused

| Message | Meaning |
|---------|---------|
| "the selected keyboard answers no on-board profile codec" | The model does not implement the protocol (for example Apex Pro TKL 2023 `0x1628`, which reads its profile with `opengg onboard gen3-read` instead). |
| "more than one keyboard answers…" | Pass `--device <PID>`; two keyboards of the same model stay ambiguous. |
| "backup is restricted to Apex Pro 2024 (0x1640)" | The CLI backup path is intentionally limited to that model. |
| "pass --yes to send it" | A write requires explicit authorisation. |
| "refusing to write Apex Pro profile schema…: on-board profile writes are disabled…" | `opengg onboard write` never writes a whole Apex Pro profile. On `0x1640`, change keys and actuation in the desktop window's Keybind page. |
| "the two reads of slot … differ" | The keyboard returned inconsistent data; the operation was refused. Retry, and do not force it. |

Do not look for a flag that bypasses these gates. They are the current safety policy.
See [On-board profiles](onboard-profiles.md).

## Keybind page says the keyboard is not supported

The key-bind editor is limited to the **Apex Pro Gen 3 (2024), PID `0x1640`**. Other
models are rejected on purpose, before a write is attempted.

## Windows: installers and the window

- **SmartScreen or "unknown publisher"** — the packages are unsigned. Build locally or
  sign them before distribution.
- **MSI needs administrator rights** — by design; the NSIS installer is per-user.
- **WebView2** — the installer embeds the bootstrapper. Internet is needed only if
  WebView2 is missing, which is unusual on Windows 10/11.
- **Closing the window does not quit** — the app stays in the tray. Quit from the tray
  menu.
- **Two daemons** — on Windows the second normally exits after finding the first. Linux
  does not enforce this single-instance limit.

## Windows: CPU temperature and PawnIO

- **"PawnIO setup required"** — install the official signed PawnIO 2.0+ from
  [pawnio.eu](https://pawnio.eu/). OpenGG does not install it.
- **UAC prompt** — only the sensor helper is elevated. Denying it leaves CPU temperature
  unavailable; everything else still works.
- **Antivirus blocks the helper** — OpenGG does not disable security settings or add
  exclusions. Allow the helper in your security product or leave CPU temperature off.
- **Already elevated** — the helper starts without a second prompt.

## Audio or Sonar commands are missing

`opengg audio` exists only with the `audio` feature (Linux) and `opengg sonar` only with
the `sonar` feature. Rebuild with the feature, or use the prebuilt binary if it includes
it. On Windows, `--features audio` does not link; test audio on Linux.

## Remapping does not start

- The binary was built without `--features remap`.
- `uinput` is not loaded (`sudo modprobe uinput`).
- The user cannot read the evdev node or write `/dev/uinput`.
- The keyboard does not match `[remap].device`.

If keys are stuck, press the escape chord: **both Ctrl and both Shift for two seconds**.
Running `opengg remap list` catches invalid key names without grabbing anything.

## Autostart runs nothing

```bash
opengg autostart status
```

The entry stores the absolute path of the executable that ran `enable`. After moving or
updating the binary, run `opengg autostart enable` again. `disable` removes the entry.

On Linux, autostart is the systemd user unit:

```bash
systemctl --user status opengg.service
systemctl --user enable --now opengg.service
```

## Build failures

| Symptom | Cause |
|---------|-------|
| `LNK1181: cannot open input file ':libpulse-0.dll.lib'` | `--features audio` on Windows. Build audio on Linux. |
| `libwebkit2gtk` / `gtk` not found | Install the Linux desktop development packages from [Getting started](../getting-started.md). |
| Illegal instruction at runtime | The build targets x86-64-v3. Rebuild with `RUSTFLAGS=-Ctarget-cpu=x86-64`. |
| Rust version too old | The MSRV is in `Cargo.toml`; update with `rustup update`. |
| `dev-tools` binaries missing | They are opt-in: add `--features dev-tools`. |

## Reporting a bug

Collect `opengg --version`, the host OS, `opengg devices`, the failing command and its
stderr. Add a reviewed `opengg bug-report` JSON. Include a HID log only when asked:
`opengg --debug-hid hid-logs --file`.

Then see [Diagnostics](diagnostics.md) and
[Protocol status](../reference/protocol-status.md) for what counts as evidence.
