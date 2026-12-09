# 🌈 Lighting

OpenGG writes lighting over HID. It targets the **first keyboard** that `opengg devices`
reports and never guesses among several boards: disconnect the extra ones or use the
desktop app's single-keyboard model.

## One-shot commands

```bash
opengg rgb color ff4400
opengg rgb brightness 60
opengg rgb effect breathing --speed 0.5
opengg rgb off
opengg rgb release   # [EXPERIMENTAL] Apex Pro TKL 2023 only, unsafe mode: back to the keyboard's own lighting
```

Colours are `RRGGBB`, `#RRGGBB`, or a name:

`red`, `green`, `blue`, `white`, `black`, `off`, `cyan`, `magenta`, `yellow`, `orange`,
`purple`, `pink`.

The one-shot commands persist the effect and brightness in `device_state.json`. The
daemon applies the saved values when the keyboard reconnects; a plain `opengg rgb …`
without a daemon still leaves the keyboard in the new state until something else writes
to it.

## Effects

| Effect | Notes |
|--------|-------|
| `static` | One colour for every zone. |
| `breathing` | Animated brightness. |
| `spectrum` | Animated hue. |
| `wave` | Wave across the zones. |
| `off` | Black, same as `rgb off`. |

`--speed` runs from `0.1` to `5.0`; the default is `1.0`. The desktop app additionally
offers **reverse wave** and **center wave** where the keyboard has more than one zone,
and **gradient** where per-key control exists. Unsupported combinations are disabled in
the UI instead of silently doing nothing.

The effect is rendered by the daemon's animation loop and sent as frames. Without the
daemon, only a static colour and the immediate commands are effective; an animated
effect set by a one-shot command does not keep running in the background.

## Brightness

`0`–`100` percent. Brightness is a separate setting from colour: turning brightness to
zero does not change the stored effect.

## Per-key frames

```text
opengg rgb perkey set-key <KEY> <COLOR>
opengg rgb perkey set-keys "K:C,K:C"
opengg rgb perkey set-region <START_HID> <COUNT> <COLOR>
opengg rgb perkey clear
opengg rgb perkey test-matrix <HID_CODE> <COLOR>
opengg rgb perkey test-pattern <rainbow|checkerboard|wave|test>
opengg rgb perkey show-mapping
opengg rgb perkey status
```

Key names are case-insensitive (`A`, `Enter`, `Space`, `F1`, …). `set-region` and
`test-matrix` address HID usage codes directly and are intended for bring-up, not daily
use. `show-mapping` prints the table the model uses, which is the authoritative answer
for which names exist.

Per-key support is model-specific and `[EXPERIMENTAL]` outside the validated boards.
A frame paints only the keys it names; keys outside the layout keep the last value
OpenGG sent, which may not match what the keyboard was showing before.

## Zones

The number of independently controllable zones comes from the product ID:

| Model | Zones |
|-------|-------|
| Apex 3 (`0x161A`) | 10 |
| Apex 3 TKL (`0x1622`) | 8 |
| Apex Pro TKL 2023 and its wireless variants (`0x1628`, `0x1630`, `0x1632`) | 9 |
| Apex Pro, Apex 7, Apex Pro TKL, Apex 5, Apex 7 TKL, Apex 150 | 1 (safe default, unverified) |
| Everything else | 1 |

A one-zone keyboard cannot show a gradient across keys; the app says so.

## External lighting control

When another program owns the lights — OpenRGB is the common case — set:

```toml
[lighting]
external = true
```

or enable **External lighting control** on the RGB page. OpenGG then:

- does not paint lighting on reconnect or when the daemon starts;
- hides the RGB controls, rather than offering changes that would be overwritten;
- still serves profiles and the OLED screen.

Two programs writing the same LEDs produce flicker and unpredictable colours. Only one
should be active.

## Follow the system accent

Open the colour picker from the keyboard preview, choose the **Windows accent**
(on Linux, **System accent**) colour and select **Apply colours** to follow the
system's accent colour on the entire keyboard. On Linux the accent comes from the
desktop portal (GNOME 47 and later, KDE), or else from the colour the GTK theme is
named after (`Yaru-blue`, `Fluent-grey-Dark`), as on GNOME 46. Brightness remains adjustable. OpenGG checks
for colour changes every two seconds, including while hidden in the system tray.
The preference is saved as `lighting.follow_accent` in `config.toml`.

This is colour synchronisation, **not** Windows Dynamic Lighting / LampArray:
Windows lighting effects and its brightness settings are not imported. No extra
driver is required. Keep the desktop app running; the standalone daemon does not
track accent changes. If Windows cannot supply a colour, the last colour is retained.

Accent sync and external lighting control are mutually exclusive. Choose a normal
colour in the picker and apply it to stop following Windows and resume selecting
effects or editing individual keys.

## SteelSeries GG conflict

The official GG engine rewrites the keyboard roughly 19 times a second. A one-shot colour
sent while it is running is replaced within a frame or two. Exit GG before using OpenGG
for lighting. On Windows, OpenGG detects the engine and prints a warning; it does not
terminate the process for you.

## Where the state lives

- `device_state.json` — last effect and brightness per physical device.
- `config.toml` — `lighting.external`, `lighting.follow_accent`, plus any polling-rate settings.
- `profiles/*.json` — local profiles applied by `opengg profile load`, not automatically
  on reconnect.

Deleting `device_state.json` clears the restore values; it does not reset the keyboard
itself. The next command writes new state.
