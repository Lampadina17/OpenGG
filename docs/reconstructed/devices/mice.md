# Mice

How GG 125 drives SteelSeries mice. Read [The engine](../engine.md) first. Every byte below is **Spec**
unless marked; nothing on this page has been checked against a capture or a mouse yet. Report id `00` is the
first byte of every frame unless the frame goes over Bluetooth (report id `04`).

## 1. What is different from the keyboards

- **No on-board profile slots.** No mouse specification declares `(support-onboard-profiles)`; only the Apex
  keyboards and the Aeon controller do. A mouse holds one set of settings: GG sends each setting live and, when
  asked to keep it, sends `save_to_flash`.
- **Mostly 65-byte output reports** (`HIDIO 65`), one command each; few feature reports.
- **Wireless mice are rewritten on every reconnection.** When a wireless mouse comes back, GG writes again the
  values it has cached (resolution, buttons, lighting, sometimes the polling rate), unless a deploy is already
  running (`aerox_3_wireless_shared.lisp`: "Rewrite cached settings to device on connection of mouse").
- **GG tells its own kernel driver the resolution.** Next to the HID command, GG sends `raw_cpi` over the `SSE`
  transport (`CPIVALUES` chunk), so the engine's driver knows the current CPI (`aerox-3.lisp`,
  `update_cpi_values_in_driver`).

## 2. The protocols

There is no single "mouse protocol". The files group into these command sets:

| Protocol | Models (PID) | Shape |
|----------|--------------|-------|
| **Classic** | Rival 100 `1702` (and editions), Rival 300 `1710` and editions (`rival_base`), Sensei RAW (`sensei-raw_base`), Kinzu v3, Sensei Wireless `137C`, Rival 500 `170E`, Rival 600 `1724`, Rival 700 `1700`, Rival 710 `1730`, Rival 3 `1824` | Low command numbers: `03` resolution, `04` polling, `09` save, `10` firmware, `31` buttons |
| **310 line** | Rival 310 `1720`, Sensei 310 `1722`, Sensei Ten `1832`, Sensei RAW Optical RGB `1800`, editions | `53` resolution, `54` polling, `59` save, `90` firmware |
| **Modern** | Aerox 3 `1836`, Aerox 5 `1850`, Rival 5 `183C`, Rival 3 (v2) `1870`, Prime Mini `184D`, and the wireless Aerox 3 / 5 / 9 lines, Prime Wireless, Prime Mini Wireless | `11` save, `21` colours, `2A` buttons, `2B` polling, `2D` resolution; a read is the same number with `0x80` |
| **Prime wired** | Prime `182E`, Prime+ `182C`, Prime Neo Noir `1856`, Prime R6 `182A` | `11` colours, `59` save, `5D` polling, `61` resolution; reads with `0x80` |
| **Aerox 3 Wireless Gen 2** | `1890` receiver, `1892` cable, `0111:1892` Bluetooth | Modern, plus `15`–`17` sensor and radio options, `28` efficiency mode |
| **Sensei / Rival Pro** | `1880` base station, `1882` receiver | A new set: 8000 Hz polling, motion sync, LAN mode, click response |
| **Rival 3 Wireless** | Rival 3 Wireless `1830`, Rival 3 Wireless (v2) `1872`, Rival 650 Wireless `172B` (receiver `1726`) | Named ops in the file (`led_direct_op` `13`, `polling_rate_op` `17`, …), with read and receiver masks |
| **Rival 150 / 160** | `0472`, `0475` | Two commands, `06 C9` and `06 CD` |

PIDs and the full list of editions are in `REA/gg-125/index/devices.md` (family "mouse").

## 3. The modern protocol

The command set of the Aerox, Rival 5, Rival 3 (v2) and Prime Mini, and the base of every wireless mouse since
2020.

| Op | Bytes (wired) | API | Notes |
|----|---------------|-----|-------|
| `11` | `00 11` | `save_to_flash` | Keep the current settings |
| `21` | `00 21 mask {r g b}×zones` | `direct_write` | Live colours; `mask` selects zones (3 on the Aerox 3) |
| `22` | `00 22 …` | `reset_all_illumination` | Back to the mouse's own lighting |
| `23` | `00 23 value` | `global_brightness` | 0–100 |
| `26` | `00 26 …` | `reactive_lighting` | |
| `27` | `00 27 on 00` | `default_lighting_enabled` | |
| `2A` | `00 2A {fn k1 k2 k3 k4}×8` | `button_mappings` | 6 buttons and 2 wheel directions on the Aerox 3; 5-byte entries as on the keyboards |
| `2B` | `00 2B level` | `polling_rate` | `level` 1–4 on the wired Aerox 3, 0–3 on the Prime Wireless; which rate each level is, is not in the specification (**Unknown**) |
| `2D` | `00 2D count active r1 r2 r3 r4 r5` | `batch_resolution` | Up to 5 CPI levels: a byte each from the sensor table (Aerox, wireless lines), or a `u16` of CPI ÷ 50 on the Prime Mini (`prime_mini.lisp`, range `0x01`–`0x168`) |
| `34` | `00 34 …` | `batch_xy_resolution` | Rival 3 (v2): separate X and Y resolutions instead of `2D` |
| `90` | `00 90` | `fw_version` | Answer: text |
| `AB` | `00 AB` | `read_polling_rate` | `2B` + `0x80` |
| `92` | `00 92` | `read_battery_status` | Wireless |
| `BC` | `00 BC` | `read_connection_status` | Wireless; answered by the receiver itself |

**Resolution bytes.** The mouse stores a CPI level as a byte from 1 to 197. GG's table for the driver
(`update_cpi_values_in_driver`, `aerox-3.lisp`) maps them back: `04` → 200 CPI, `08` → 400, `12` → 800,
`24` → 1600, `2E` → 2000, `B9` → 8000, `C5` → 8500, and any value not in the table → value × 50. The table is
not linear (one step is between about 43 and 50 CPI). The way GG turns a CPI chosen in its interface into the
byte is not in the specification (**Unknown**; it is probably in GG's frontend).

**Wireless.** As on the wireless keyboards, the command byte is `op | mask`: `0x40` through the 2.4 GHz
receiver, `0x00` over the cable or Bluetooth, and Bluetooth uses report id `04` and vendor `0x0111`. Every write
is answered (`command_read_back`, `err_val`). Wireless models add:

| Op | API |
|----|-----|
| `23` | `lighting_settings` (wireless lines use `23` for a 10-byte lighting block, not brightness alone) |
| `24 00` / `24 01` | `disable_graphics` / `restart_graphics` |
| `25` | `enter_exit_idle` |
| `28` | `low_power_gaming_mode_sensor` |
| `29` | `power_saving_timeout` |
| `3F 01` | `bt_set_pairing` |
| `3B 00` (receiver) | `write_paired_status_unpair` (Prime Wireless) |
| `BB` (receiver) | `read_paired_status` (Prime Wireless) |

**Events from the mouse** (sync interface, `aerox_3_wireless_shared.lisp`):

| Byte 1 | Meaning | What GG does |
|--------|---------|--------------|
| `AD` | The CPI level was changed on the mouse | Checks the level against its cached resolutions, updates its config and the driver's CPI |
| `BC` | Connection status (0 or 1) | Tells the interface; on a new connection, rewrites the cached settings |
| `12` | Battery | Tells the interface |

## 4. Prime wired

| Op | API | Read |
|----|-----|------|
| `01 00` | `reset` | |
| `11` | `direct_write` | |
| `12` | `clear_direct_write`, `reset_all_illumination` | |
| `59 00` | `save_to_flash` | |
| `5D` | `polling_rate` | `DD` |
| `5F` | `led_brightness` | `DF` |
| `60` | `lighting_gradients` | |
| `61` | `batch_resolution` | `E1` |
| `62` | `lighting_config` | |
| `6C` | `lighting_enable` | `EC` |
| `90 00` | `fw_version_mouse` | |
| `9B` | `sensor_unlock_status` | |
| | `read_button_mappings` | `DB` |

Prime Wireless (`prime_wireless_shared.lisp`) speaks the modern protocol, but reads its resolutions back with
`E1`, the Prime wired read.

## 5. Aerox 3 Wireless Gen 2

The modern set with the receiver mask, plus:

| Op | API | Read |
|----|-----|------|
| `15` | `wireless_stability` | `95` |
| `16` | `scroll_jump` | `96` |
| `17 00` / `17 01` / `17 02` | `mouse_rotation` / `acceleration` / `angle_snapping` | `97 00` / `97 01` / `97 02` |
| `28` | `high_efficiency_mode` | `A8` |
| `2B` | `polling_rate` (4 bytes here) | `AB` |
| `2D` | `batch_xy_resolution` (29 bytes: X and Y per level) | |
| `91 05` | `restore_factory_default` | |
| | `read_lighting_settings` | `A3 00` |
| | `read_button_mappings` | `AA` |
| | `read_color_spin` | `BE` |

## 6. Sensei / Rival Pro

The newest set (`sensei_rival_pro_shared.lisp`, base station `1880`, receiver `1882`). Command numbers do not
follow the modern table:

| Op | API | Read |
|----|-----|------|
| `09` | `save_to_flash` | |
| `16` | `scroll_jump` | `96` |
| `17` | `engine_settings` | `97` |
| `18` | `motion_sync` | `98` |
| `19 00` | `high_efficiency_mode` | `99` |
| `1A` | `lan_mode` | `9A` |
| `1B` | `max_performance` | `9B` |
| `1C` | `click_response` | `9C` |
| `25` | `led_indicator` | `A5` |
| `29` | `sleep_timer` | `A9` |
| `2A` | `button_mappings` | `AA` |
| `2C` | `polling_rate` | |
| `2D` | `batch_polling_and_report_rate` | |
| `34` | `batch_xy_resolution` (34 bytes) | |
| `3D` | `fallback_mode` | |
| `90 00` | `fw_versions` | |
| `92` | | `read_battery_status` |
| `BC` | | `connection_status` |
| `C3` / `C4` | | `read_color_spin` / `read_device_model` |
| `FD` | `factory_reset` | |

The polling values are listed in the file (`translate_polling_and_report_rate_to_ui`): 0 = 8000 Hz,
1 = 4000, 2 = 2000, 3 = 1000, 4 = 500, 5 = 250, 6 = 125.

## 7. The classic protocols

**Classic** (`rival_base`, `rival-100`, `sensei-raw_base`, `kinzu-v3-mouse_base`, `sensei-wireless_base`,
`rival-500`, `rival-600`, `rival-700`):

| Op | Meaning | Notes |
|----|---------|-------|
| `01 00` | Reset | |
| `03 01` / `03 02` | CPI 1 / CPI 2 | Rival 500/600/700: `03 00 01` |
| `04 00` | Polling rate | |
| `05` / `07` / `08` | Colour, pulsation, colour per element | The numbers move between models: Rival 100 colours with `05 00`, Rival 300 with `08 01` (logo) and `08 02` (wheel), Sensei Wireless adds `03` (base) |
| `09 00` | Save to flash | |
| `0A`–`0E` | Sensei Wireless: sleep timer, exact lift, sensor rest, smart illumination | |
| `10 00` | Firmware version | |
| `16 00` | Active CPI level | |
| `27 00` | Rival 600: per-zone colours | |
| `31 00` / `33 00` | Buttons / wheel | |
| `40 00` / `41 00` | Sensei Wireless: charge / radio status | |
| `51 00` | Rival 700: OLED | |
| `59` | Rival 500/700: vibration (tactile alerts) | |
| `60 00`, `96 00` | Rival 600/700: sensor choice, lift-off distance | |

**Rival 3** (`1824`) reuses the low numbers in its own order: `03 00 01` resolution, `04` polling, `05` colour,
`06` pulsation, `07` buttons, `08` debounce, `09` save, `0A` all colours, `0B` all resolutions, `10` firmware,
`13` resolution level, reads `16`, `18`, `1B`.

**310 line** (`rival-310`): `01 00` reset, `07 00` colours, `08 00` clear, `31 00` buttons, `33 00` wheel,
`53 00 01` / `53 00 02` CPI 1 / 2, `54 00` polling, `59` save, `5A` / `5B` logo, `90 00` firmware, `92 00` CPI
level.

**Rival 3 Wireless** (`rival-3-wireless.lisp`; the Rival 650 Wireless file defines the same op names and numbers) names its ops in the file: `01` reset, `03` / `05` / `08` flash
buffer access / load / erase, `09` save (`49` for the receiver), `10` firmware, `13` direct LED, `15` sensor CPI,
`16` CPI level, `17` polling, `19` buttons, `1A` wheel, `1B` reset profile, `1E` debounce, `1F` brightness, `2B`
power mode, `31` pairing; reads add `0x80`, the receiver `0x40`. Pacing is slow: 30 ms between commands, 1 s
after a deploy.

## 8. Facts that differ from common assumptions

- "SteelSeries mouse protocol" means at least eight command sets. The same op number means different things
  across them: `11` is save on the modern mice and colours on the Prime; `2D` is resolution on the modern mice
  and polling plus report rate on the Sensei / Rival Pro; `34` is resolution on the Rival 3 (v2) and Sensei /
  Rival Pro only.
- Through a receiver, every write command gets `0x40`; the receiver answers some reads itself (`BC`, `BB`)
  without the mask.
- A mouse resolution byte is not CPI / 50: GG keeps a table.
- GG does not trust a wireless mouse to keep its settings: it rewrites them on reconnection, and only rewrites
  the polling rate on firmware "that doesn't reset every time".
- The Aerox 3 specification has a misplaced parenthesis in the answer of `default_lighting_enabled`: the
  `command_read_back` and `err_val` fields sit inside the `report_id` field's options, so the answer GG decodes
  is one byte long. (**Spec**; what GG makes of it at run time is **Unknown**.)
