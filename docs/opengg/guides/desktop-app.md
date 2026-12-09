# 🖥️ Desktop app

The window is built with Tauri 2 and is included by the default `gui` feature. It is a
single frameless window with a custom title bar: minimise, maximise/restore, close and a
theme switch. On Windows the system's acrylic material shows through; on Linux the
compositor decides how the translucent background looks.

## Starting it

| Command | What starts |
|---------|-------------|
| `opengg` on Windows | The app: window, tray icon and the daemon behind them. |
| `opengg` elsewhere | Prints the help. |
| `opengg gui` | The window. On Linux it enables and starts the `opengg.service` user unit and drives the keyboard through it; with no unit installed it runs the daemon in its own process. Elsewhere, the window alone. |
| `opengg gui --tray` | The same, hidden: only the tray icon. The Linux login entry (`opengg autostart enable`) starts this. |
| `opengg daemon` | The daemon alone, with no window. |

Closing the Windows window does **not** stop the daemon or the tray icon. Quit from the
tray menu. If the daemon is already running (for example from autostart), opening the
window attaches to the existing device control instead of starting a second one.

On Linux, closing the window hides it in the tray too (the tray needs an AppIndicator
host: Ubuntu has one; plain GNOME needs the AppIndicator extension). There is one
window per session: a second `opengg gui`, from the applications menu for instance,
brings the open one forward and exits.

The window needs a keyboard for most pages. Without one it still opens and reports
"no keyboard".

## Devices page

The window opens on **Devices**: one card for each connected SteelSeries device, with its name, its type and
how far OpenGG drives it:

| Card | Meaning | Click |
|------|---------|-------|
| **Full support** | On the whitelist of devices tested end to end (the Apex Pro Gen 3 (2024)) | Opens it with every page |
| **Unsafe: untested** | A device off the whitelist that someone has worked on, with **Unsafe mode** on | A keyboard opens; OLED opens on a keyboard with a known screen, Keybind stays greyed out |
| **Lighting only** | Another keyboard | Opens it; Keybind and OLED are greyed out |
| **Not supported** | A headset, a mouse or an unknown device | Greyed out: OpenGG leaves it alone |

The Devices page hides the whole navigation bar (the sidebar): RGB, Keybind and OLED belong to the device
picked on it, and the bar comes back when a card is opened. Each device
keeps its own settings, apart from every other device's: its effect, colours, speed and brightness, External
lighting control, Follow Windows accent, the config the Keybind page shows and the OLED image. Picking a
keyboard brings back what it held (`[devices]` in `config.toml`).

**Unsafe mode**, the switch at the foot of the sidebar above the device chip, lifts the whitelist for the devices
someone has worked on: they get the support OpenGG inherited for them, untested on hardware, writes to their memory
included. A device nobody has worked on stays as it was. Turning it on asks
first; turning it off does not. It is saved as `unsafe_mode` in `config.toml`, so the daemon and the command line
follow it, and the open keyboard is opened again at once. Keybind stays the Apex Pro Gen 3's: it is written for that
keyboard and would send its bytes to another. OLED opens on another keyboard with a screen OpenGG knows; it paints
that keyboard only once you pick a mode or picture for it, and gives the screen back when unsafe mode goes off. The sidebar is hidden on the Devices page, so the
switch is reached from a keyboard's page.

The keyboard card that is open is highlighted. The OpenGG logo at the top of the sidebar, or the device chip
at its bottom, brings the Devices page back. The mouse's back button (or Alt+Left) goes up one level: it closes an open popup,
otherwise it goes from a page of the device to the Devices page. A model with a picture in `src-tauri/frontend/devices/` (the Apex Pro Gen 3 and the Apex Pro
TKL Gen 3) shows it; any other is drawn by type.

The page shows only the devices that are connected. It looks again every three seconds, and at once with
**Refresh**: a device plugged in gets its card, one unplugged loses it. When the keyboard that is open is unplugged,
the window lets go of it, closes its popups and comes back to the Devices page with a note in the status line;
plugged in again, its card opens it anew. Behind the window the daemon does the same: a device unplugged is closed, and one plugged in
(again) is opened anew with its saved lighting, and the OLED picks it up within a few seconds.

## RGB page

It drives the keyboard picked on the Devices page (the first connected one until another is picked).

- **External lighting control** — when enabled, OpenGG stops painting the lights and
  records `lighting.external = true` in `config.toml`. Use it when OpenRGB or another
  program owns the lighting. The page hides the controls that would otherwise fight it.
- **Effect** — static, breathing, spectrum, wave, reverse wave, center wave, gradient and
  off. Unsupported effects are disabled with a note, for example per-key gradients on a
  single-zone keyboard.
- **Speed** — animation speed, shown in Hz. Only visible for animated effects.
- **Brightness** — 0–100 %.
- **Preview** — the keyboard's zones. Clicking the preview opens the lighting editor.

The lighting editor paints one zone, or a whole per-key layout where the model supports
it. Pick a colour from the palette or type `#RRGGBB`, select keys, then choose **Apply
colours**. Nothing is sent until Apply. On the Apex Pro Gen 3 (2024) the per-key colours are
tested; they are sent as a live frame (`0x3A`, GG's own) and are not saved in an on-board config. Keys
outside the layout keep the last frame OpenGG sent, which may no longer match the
keyboard's own colours.

Effect and brightness changes are stored in `device_state.json` and restored by the
daemon when the keyboard reconnects.

## Keybind page

> [!IMPORTANT]
> The Keybind page works with the **Apex Pro Gen 3 (2024), PID `0x1640`, firmware 4.16.8** only. OpenGG works
> from a whitelist of devices tested end to end, and this keyboard is the only one on it. With any other
> keyboard the **Keybind** tab is greyed out, the **OLED** tab too unless unsafe mode is on, and a banner says
> that only the lighting is driven.
> Supporting another model means capturing GG, comparing byte by byte and testing every feature on the
> keyboard; an AI coding assistant (Claude is recommended) can do much of that work with you.

The page shows the five on-board configs of the keyboard and what their keys do, and writes them. Picking a
config also switches the keyboard to it, as the keyboard's own config key does.

### Tabs

| Tab | What a key shows | What can be changed |
|-----|------------------|---------------------|
| Key bindings | What it sends | A plain key to any normal key. **Reset to default** makes every key send itself again. |
| Meta bindings | What it sends with META held | A normal key, a media key or nothing. GG's own META actions (brightness, profile, …) are left alone. |
| Actuation | Its actuation point (highlighted when not at 1.8 mm) | The point, 0.1–4.0 mm in GG's 40 steps. **Reset key** and **Reset to default** go back to 1.8 mm; **Apply to all keys** sets the keys of the layout. LWin is left alone: GG never stores its point. |
| Dual actuation | Its second action and second point | See below. |
| Rapid Trigger | `RT` on the keys that have it | Pick a key, then turn Rapid Trigger on or off with the switch in the Key panel. **Turn on/off for all keys** uses GG's own set (LWin included); **Reset to default** turns it off everywhere. The panel shows the sensitivity (0.1–4.0 mm), not yet changeable. |

**Dual actuation** is guided. Pick what the key also sends when pressed deeper (a key, a media key or nothing).
The slider then sets where: the second point, 0.1–4.0 mm. A warning shows when the second point is not
deeper than the first. **Remove** clears both. A second point without an action sits under **Second point without
an action**, with **Off** and **Apply to all keys**.


### Writing

Changes collect in the **Changes** panel; nothing reaches the keyboard until **Write**. A confirmation lists the
changes. Then the program:

1. refuses the write if the config changed since it was read;
2. switches the keyboard to another valid config, so the one being written is never the one running;
3. writes, reads the config back and compares it;
4. switches back once the read-back matches.

Only the bytes a GG capture verified may change; anything else is refused before a byte is sent. A record of each
write (the image read, the image sent, the read-backs) is kept under `%LOCALAPPDATA%\OpenGG\canary`.

### Layout

The page asks the keyboard for its layout, the one GG's **Keyboard Layout** setting stored. ANSI is drawn, and
"every key" means the keys of that layout. If the keyboard reports ISO or JIS, the page says so: set GG's
Keyboard Layout to match the keyboard.

## OLED page

The 128×40 panel has three modes: Off, Monitor and Image. OpenGG starts in the one last picked, with the statistic
Monitor showed and the picture Image showed (`screen_mode`, `screen_event` and `screen_image` under `[stats]` in
`config.toml`). Closing the window gives the screen back to the keyboard, as Off does, without changing that choice.

### Monitor

Renders the live System Monitor screens: CPU, GPU, RAM, temperature, or auto-cycling.
The preview is drawn locally; the keyboard shows the picture when the **daemon** feeds
it. Without the daemon the page reports that the live screen has not started.

**CPU temperatures on Windows** need the optional elevated sensor helper:

- The helper uses LibreHardwareMonitor 0.9.6 with **PawnIO 2.0 or newer**, installed
  separately from [pawnio.eu](https://pawnio.eu/). OpenGG does not bundle or run the
  installer.
- **Enable CPU sensors** first checks that PawnIO is installed, then asks for UAC
  approval for the helper only. Missing or outdated drivers produce an in-app dialog;
  **OK** opens the official PawnIO website.
- Windows or antivirus may block the helper. OpenGG does not disable security settings
  or add exclusions.
- If OpenGG is already elevated, the helper starts without a second prompt.
- **Start CPU sensors automatically** (under the preview) makes the prompt a one-time thing. Windows asks once; OpenGG then copies the
  helper to `C:\Program Files\OpenGG\cpu-sensors\` and registers the Task Scheduler task `\OpenGG\CPU sensors`:
  your own account with its highest rights, no trigger, no time limit, also on battery. Whenever the helper is not
  running, OpenGG (window or daemon) starts it through the task, without a prompt, so with `opengg autostart enable`
  the temperature is there from sign-in. The helper still stops 30 seconds after OpenGG leaves. The copy lives
  under Program Files because a task with the highest rights runs whatever file it names: in a folder of yours any
  program could replace it. Turning the switch off (one prompt) deletes the task and the copy. After an update the
  switch says the task is outdated: turn it on again. It needs an administrator account: the account that approves
  the prompt must be the one signed in.

### Image

A bitmap editor for the screen:

- drag with the left button to draw, right-drag to erase;
- **Load image** imports PNG, JPEG, WebP, BMP or GIF and converts it to 1-bit. An animated GIF plays as an
  animation, as in GG: every frame (up to 600), one every 100 ms whatever the GIF's own delays, then from the first
  again. The editor plays it too; **Invert** inverts every frame, **Clear** and **Reset** go back to a still picture
  you can draw on;
- **Clear**, **Invert**, **Reset** (restores the SteelSeries logo);
- colours count by how they stand out from the image's background (read from its edge): on a dark one by their
  brightest channel, on a light one by their darkest, so pure red, green and blue all show. GG uses plain
  brightness, where pure red and blue on black vanish;
- **Dithering** (on by default, as in GG) turns shades into dot patterns with GG's own method (Atkinson, rows in a
  serpentine); off, each pixel is black or white on its own. **Contrast** (-20 to 100) first bends the greys on an
  S curve: black and white stay as they are, the shades between move towards the middle grey or towards black and
  white. Both apply to the image or GIF last loaded, without loading it again, and are kept by the window; drawing
  on it, **Clear** and **Reset** let go of it.

Each change is sent to the screen through the daemon and saved, so the drawing comes back when OpenGG starts
again: a picture in `config.toml`, an animation in `oled-animation.bin` beside it. It is not written to an on-board profile.

### Off

OpenGG draws nothing: the keyboard shows its own screen again (config name, status bar, the
config's image), as GG leaves it when it closes. OpenGG sends what GG's engine sends when a GameSense screen ends:
`disable_gamesense_oled` (`69`, `schermoreset.pcapng`), then no more frames. Monitor or Image takes the screen
back. Confirmed on the Apex Pro 2024 (`0x1640`); on an inherited keyboard OpenGG sends the hand-back GG's
specification gives it (`69`, `1F 82` or `0B`), `[EXPERIMENTAL]`. When the window closes, OpenGG gives the screen
back the same way, whatever the mode; a keyboard that cannot take it back gets the OpenGG logo.

On a keyboard other than the `0x1640` the OLED page needs unsafe mode, and OpenGG paints that keyboard only once
you pick a mode or a picture for it with that keyboard selected. Each keyboard gets the picture in the layout GG
uses for it (row by row on the 2019 boards, the `0x1628` and the wireless 2023 TKL; column by column on the 2024
models).

## Settings page

The gear in the title bar opens the app's own settings; the gear again, or Back, returns
to Devices.

| Panel | What it does |
|-------|--------------|
| Startup | Linux: starts the window in the tray at login (`~/.config/autostart/opengg.desktop`, as `opengg autostart enable`). Hidden on Windows, where `opengg autostart` starts the daemon. |
| OpenGG service | Linux: whether the `opengg.service` user unit is installed, running, enabled and recent enough to take the window's lighting; Restart enables and restarts it. |
| Appearance | The theme, a slider of three positions (System, Light, Dark), and whether the window takes the system accent. Kept by the frontend, not in `config.toml`. |
| Daemon | The GameSense port and the System Monitor sampling interval, saved in `config.toml`. The daemon reads them when it starts: restart the service, and reopen the window after a port change. |
| Unsafe mode | What the switch in a keyboard's bar does. |
| About | The version and the path of `config.toml`. |

## What the window does not do

- It does not start or stop the daemon for you beyond the Windows app mode and, on
  Linux, the `opengg.service` user unit.
- It writes on-board configs of the Apex Pro 2024 (`0x1640`) only. Other keyboards get the lighting only.
- It does not make, restore or deploy backups; use `opengg onboard` (see
  [On-board profiles](onboard-profiles.md)).
- It does not manage headsets or mice (in unsafe mode the daemon and the command line do).
- It does not implement audio routing; use `opengg audio` or Sonar.

The implementation notes are in [Desktop app internals](../development/desktop-app.md).
