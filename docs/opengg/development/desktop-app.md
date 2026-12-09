# 🖥️ Desktop app internals

`opengg gui` opens the window of the keyboard: its RGB and its key bindings.
It is the window alone — it passes no daemon to `gui::run`, so it paints the
lighting itself and nothing feeds the OLED. `opengg` with no command is the
app: the same window, plus the daemon behind it that owns the screens.
The page is HTML, CSS and JavaScript, and the glass of the system is behind it
(the acrylic of Windows 11). The Rust side answers the calls of the page: the
keyboard, its lighting, its on-board configs and its screen.

## What it is

One window, three pages, and a bar that switches between them:

* **RGB**: the lighting of the first keyboard, sent to it directly. The effect
  (static, breathing, spectrum, wave, gradient, off) as a row of tiles, the
  colour, the second colour of the wave and of the gradient, the speed of the
  animated effects (at most 1 Hz) and the brightness. **Every control applies
  itself**: touching a colour or picking an effect paints the keyboard at
  once, there is no button to press. Beside it, the *preview*: a drawing of the
  keyboard painted with the colours of the effect, computed by the same engine
  that paints the keyboard, so the window and the board always agree.
* **Keybind**: the five on-board configs of the Apex Pro Gen 3 (2024), read from the keyboard, and
  four tabs over the same board: Key bindings, Meta bindings, Actuation, Dual actuation. Clicking a cap
  selects the key; the Key panel on the right says what it does and, where the page may change it, offers
  the change. Changes collect in the Changes panel and reach the keyboard only through **Write**. The
  user guide is [Desktop app](../guides/desktop-app.md#keybind-page).
* **OLED**: two views. *Monitor* previews the System Monitor and picks the
  statistic the daemon draws (auto, CPU, GPU, RAM, temperature); on Windows it
  also holds the consent button for the CPU sensor helper. *Image* is a
  picture for the screen, sent through the daemon, drawn with the pointer (drag to draw, right-drag to
  erase), loaded from a PNG, JPEG, WebP, BMP or GIF file, cleared, inverted or
  reset to the SteelSeries logo.

The pages are panels of glass over the acrylic of the system: a tint of 70%, a
blurred backdrop and a lit edge. The colours follow the system (light or dark)
and the button in the bar picks one.

## The Keybind page

The page (`src-tauri/frontend/keymap/page.js`) calls four commands of `src/gui/keymap.rs`:

| command | what it does |
|---------|--------------|
| `keymap_info` | whether the connected keyboard is the one the page serves, and whether this build writes |
| `keymap_read` | reads one config twice, compares the two reads, and answers the bindings, META, actuation, dual binding and second point of every key, with what the page may edit |
| `keymap_write` | plans the changes, writes them and checks them by reading back |
| `keymap_switch` | makes the keyboard run another config |

`keymap_write` and `keymap_switch` refuse any keyboard but the Apex Pro 2024 (`0x1640`). `page_state` reports
`full_support` for a keyboard on the whitelist (`src/devices/whitelist.rs`) and `oled` from
`devices::keyboards::oled::oled_allowed`; for any other keyboard `main.js` disables the tab marked
`data-tested-only` (Keybind), disables the OLED tab (`data-feature="oled"`) unless `oled` is set (`state.oledAllowed`), and
shows the `#untested-banner` note. The daemon paints an inherited keyboard's OLED only after the window called
`oled::choose` for it (`oled_painted`), and `set_unsafe_mode(false)` gives those screens back first. Beneath the window the same whitelist
holds: `DeviceManager::open_keyboard` wraps every keyboard off it in `Untested`, which passes the lighting and
refuses the rest, and `open_headset` and `open_mouse` refuse every device off it. Unsafe mode lets the devices
someone has worked on through (`is_allowed_*` in `src/devices/whitelist.rs`).

The Devices page shows a model's picture from `src-tauri/frontend/devices/` (`DEVICE_PICTURES` in `main.js`,
by product ID). The Apex Pro TKL Gen 3 pictures are there for whoever tests that model end to end and adds it to
the whitelist.

The page holds no document. What it shows is the config as read; what it sends is the list of changes, and the
config it read is the base of the write.

### What may change

The plan lives in `src/devices/keyboards/apex_pro/gen3/editor.rs`. It starts from the image read, applies the changes and
compares the result with the image byte by byte: a change may touch only the bytes the GG captures showed GG
writing for it (the binding byte, the META entry, the actuation pair, the dual entry and the second point
pair), and the checksum. Any other difference refuses the plan before the keyboard is opened for writing. The
tests compare the planner with images GG wrote, byte for byte.

| tab | the bytes | verified against |
|-----|-----------|------------------|
| Key bindings | the key's code in the binding table | GG remap captures |
| Meta bindings | the 5-byte META entry: function 51 for a key, 61 for media, 0 cleared | GG META captures |
| Actuation | the step pair (activation, reset) from GG's 40-step table | GG actuation captures, every key on ANSI |
| Dual actuation | the 5-byte dual entry, and the second point pair (255/255 off) | GG captures 0–6 of the dual flow |

Two rules come from GG and the page keeps them: a second action needs a second point, and removing the action
clears only the function byte. GG's "every key" is the keys of the layout the keyboard reports (`0xF4`): 60 on
ANSI for the first point, 61 for the second (LWin included).

### The write

`keymap_write` refuses a config that changed since the read, then:

1. switches the keyboard to another valid config, so the written one is not running;
2. writes the planned image through GG's frames (open, buffer, push, commit);
3. reads the config back and compares it with the plan;
4. switches back once it matches.

Every write leaves a record under `%LOCALAPPDATA%\OpenGG\canary`: the image read, the image sent, the
read-backs.

## The files

| file | what it holds |
|------|---------------|
| `tauri.conf.json` | the window: its size, the acrylic behind it, the icons |
| `capabilities/default.json` | what the page may ask of the program |
| `src-tauri/frontend/` | the page: `index.html`, `style.css`, `main.js`, and the scripts of each part (`keymap/`, `oled/`, `components/`, `window/`, `appearance/`) |
| `src-tauri/icons/` | `opengg.svg`, the source of the icon, and the PNG and ICO files made from it: `black/` for the executable, the installer and a light taskbar, `white/` for a dark taskbar. They are committed, so a build needs no generator; after changing the SVG run `python tools/icons/make_icons.py` (needs the Tauri CLI) |
| `src/gui/app_icon.rs` | picks the black or white tray and window icon from the taskbar's light or dark mode |
| `src/gui/mod.rs` | the Tauri builder and the commands the page calls |
| `src/gui/keymap.rs` | the Keybind page: read, plan, write, switch |
| `src/gui/blocking.rs` | device work on a thread of its own, off the window's threads |
| `src/gui/lighting.rs` | the lighting: the effect, the colour, the calls to the keyboard |
| `src/gui/accent_lighting.rs` | the system accent colour on the keyboard (Windows, Linux) |
| `src/gui/service.rs` | Linux: starts the `opengg.service` user unit and sends it the window's lighting |
| `src/gui/appearance.rs` | the desktop accent, read without changing system settings |
| `src/gui/display.rs` | the screen: the frame the daemon shows, and the picture sent to it |
| `src/gui/system_monitor.rs` | the System Monitor screens and the CPU sensor helper |
| `src/gui/actuation.rs` | the millimetre-to-raw tables of GG, one per keyboard family |
| `src/gui/tables.rs` | the board and the names, as plain data |

There is no frontend bundler and no `node_modules`: the page is plain HTML, CSS
and scripts served as they are, and `withGlobalTauri` gives it the calls of the
program (`window.__TAURI__.core.invoke`). The Tauri bundler packages the built
program into installers; that step is separate from the page and is described in
[packaging/README.md](../../../packaging/README.md).

## The lights of another program

The switch *Another program manages the lights* (under the RGB page) hands the
LEDs over to somebody else — OpenRGB, for one. It is saved in the
configuration (`[lighting] external`), it is read at the start of the daemon,
and the daemon stops painting the lights: it does not write them, and it does
not take them back from the program that manages them. The window dims the
controls and says so, instead of offering controls that would not work.

## The tables

The board geometry, the names of the HID usages, the names of the consumer
usages, the mouse and META action names and the binding groups came from the
browser editor this replaced. They were ported by a script, not by hand, and the
result is plain data now (`src/gui/tables.rs`). The page receives them as
JSON, with the label of every cap.

The usage-code tables of the legacy platform were already in the crate and are
not duplicated: `protocol::macho::profile::OFFSET_TO_HID`, `protocol::macho::profile::hid_to_offset`
and `protocol::macho::profile::function_name` are the Rust side of the same tables.

## The lighting

The browser editor reached the keyboard through a small HTTP API the editor
server exposed, guarded by a token and a same-origin rule. The window has the
board under its own roof, so the calls go straight to the keyboard: no server,
no token, no port. The HID writes block, so they run on a thread of their own,
with a runtime of their own, and the window stays alive while they happen.
That thread also paints the frames of the animated effects, twenty a second:
it waits for a call for the length of a frame, and sends the frame the effect
engine computed when an animation is running.

In the app mode the daemon owns the lighting, because it also paints the
overlays of the games. The window does not paint over it: it tells the daemon
what to paint over a channel (`Lighting`), and the daemon follows. The window
on its own (`opengg gui`) paints the keyboard itself.

The daemon paints a frame only when the frame changed. A still effect is
therefore written once, and the lights are left to whoever else manages them
(OpenRGB, for one): the daemon does not take them back every frame.

## The app mode (Windows)

Started without a command, `opengg` is the program it replaces:

* the window opens;
* the device control, the GameSense server and the statistics on the panel run
  behind it, on a thread of their own (the window needs the main thread);
* closing the window hides it instead of stopping the app, which is what the
  `CloseRequested` event with `prevent_close` is for;
* the tray icon brings the window back, and its menu (*Open window*, *Quit*) is
  the way out.

The console window of a graphical run is hidden (`ShowWindow` on the console
handle), so the app does not leave a terminal behind.

## The feature

`gui` is on by default. The window is a Tauri one, so a build with it needs
the system libraries of the webview on Linux (`libwebkit2gtk-4.1-dev`,
`libayatana-appindicator3-dev`, `librsvg2-dev`, `patchelf`); the Linux build and
package scripts expect them to be installed.
