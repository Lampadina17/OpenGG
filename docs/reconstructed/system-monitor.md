# GG's System Monitor

How SteelSeries GG's **System Monitor** works: the GameSense app that puts CPU, GPU, RAM and temperature figures on
the OLED of a SteelSeries keyboard. This page describes GG; what OpenGG does instead is in
[OpenGG's system monitor internals](../opengg/development/system-monitor.md).

Rewritten on 2026-12-07 from a GG 80.0.0 installation: engine `SteelSeriesEngine.exe` 80.0.0.0 (22 336 848
bytes), 424 device specifications, System Monitor 1.0.1.0 (files dated 2025-02-10). GG removed the app in
GG 82 (§9).

Labels:

| Label | Meaning |
|-------|---------|
| **Read** | Read in a file of the installation: configuration, SQL, Lisp, .NET IL, or decompiled Go. The file is named. |
| **Spec** | Read in a decrypted device specification (`REA/gg-80/specs/<file>.lisp`, outside the repository); file and line named. |
| **DB** | Read in a copy of the engine's live database (`C:\ProgramData\SteelSeries\GG\apps\engine\db\database.db`, GG 80, schema version `20250210104205`). |
| **Live** | Observed on this machine with GG running, on the date given. |
| **Inferred** | Follows from the facts above; the reasoning is given. |
| **Unknown** | Not answered yet. |

How the .NET parts were read: `SteelSeriesSystemMonitor.exe` and its launcher were loaded *reflection-only* (no
code runs) and their IL was decoded instruction by instruction. `SysStatsGo.dll` was decompiled with Ghidra 12.1.3
(headless, functions of package `main` only). The device specifications were decrypted as
[GG device specifications](specifications.md) describes; in engine 80.0.0.0 the two halves of the
passphrase sit at `0x140D151E4` and `0x140D15224`.

---

## 1. The pieces

Everything lives in `apps/engine/engineApps/system-stats/` except the engine.

| File | Size | Version | What it is |
|------|------|---------|------------|
| `SteelSeriesSystemMonitorLauncher.exe` | 74 576 | 1.0.1.0 | .NET launcher: checks the signature of the monitor and starts it elevated (§2.2) |
| `SteelSeriesSystemMonitor.exe` | 77 648 | 1.0.1.0 | .NET Framework 4.7.2 front end, one class `SystemStatsOHM.SystemStatsOHM`: reads the sensors and formats the lines (§3) |
| `SteelSeriesSystemMonitor.exe.config` | 1 276 | | Its settings (§3.1) |
| `SysStatsGo.dll` | 14 365 216 | | Go (cgo) helper: GameSense client, RAM figures, settings pipe (§4). Source file `C:/code/SysStatsGo.go` |
| `SysStatsGo.h` | 2 310 | | cgo export header of the helper |
| `LibreHardwareMonitorLib.dll` | 722 768 | 0.9.4.0 | Sensor library. Carries the kernel drivers `WinRing0.gz`, `WinRing0x64.gz`, `inpout32.gz`, `inpoutx64.gz` as resources |
| `HidSharp.dll` | 242 608 | 2.1.0.0 | Dependency of LibreHardwareMonitor |

**Read.** The helper exports `comsInit`, `pollSettingsChanges`, `freeCString`, `gsInit`, `sendGameSenseEvent`,
`sendGameSenseTempEvent` and `MEM_data` (`SysStatsGo.h`); the front end imports exactly those. The helper links
`github.com/steelseries/go-gamesense` (version `v0.0.0-20191204173915-105869daa00a`),
`github.com/shirou/gopsutil` `v2.20.3` (`mem` only) and `gopkg.in/natefinch/npipe.v2`.

The executable and the launcher are signed by `CN=SteelSeries ApS, L=Copenhagen, C=DK`. **Read** (Authenticode).

---

## 2. How GG starts it

### 2.1 The rows in the database

| Table | Row |
|-------|-----|
| `game_integration_games` | `e9308404-0b9d-4d8e-936a-db086d19d5a5`, `game_name` `STATS`, `game_display_name` `System Monitor`, developer `SteelSeries`, `launchable_engine_app_id` `4b0fbd97-aa5b-4c53-8c15-8900d320441c` |
| `launchable_engine_apps` | `4b0fbd97-…`: Windows 32 and 64 bit, no Mac, no UI, path `system-stats/SteelSeriesSystemMonitorLauncher.exe` |
| `game_integration_registered_events` | the four events of §5.1 |

History, from the migrations in `apps/engine/db/migrations/` (**Read**):

| Migration | Version | Change |
|-----------|---------|--------|
| `20200331111238_AddGameSenseSystemStats` | GG 3.17.9 | The `STATS` game, CPU, GPU and RAM events, their bindings, the launchable app as `system-stats/runStatsElevated.exe` |
| (squash `20200722141649`) | GG 3.18.0 | The `UPDATE-TEMP-STATS` event and its binding |
| `20230828122633_UpdateSystemMonitorLauncherExeName` | GG 47 | Launcher renamed to `SteelSeriesSystemMonitorLauncher.exe` |
| `20240117163347_SystemMonitorTwoLines` | GG 56 and again in GG 57 | Bindings for two-line screens (§5.2) |
| `20250311135800_RemoveSystemMonitor` | GG 82 | The app is removed (§9) |

The name `System Monitor` shown by GG is `game_display_name`; there is no localisation key for it. **DB.**

### 2.2 The launcher

`systemMonitorLauncher.Main`, in order (**Read**, IL):

1. Creates the Windows event-log source `SteelSeriesSystemStats` (log `Application`) if missing; every outcome is
   written there.
2. Checks that `SteelSeriesSystemMonitor.exe` exists next to it and that its Authenticode signature verifies
   (`WinVerifyTrust`) with a certificate whose common name is `SteelSeries ApS` and country `DK`.
3. Starts it with the verb `runas`, that is **elevated**, with its own process id as the only argument, sets its
   own priority to *below normal* (`16384`) and waits for the monitor to exit.

### 2.3 The monitor's own start

`SystemStatsOHM.Main` (**Read**, IL):

- Sets its priority to *below normal*. Exits at once without an argument or with `0`: it only runs when started by
  the launcher, whose id it keeps.
- `gsInit()` (the Go helper connects to GameSense, §4.1), `GetHardware()` (§3.2), `getConfig()` (§3.1).
- Starts a thread that, every 5 seconds, exits the process if the launcher is no longer running (or has another
  id), then reads the settings pipe (§4.3).
- Runs the screen loop of §3.1 forever. An exception in a statistic ends the process (`Environment.Exit(0)`).

**Inferred**: its `Log` method appends to a `StringBuilder` and clears it in the same call, so the monitor keeps no
log.

---

## 3. What it measures

### 3.1 Settings and the loop

`SteelSeriesSystemMonitor.exe.config` (**Read**):

```xml
<add key="CPU" value="true"/>   <add key="GPU" value="true"/>
<add key="MEM" value="true"/>   <add key="TEMP" value="true"/>
<add key="pollrate" value="2"/> <add key="timebetweenscreens" value="5"/>
```

`getConfig` builds the list of statistics in the fixed order CPU, GPU, RAM, TEMP, keeping the ones set to `true`;
GPU is also dropped when no NVIDIA or AMD GPU was found (§3.2). The loop then walks the list forever:

```
for each statistic:
    if pollrate > 1:  repeat pollrate times: send it; sleep timebetweenscreens * 1000 / pollrate ms
    else:             send it once;          sleep timebetweenscreens * 1000 ms
```

**`pollrate` is not a period: it is how many times one screen is refreshed while it is shown.** With the shipped
values each statistic stays 5 seconds and is sent twice, 2.5 seconds apart; a full cycle of four statistics takes
20 seconds. **Read** (IL of `Main` and `getConfig`).

### 3.2 Which sensors

`GetHardware` opens LibreHardwareMonitor with the CPU and GPU groups enabled and keeps (**Read**, IL; enum values
read from `LibreHardwareMonitorLib` 0.9.4: hardware `Cpu` = 2, `GpuNvidia` = 4, `GpuAmd` = 5; sensor `Clock` = 3,
`Temperature` = 4, `Load` = 5):

| Group | Sensors kept |
|-------|--------------|
| CPU clock | every `Clock` sensor except `Bus Speed`; their count is the core count |
| CPU load | the `Load` sensor named `CPU Total` |
| CPU temperature | the first that exists, in this order: `Core Average` or `CCDs Average (Tdie)`; else every other `Temperature` sensor except `Core Max`, `GPU Core` and names containing `TjMax`; else `CPU Package` |
| GPU load, clock, temperature | the `Load`, `Clock` and `Temperature` sensors named `GPU Core` |

Only NVIDIA and AMD GPUs count: **an Intel GPU (`GpuIntel` = 6) is never read**, and a machine with only an Intel
GPU has no GPU statistic and no GPU temperature. Each statistic stops at the first CPU or GPU found.

### 3.3 The lines

| Event | `title` | Line 1 | Line 2 |
|-------|---------|--------|--------|
| CPU | `CPU` | `percent`: `CPU Total` rounded to one decimal + `%` | `data`: mean of the core clocks in GHz, one decimal, + ` GHz` |
| GPU | `GPU` | `percent`: `GPU Core` load + `%`, **not rounded** | `data`: `GPU Core` clock in GHz, one decimal, + ` GHz` |
| RAM | `RAM` | `percent`: used ÷ total × 100, one decimal, + `%` | `data`: `<used>/<total>GB` in GiB, one decimal each |
| TEMP | `TEMP.` | `celsiusCPU`: `CPU:` + the temperature | `celsiusGPU`: `GPU:` + the temperature |

Details, all **Read**:

- CPU and GPU numbers are formatted by .NET with the culture of the machine: on an Italian Windows the separator is a
  comma (`2,2 GHz`). `MhzToGhz` is `Math.Round(MHz / 1000, 1)` and then `ToString()`, so a whole value has no
  decimal (`2 GHz`).
- RAM is formatted by Go (`%g%%` and `%g/%gGB`), always with a dot. Used and total come from `gopsutil`
  (`GlobalMemoryStatusEx`) and are divided by 2^30, so the unit is GiB under the label `GB`.
- A temperature is `F1` in the invariant culture, padded on the left to five characters, plus `°C`: `58.0` gives
  `CPU: 58.0°C`. A CPU reading of 0 or no sensor gives `CPU:Unknown`; a GPU with no `GPU Core` reading gives
  `GPU:Unknown`. If the GPU sensor has no current value but its minimum equals its maximum, the maximum is used.
- With no NVIDIA or AMD GPU the GPU line of TEMP stays empty.
- A `CToF` (Fahrenheit) helper exists but nothing calls it.

**Inferred**: LibreHardwareMonitor's values are 32-bit floats; widened to `double` and printed without rounding, a
GPU load such as 17.6 can come out as `17.6000003814697%`. Integer loads (`99%` in the photos of §8) print clean.

---

## 4. How the figures reach the engine

### 4.1 GameSense

`gsInit` (**Read**, decompiled):

1. Reads `%PROGRAMDATA%\SteelSeries\SteelSeries Engine 3\coreProps.json` and unmarshals the field
   `encrypted_address` into the URL `https://<it>/stats_settings`; the result is kept in `statsStatusCallback`.
2. Creates a `go-gamesense` game `STATS` and connects to the engine. The library's endpoints are `/game_metadata`,
   `/register_game_event`, `/bind_game_event`, `/game_event`, `/game_heartbeat` and `/stop_game`.
3. On `Interrupt` or `Kill` sends one more request and exits with code 1.

**Inferred**: the engine's `coreProps.json` names that key `encryptedAddress` (next to `address` and
`ggEncryptedAddress`), not `encrypted_address`, so the callback URL would have an empty host; nothing seen in the
decompiled package uses it.

### 4.2 The events

The front end calls `sendGameSenseEvent(title, line1, line2, n)` for CPU (`n` = 0) and GPU (1),
`sendGameSenseTempEvent` for TEMP (3); RAM (2) is built inside Go by `MEM_data`. The number picks the event
(`UPDATE-CPU-STATS`, `UPDATE-GPU-STATS`, `UPDATE-RAM-STATS`, `UPDATE-TEMP-STATS`); the event's `value` is left at 0.
The frames, from the Go JSON tags:

```json
{"game":"STATS","event":"UPDATE-CPU-STATS",
 "data":{"value":0,"frame":{"title":"CPU","percent":"17.6%","data":"2.2 GHz"}}}

{"game":"STATS","event":"UPDATE-TEMP-STATS",
 "data":{"value":0,"frame":{"title":"TEMP.","celsiusCPU":"CPU: 58.0°C","celsiusGPU":"GPU: 48.0°C"}}}
```

**Read** (tags `title`, `percent`, `data`, `celsiusCPU`, `celsiusGPU`, `value`, `frame`, `game`, `event`; the
value 0 is the zero value of a `ValueWithFrame` whose `Value` is never set). **Live**: the engine accepted this shape
and echoed it back (§8).

### 4.3 The settings pipe

`comsInit` **dials** the named pipe `\\.\pipe\sysStatsOHM` as a client and reads messages from it in a background
goroutine; the latest message is what `pollSettingsChanges` returns. The front end polls it every 5 seconds and
understands (**Read**):

- `setStats`, followed by `{<CPU> <GPU> <MEM> <pollrate>}` (for example `{true true false 2}`): written into the
  `.config` file, then the settings are reloaded. TEMP cannot be set this way.
- `getStats`: accepted and ignored.

The initial message is `start`. **Read**: nothing else in the GG 80 installation contains `sysStatsOHM`,
`stats_settings`, `setStats` or `getStats`. **Inferred**: in GG 80 nobody serves that pipe, so the settings are always
the ones shipped in the `.config` file, and GG's own settings for the app are its bindings (§5) and the game's
`enabled` flag.

---

## 5. The engine side

### 5.1 The events

| Event | id | `icon_id` (GG's UI) | `data_fields` |
|-------|----|---------------------|---------------|
| `UPDATE-CPU-STATS` | `68e6fdee-2786-46cb-a363-3884fbd05bb4` | 25 | `percent`, `data`, `title` |
| `UPDATE-GPU-STATS` | `8b85dacf-b26d-47d8-b66f-07026475c431` | 25 | `percent`, `data`, `title` |
| `UPDATE-RAM-STATS` | `4bb270ba-0d05-40a9-93c6-6861969d0c13` | 25 | `percent`, `data`, `title` |
| `UPDATE-TEMP-STATS` | `079ed0fe-381f-4741-a6e6-677721ce9cff` | 43 | `celsiusCPU`, `celsiusGPU`, `title` |

**Read** (migrations) and **DB**. The `icon_id` of the event is the icon in GG's own interface; the `icon-id` of a
binding is the one drawn on the panel: 27 (CPU), 28 (GPU), 29 (RAM), 43 (TEMP).

### 5.2 The bindings, and three odd device types

The four original bindings (GG 3.17.9) had `"device-type": "screened"` and three lines: `title`, then `percent` and
`data` (or `celsiusCPU` and `celsiusGPU`). `SystemMonitorTwoLines` then did two things (**Read**):

```sql
-- update old handlers to be for 3 lines or more
UPDATE game_integration_event_bindings SET json = REPLACE(json, 'screened', 'screened-3-lines-or-more')
 WHERE registered_event_id = '<event>' AND level = 'game';
-- add 2 lines handlers without label lines
INSERT … '{"device-type": "screened-2-lines", … "icon-id":27, "length-millis": 5000,
          "lines": [ {"has-text": true, "context-frame-key": "percent"},
                     {"has-text": true, "context-frame-key": "data"} ], "repeats":0, … }'
```

and deleted the user-level bindings of eight Apex products (`272111120`, `…122`, `…124`, `…128`, `…132`,
`…144`, `…154`, `…156`).

The same migration is in the squash of GG 56 and in that of GG 57. The live GG 80 database holds, for each of the
four events, exactly three `game` bindings (**DB**):

| `device-type` | Lines |
|---------------|-------|
| `screened-2-lines` | `percent` + `data` (TEMP: `celsiusCPU` + `celsiusGPU`) |
| `screened-3-lines-or-more-2-lines` | the same two lines |
| `screened-3-lines-or-more-3-lines-or-more` | `title` + the two lines |

**Inferred**: the migration ran twice. The second `REPLACE` matches the word `screened` inside every type the first
run left behind, which gives exactly those two strings. Neither is a type any device has (§5.3), so only
`screened-2-lines` is usable; there is no clean `screened-3-lines-or-more` binding. **Unknown**: whether the engine
matches types exactly; if it does, a three-line screen (headsets, §5.3) gets no default System Monitor binding.

Every binding has `"zone": "one"`, `"mode": "screen"`, `"length-millis": 5000` and `"repeats": 0`.

### 5.3 Screen classes

A device's types are computed in `standard-boilerplate.lisp` lines 278–297 (**Spec**): besides `device` and its base
types, a device with screens gets `screened-<w>x<h>` for each zone, `screened-<n>-lines-or-more` for each `n` in
`(interval lines)` and `screened-<lines>-lines`. For the Apex boards that is `screened`, `screened-128x40`,
`screened-1-lines-or-more`, `screened-2-lines-or-more`, `screened-2-lines` (the same list was seen **Live** from the
engine's `device_file_device_types`).

The screens in GG 80's specifications (**Spec**, `screen-dimensions` and `max-lines-supported-per-screen-zone`):

| Defined in | Size | Lines |
|------------|------|-------|
| `base_apex_legacy` (lines 2666–2675), `base_apex_2022_tkl_layout_lighting_with_oled`, `base_apex_2024_tkl_layout_lighting_with_oled` | 128 × 40 | 2 |
| `rival-700` | 128 × 36 | 2 |
| `siberia-840` | 128 × 48 | 3 |
| `base_arctis_nova_pro`, `base_arctis_nova_pro_wireless`, `arctis-pro-gameDac` | 128 × 52 | 3 |

Every one has a single zone, `one`.

### 5.4 From event to picture

1. The engine dispatches the event to the handler that `user-config.lsp` builds from the binding:
   `construct-screener-code` (line 864) makes a `Screener` (`screener.lsp`) whose `update-screen` is the code from
   `data->screen-command` (line 750). **Read.**
2. That code is `(on-device <specifier> show-text-lines-on-zone …)` with the binding's `device-type` or `device-id`
   as specifier.
3. `show-text-lines-on-zone` (`standard-boilerplate.lisp` line 753) takes the icon if `icon-id` is not 0
   (reserving a 32-pixel column), counts the lines asked for, caps them at the zone's maximum, renders the text and
   merges the icon in. **Spec.** A three-line binding on a two-line screen loses its last line.
4. The device's `get-screen-write-command-frame` turns the picture into a write (§6.3).

### 5.5 The icons

All screen icons are in one function, `get-bw-bitpacked-icon-image-reverse-bytepacking` (`screener.lsp` line 158).
There are 41, ids 1–43 without 9 and 26:

| id | name | id | name | id | name | id | name |
|----|------|----|------|----|------|----|------|
| 1 | health | 12 | compass | 23 | music | 34 | dragon-timer |
| 2 | armor | 13 | pick | 24 | play | 35 | enemies |
| 3 | ammo | 14 | potion | 25 | pause | 36 | game-started |
| 4 | money | 15 | clock | **27** | **cpu** | 37 | gold |
| 5 | flash | 16 | lightning | **28** | **gpu** | 38 | health-2 |
| 6 | kills | 17 | backpack | **29** | **ram** | 39 | kills-2 |
| 7 | headshot | 18 | at | 30 | assists | 40 | mana-2 |
| 8 | helmet | 19 | muted | 31 | creep-score | 41 | teammates |
| 10 | hunger | 20 | talking | 32 | dead | 42 | timer |
| 11 | air | 21 | connect | 33 | dragon-kill | **43** | **temp** |
| | | 22 | disconnect | | | | |

**Read.** Format:

- One row is four numbers, the four bytes of a 32-pixel row from left to right; inside a byte the **left pixel is
  the highest bit** (the function's "reverse packing", the same as the engine's rasteriser).
  `merge-icon-text-image-data` puts each icon row in front of the matching picture row, so the order cannot be
  otherwise (**Spec**, `base_apex_legacy.lisp` line 2694).
- Heights go from 12 (gpu) to 21 (clock): cpu 14, gpu 12, ram 16, temp 15. `get-icon-top-bottom-spacing` centres
  the icon vertically: `(h − icon_h) / 2` empty rows above, the rest below. On a screen lower than 21 rows every icon
  is blank.

The 41 icons in OpenGG's `src/screen/icons.rs` are identical, byte for byte, to GG 80's (compared 2026-12-07).
[`assets/screener-icons.png`](assets/screener-icons.png) is a contact sheet of them.

GG's interface has its own vector versions of the four statistic icons, extracted to
[`assets/ui-icons/`](assets/ui-icons/) (`event-27-cpu-*`, `event-28-gpu-*`, `event-29-ram-*`, `event-43-temp-*`,
`event-25-bars-*` for the generic icon 25, plus `app-tile-system-monitor.png` and `app-logo-steelseries.png`), from
the `eventTypeIcon-N` classes of the interface's stylesheet.

---

## 6. The picture on the panel

### 6.1 Byte layout

128 × 40 pixels, 1 bit each, 640 bytes. The Apex Pro 2024 sends it **column-packed**: `apex_pro_2024.lisp`
overrides `get-screen-write-command-frame` to pass the picture through
`(convert-to-column-packed-byte-format image-data 128 40)` (lines 125–136, **Spec**), so the byte of a pixel is
`column + (row / 8) × 128` and its bit is `row % 8`. The legacy Apex base sends the row-packed picture as it is
(`base_apex_legacy.lisp` lines 2677–2689). **Live**: the picture GG stored for the Apex Pro 2024 in
`devices.settings.oled_display.data` decodes column-packed into `SteelSeries Apex Pro`, and into noise row-packed.

### 6.2 Layout of a frame

Observed **Live** against photos of the panel (2026-10-27), not re-read in GG 80's Go rasteriser:

- The icon fills a 32-pixel slot at column 0, centred vertically (top row 13 for cpu, 14 gpu, 12 ram, 12 temp).
- Text starts at column 34 (`icon-width-offset + 2`), or at column 2 without an icon.
- The font is Unifont 8 × 16 (`apps/engine/fonts/unifont_all-15.1.04.hex.gz`).
- Line spacing is `(height − lines × 16) / (lines + 1)` and a line's baseline is `(space + 16) × (index + 1)`; for
  two lines on 128 × 40 the text cells start on rows 2 and 21.

### 6.3 The write commands

`base_apex_legacy.lisp` (**Spec**):

| Command | Report | Lines | Use |
|---------|--------|-------|-----|
| `oled_display` | `00 65` + 640 bytes, feature report of 643 | 600–606 | The profile's picture |
| `gamesense_oled_display` | `00 61` + 640 bytes, feature report of 643 | 608–615 | The screener's picture, written by `get-screen-write-command-frame` |
| `macho_oled_display` | template, `00 61` + 640 bytes | 617–624 | Frames of the `oled_display` sequence |
| `disable_gamesense_oled` | `00 69`, output report of 65 | 724–730 | Ends a GameSense picture |
| `oled_brightness`, `oled_screensaver_timeout` | `00 66 <level>`, `00 67 <u32>` | 580–594 | Panel settings |

Elsewhere: `oled_direct_write` `00 1F 81` + 640 bytes on the Apex Pro TKL 2022 (`apex_pro_tkl_2022.lisp` line 644);
the wireless 2024 TKL builds its command with `(write-op 0x0A)` (`apex_pro_tkl_wireless_2024_shared.lisp` line 266);
the headsets use `draw_bitmap` `93 <x> <y> <w> <h>` + 1024 bytes (`base_arctis_nova_pro.lisp` line 733).

Life cycle on the legacy base (**Spec**):

- `internal-screen-initialize` stops the `macho_oled_display` sequence before the first picture.
- `reset-zone-to-background-image` and `internal-screen-reset` send `disable_gamesense_oled`.
- `shutdown` (lines 299–303) stops the sequence and sends `reset_all_illumination`, `disable_gamesense_oled` and
  `end_driver_mode`.
- The sequence `oled_display` (lines 626–633) is two `macho_oled_display` frames (`00 61`), one write of its own
  report (`00 65`), an empty step and `disable_gamesense_oled`.

**Live** (2026-11-15): a 643-byte `00 61` frame written by OpenGG took the whole panel, while a `00 65` picture has the
board's status bar drawn over its top rows.

---

## 7. No "fullscreen"

There is no fullscreen mode. In GG 80, `fullscreen`, `full_screen`, `full-screen`, `display_sequence` and
`full-area` occur in none of the 424 specifications and `fullscreen` in any spelling occurs zero times in the
engine (**Read**). The screen vocabulary is about lines (`screened-<n>-lines…`). On a keyboard the System Monitor
already uses the whole panel, because the panel is a single zone. The only partial area is the headsets'
`draw_bitmap` rectangle: the Arctis Nova Pro draws its 128 × 52 picture at `y = 12` of a 128 × 64 canvas
(`base_arctis_nova_pro.lisp`).

### 7.1 The presets in GG's interface

GG's interface builds the handler itself (`resources/app.asar`, `render/index.js` around offset 2 484 000, **Read**):

| Statistic | Preset | `icon-id` | Lines |
|-----------|--------|-----------|-------|
| CPU / GPU / RAM | 1 | 0 | `title` (bold) + `percent` |
| CPU / GPU / RAM | 2 | 0 | `title` (bold) + `data` |
| CPU / GPU / RAM | 3 | the event's (27 / 28 / 29) | `percent` + `data` |
| TEMP | 1 | 43 | `celsiusCPU` + `celsiusGPU` |
| TEMP | 2 | 0 | `celsiusCPU` + `celsiusGPU` |

All with `length-millis` 5000; a preset is offered only if it fits the device's `screenMaxLinesSupported`.

---

## 8. What was seen live

Observed before this rewrite, with an Apex Pro 2024 (`0x1640`) connected. The GG version of those sessions was not
recorded reliably: the earlier version of this page said engine 111, which is GG 125's, and GG 125 has no System
Monitor.

| What | Result |
|------|--------|
| The processes | `SteelSeriesSystemMonitor.exe` and its launcher ran next to the engine |
| The engine's view | `oled_active_for_device` for the keyboard answered `{"active":true,"appName":"System Monitor"}` (GG 80's route is `/gameSenseInternal/oled_active_for_device/v1/<id>`) |
| A replay | `POST /game_event` with the four events: HTTP 200, the payload echoed back unchanged |
| The panel | Photos (2026-10-27, 15:47): `45.5%` / `14.4/31.6GB` (RAM), `CPU: 58.0°C` / `GPU: 48.0°C`, `6.1%` / `1.6 GHz` (CPU), `99%` / `0.0 GHz` (GPU), each with its icon |
| OpenGG's frame | 2026-11-15: `opengg screen show --event cpu`, one 643-byte `00 61` feature report, drew icon and figures across the whole panel without GG |

In one session the replay drew nothing; the engine log (`C:\ProgramData\SteelSeries\GG\Logs\gg-errorlog.txt`) had:

```
Error writing to Apex Pro Gen 3(gamesense_oled_display) via SendCommand: 0xfeadfa11
Error writing to Apex Pro Gen 3(disable_gamesense_oled) via SendCommand: 0xbeefbeef
Error writing to Apex Pro Gen 3(fw_version_led)            via SendCommand: 0xfead7007
Error reading  from Apex Pro Gen 3(read_onboard_profile_0) via SendCommand: 0xfead7007
Error writing to Apex Pro Gen 3(lighting_config)           via SendCommand: 0xfead7007
```

**Inferred**: `0xfead7007` hit every command, OLED or not, so the device was not answering in that session; the
screener itself was not at fault. The codes are not in the engine as text (**Read**), so they come from lower down.

---

## 9. The removal

GG 82.0.0 (2025-03-12) dropped the app. Its release notes say, under "Engine": "For security purposes, System Monitor
has been disabled" ([GG 82.0.0 notes](https://techblog.steelseries.com/2025/03/12/GG-notes-82.0.0.html)). The
GG 81.0.0 notes (2025-02-26) do not mention System Monitor
([GG 81.0.0 notes](https://techblog.steelseries.com/2025/02/26/GG-notes-81.0.0.html)). The last change was in GG 80.0.0
(2025-02-11): "Updated System Monitor for better compatibility with newer CPUs and GPUs". That matches the 1.0.1.0 files
dated 2025-02-10 that this page describes.

In the installation, the removal is migration `20250311135800_RemoveSystemMonitor` (2025-03-11), in
`apps/engine/db/migrations/gg-82.0.0/20250311161050_squash.sql`. Later installations have no `system-stats` folder:
GG 125's `engineApps` holds `audiovisualizer`, `discord`, `imagesync` and `now-playing`. **Read**, from the GG 125
installation inspected earlier the same day.

**Inferred**: SteelSeries gives "security" as the reason and names nothing more specific. The likeliest reading is the
`WinRing0` driver. The app ran elevated so that LibreHardwareMonitor 0.9.4 could load the `WinRing0` driver it carries
(§1), which is how it reads CPU temperatures. LibreHardwareMonitor later moved to the PawnIO driver; OpenGG uses that
version, see the [system monitor guide](../opengg/guides/system-monitor.md#windows-cpu-temperatures-and-pawnio).

---

## 10. Still unknown

- The meaning of the device error codes (`0xfeadfa11`, `0xbeefbeef`, `0xfead7007`, `0x3f17fa11`).
- Whether the engine matches a binding's `device-type` exactly (§5.2), and so whether three-line screens get a System
  Monitor binding.
- What was meant to serve `\\.\pipe\sysStatsOHM` and `stats_settings` (§4); nothing in GG 80 does.
- How the engine uses the zone of a device with more than one screen zone; every device in GG 80 has one.
