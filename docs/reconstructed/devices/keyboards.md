# Keyboards

How GG 125 drives SteelSeries keyboards. Read [The engine](../engine.md) first: it explains structs, APIs,
transports and the JSON dispatch this page relies on. Every byte below is **Spec** unless marked otherwise;
report id `00` is the first byte of every frame.

## 1. The families

GG's keyboard specifications fall into a few families. Each family is one shared block (`includable`), and a
model's own file adds its ids, firmware range and tables.

| Family | Shared block | Models (PID; the bootloader is PID + 1) |
|--------|--------------|------------------------------------------|
| **A. Apex legacy** ("macho" in GG's helper names) | `base_apex_legacy` | Apex Pro `1610`, Apex 7 `1612`, Apex Pro TKL `1614`, Apex 7 TKL `1618`, Apex 5 `161C`, **Apex Pro Gen 3 `1640`**, Apex 5 (2024) `1650`, Apex 7 (2024) `1652` |
| A + Hall-effect add-on | `base_apex_pro` (after `base_apex_legacy`) | Apex Pro `1610`, Apex Pro TKL `1614`, Apex Pro Gen 3 `1640` |
| **B. Apex 2022, wired** | `base_apex_2022_wired` | Apex Pro Mini `161E`, Apex 9 Mini `1620`, Apex Pro TKL (2023) `1628`, Apex 9 TKL `1634`, Apex Pro TKL Gen 3 `1642`, Apex Pro Mini Gen 3 `1648`, Apex Pro TKL Gen 3 Cyberpunk `1660`, Apex Pro TKL Gen 3 Steel `1662` |
| **C. Apex 2022, wireless** | `base_apex_2022_wireless` | Apex Pro Mini Wireless (`1624` receiver, `1626` cable, `0111:1626` Bluetooth), Apex Pro TKL Wireless (2023) (`1630`, `1632`, `0111:1632`), Apex Pro TKL Wireless Gen 3 (`1644`, `1646`, `0111:1646`) |
| **D. Zone lighting** | `linear-lighting-device` | Apex 150 `1616`, Apex 3 `161A`, Apex 3 TKL `1622` |
| **E. Older** | various (`apex-raw`, `apex`, `apex-mech`, `apex-m400`, `apex-m750`, `standard-boilerplate`) | Apex Raw `1200`, Apex `1202`, Apex 350 `1206`, Apex 300 `1208`, Apex M800 `1600`, M500 `1607`, M400 `160C`, Apex 100 `160E`, M650 `0615`, M750 `0616`, M750 TKL `0617`, and their editions |

The full list, with editions and the bootloader ids, is in `REA/gg-125/index/devices.md` (family "keyboard").

Two kinds of lighting block cut across the families: `individually-lit-keyboard` (per-key, families A–C and the
M750/M800) and `linear-lighting-device` (zones, family D). The TKL and Mini layouts of families B and C come
from `base_apex_2022_tkl_layout_lighting(_with_oled)`, `base_apex_2022_mini_layout_lighting` and
`base_apex_2024_tkl_layout_lighting_with_oled`.

## 2. Family A — Apex legacy

### 2.1 Commands

Live commands (HID, report id 0). "Out 65" is a 65-byte output report; "Feat 643" a 643-byte feature report.

| Command | Bytes | Report | API | What it does |
|---------|-------|--------|-----|--------------|
| `1A` | `00 1A en` | Out 65 | `rapid_tap_enable` | Rapid Tap on/off |
| `24` | `00 24 level` | Out 65 | `brightness` | Lighting brightness |
| `3A` | `00 3A n {hid r g b}×n` | Feat 643 | `direct_write` | Live per-key colours, up to 124 keys in one frame |
| `3B` | `00 3B` | Out 65 | `reset_all_illumination` | Back to the on-board lighting |
| `41` | `00 41 v` | Out 65 | `set_profile_volatile` | Profile changes are volatile (1) or saved (0) |
| `42` | `00 42 v` | Out 65 | `idle_mode_dimmer` | Dim level while idle |
| `4D` | `00 4D bitmap…` | Out 65 | (inside `mappings`) | Which keys have a META action |
| `60` | `00 60 hid` | Out 65 | `meta_toggle_hid` | The key that toggles the META layer |
| `61` | `00 61 …` | Feat 643 | `gamesense_oled_display` | OLED picture from the engine (128×40, column-packed) |
| `63` | `00 63 layer n {hid fn k1 k2 k3 k4}×n` | Feat 643 | `mappings` | Live key bindings; layer 0 normal, 1 META, 2 second actuation (Apex Pro) |
| `65` | `00 65 …` | Feat 643 | `oled_display` | OLED picture |
| `66` | `00 66 v` | Out 65 | `oled_brightness` | |
| `67` | `00 67 …` | Out 65 | `oled_screensaver_timeout` | |
| `69` | `00 69` | Out 65 | `disable_gamesense_oled` | Give the screen back to the keyboard |
| `6A` | `00 6A` | Out 65 | `restart_graphics` | |
| `6C` | `00 6C 00 01` / `00 6C 00 00` | Out 65 | `start_driver_mode` / `end_driver_mode` | Driver (software) mode on/off; sent in `custom-init` |
| `6D` | `00 6D …` | Out 65 | `idle_timeout` | |
| `6E` | `00 6E v` | Out 65 | `enter_exit_idle` | |
| `71` | `00 71 off16 len16 data` | Feat 643 | (inside `mappings`) | Macro data, in 4-byte events |
| `74` / `F4` | `00 74 layout region` / read `00 F4` | Out 65 | `layout` | Keyboard layout and region (write; the read swaps byte 1 for `F4`, answer `00 layout region`) |
| `89` | `00 89 slot` (1–5), then 250 ms | Out 65 | `load_profile` | Run an on-board profile |
| `90` | `00 90 00` / `00 90 01` | Out 65 | `fw_version_kb` / `fw_version_led` | Firmware of the keyboard MCU / the lighting MCU, as text |
| `E3` | `00 E3 layer n {hid 0 0 0 0 0}×n` | Feat 643 | `read_button_mappings` | Read the live bindings back |

Layout and region ids. The `layout` struct allows layout ids 0–4; the per-layout key coordinates in
`base_apex_legacy` are given for layout 0 (US/ANSI), 1 (ISO), 2 (Korea: "Same as US, possibly doesn't exist")
and 3 (Japan). Regions, from `prism-sync-transform-layout-and-region-id-to-region` (**Spec**), differ between the
families:

| Region id | Family A (`base_apex_legacy`) | Family B (`base_apex_2022_wired`) |
|-----------|------------------------------|-----------------------------------|
| 1 | US | US |
| 3 | UK | UK |
| 4 | Germany | Germany |
| 6 | France | France |
| 8 | Nordic | — |
| 10 | Russia | Nordic |
| 12 | Korea | — |
| 13 | Japan | Japan |
| 15 | Thai | — |
| 19 | Taiwan | — |
| 20 | Turkish (uses layout 1) | Turkish |

Any other id falls back to US.

**Spec + capture**: the owner's captures show `74 01 03` written by GG after a save when GG's layout setting was
UK English, and `74 00 01` after setting it to US.

### 2.2 Start-up

`custom-init` (**Spec**, `base_apex_legacy.lisp`):

1. Read the firmware version (`00 90 00`), up to ten tries ("after a fw update sometimes the first couple tries
   don't work").
2. Compare it with `required-fw-range` (`>=3.8.12`) and pick the on-board profile **schema** from it.
3. Read the layout (`00 F4`) and cache it.
4. If the firmware is supported, send `start_driver_mode` (`00 6C 00 01`).

### 2.3 On-board profiles

The keyboard keeps five configs. Each is two files in the keyboard's flash file system:

| File | Id | Content |
|------|----|---------|
| Profile | `0x0201` + slot (0–4) | Name, bindings, META layer, OLED picture, macros, Hall-effect settings, GUID, CRC |
| Lighting | `0x0301` + slot | The lighting config |

**Writing a profile** (`write_onboard_profile_N`):

```
pacing 1 ms, timeout 5000 ms
00 88 00 <file16>                  erase the file           (Out 65, answered)
pacing 1 ms, timeout back to normal
repeat profile_size / 1024 times (0xA000 / 1024 = 40):
    00 03 00 <0000>  <0200> <512 bytes>   write the first half into the buffer   (Feat 643)
    00 03 00 <0200>  <0200> <512 bytes>   write the second half                  (Feat 643)
    00 05 00 <file16> <offset32> <0400>   push the 1024-byte buffer into the file (Out 65, answered)
00 EB <slot + 1>                   validate the profile    (Out 65, answered)
pacing back to normal
```

The image is the struct without its leading `id` byte: the profile, its CRC, then zeros up to `0xA000` bytes.
The CRC is `stm32-crc` over everything before the CRC field (**Spec**, `write_onboard_profile_0`).

**Reading a profile** (`read_onboard_profile_N`): for each 1 KiB, `00 85 00 <file16> <offset32> <0400>` (pull the
file into the buffer), then two `00 83 00 <offset16> <0200>` (read the halves, Feat 643). Only the chunks that
hold the profile are read, not the whole 40 KiB.

**Running a profile**: `00 89 <slot + 1>`, then 250 ms.

**Spec + capture**: this whole sequence — `88`, the paired `03`, `05`, `EB`, the 0x0201+slot / 0x0301+slot files,
`89` — is what the owner captured from GG on the Apex Pro Gen 3 and on an Apex 7, byte for byte.

**Writing a whole config.** `write-onboard-profile` turns GG's config into the profile struct
(`convert-config-to-onboard`), writes it with `write_onboard_profile_<slot>`, then writes the lighting with
`write_onboard_lighting_<slot>` (same `88`/`03`/`05` sequence on file `0x0301` + slot, no `EB`). It does nothing
when the firmware is not supported. While converting, GG always sets the OLED illumination option to `0x02`
("software"), the META key colour to `FF 20 00`, the disabled-Windows-key colour to `20 70 FF`, the lock keys to
Num, Caps and Scroll Lock (`53 39 47`) and the Windows key to `E3`.

### 2.4 The profile schema

The profile layout changed with the firmware. GG reads the keyboard's firmware and picks the schema
(`get-schema-version-from-fw-version`):

| Keyboard firmware | Schema | Note |
|-------------------|--------|------|
| below 4.3.0, and every non-Pro model | `0x000A` | `base_apex_legacy` |
| ≥ 4.3.0 | `0x000B` | Second actuation (Apex Pro) |
| ≥ 4.6.1 | `0x000C` | Rapid Trigger; same struct as B |
| ≥ 4.8.0 | `0x000D` | |
| ≥ 4.15.6 | `0x000E` | |
| ≥ 4.16.0 | `0x000F` | The Apex Pro Gen 3 on firmware 4.16.8 |

(**Spec**, `base_apex_pro.lisp`.) The schema is the first `uint16` of the file.

**Schema `0x000F` as the Apex Pro Gen 3 sees it.** Offsets inside the file (the struct's `id` byte is not
stored), from `tools/device_struct.py apex_pro_2024 profile_all_settings_schema_f_struct --fs`:

| Offset | Size | Field | Checked against |
|--------|------|-------|-----------------|
| 0 | 2 | `schema` (`0x000F`) | capture |
| 2 | 24 | `name` | |
| 26 | 1 | NUL | |
| 27 | 57 | `lighting_profile` | |
| 84 | 1 | `meta_toggle_hid` | |
| 85 | 640 | `button_mappings`: 128 × {function, code ×4} | capture |
| 725 | 350 | `button_second_actuation_mappings`: 70 × 5 | capture |
| 1075 | 10 | `wheel_mappings` | |
| 1085 | 640 | `button_meta_mappings` | capture |
| 1725 | 10 | `wheel_meta_mappings` | |
| 1735 | 640 | `oled_pixels` | |
| 2375 | 70 | `sensitivity_h`: actuation point, high byte of the pair | capture |
| 2445 | 70 | `sensitivity_l` | capture |
| 2515 | 1 | `is_per_key_hall_sens` | capture |
| 2516 | 1 | `global_hall_sens_percent` | |
| 2517 | 70 | `second_actuation_sensitivity_h` | capture |
| 2587 | 70 | `second_actuation_sensitivity_l` | capture |
| 2657 | 70 | `release_mode` (0 off, 2 Rapid Trigger) | capture |
| 2727 | 70 | `adaptive_trigger_sensitivity_distance` | |
| 2797 | 4 | `protection_mode_duration` | |
| 2801 | 70 | `protection_mode_sensitivity` | |
| 2871 | 16 | `protection_mode_enabled_bitmask` | |
| 2887 | 1 | `rapid_tap_enable` | |
| 2888 | 50 | `rapid_tap_pairs`: 10 × 5 | |
| 2938 | 9600 | `macro_data` | |
| 12538 | 16 | `guid` | |
| 12554 | 2 | padding | |
| 12556 | 4 | `crc` | firmware |

**Spec + capture + firmware.** Every offset marked "capture" is one the owner's captures of GG changed exactly
there. The CRC offset 12556 (`0x310C`) is the word the keyboard's firmware loader compares, over the `0xC43`
words before it (`0xC43 × 4 = 12556`). Three independent sources agree on this layout.

**Binding entries.** A binding is five bytes: a function byte and four codes. The slot of a key in
`button_mappings` is not its HID code: `device-offset-lookup-table` maps HID code → slot (for example `E5`, right
Shift, → 108), and `255` means the key has no slot. The 70-entry Hall-effect arrays use another order, the
analog key order of `device-analog-hid-codes`.

Function bytes (**Spec**, `key_mapping` in `base_apex_legacy`, which lists them with comments):

| Function | Meaning | | Function | Meaning |
|----------|---------|-|----------|---------|
| `00` | Button off | | `31` / `32` | Wheel up / down |
| `01`–`08` | Mouse buttons 1–8 | | `33` / `34` | Horizontal scroll left / right |
| `30` | CPI | | `51` | Key combination (a keyboard key) |
| `61` | Media key | | `62` | META |
| `71` | Macro | | | |

**Spec + capture**: `51` and `61` are what GG wrote in the owner's captures, with the key or consumer code in
the first code byte.

### 2.5 Apex Pro: live Hall-effect commands

`base_apex_pro` adds commands that change the analog keys at once, without writing a profile. Each carries
`0x47` = 71 entries, one per analog key, in HID order:

| Command | Bytes | Report | API |
|---------|-------|--------|-----|
| `31` | `00 31 47 {hid H L}×71` | Feat 643 | `hall_thresholds`: actuation point |
| `32` | `00 32 47 {hid mode}×71` | Feat 643 | `release_mode`: Rapid Trigger off/on |
| `33` | `00 33 02 47 {hid H L}×71` | Feat 643 | `second_actuation_thresholds`: second point (`FF FF` = off) |
| `34` | `00 34 47 {hid v}×71` | Feat 643 | `rapid_trigger_sensitivity` |
| `35` | `00 35 47 {hid v}×71` | Feat 643 | `protection_mode` |
| `63 02` / `E3 02` | as `63` / `E3`, layer 2 | Feat 643 | second-actuation bindings, live |

**Spec + capture**: `31 47`, `32 47` and `33 02` are what GG sent while the owner moved the sliders; GG then also
rewrote the profile file, and the keyboard keeps the profile value after a deploy without needing `31`.

**Actuation table.** `hall-thresholds-to-actuation-alist` in `apex_pro_2024.lisp` lists 40 pairs, one per
0.1 mm from 0.1 to 4.0 mm. The pairs are written `(L H)`:

```
0.1 (5 5)   0.2 (4 5)   0.3 (5 6)   0.4 (6 8)   0.5 (8 10)  0.6 (10 12) 0.7 (12 14) 0.8 (14 16) 0.9 (16 18) 1.0 (18 21)
1.1 (20 23) 1.2 (23 26) 1.3 (25 28) 1.4 (28 31) 1.5 (31 34) 1.6 (34 38) 1.7 (38 42) 1.8 (42 46) 1.9 (46 50) 2.0 (50 55)
2.1 (55 60) 2.2 (60 65) 2.3 (65 71) 2.4 (71 77) 2.5 (77 84) 2.6 (84 91) 2.7 (91 99) 2.8 (99 108) 2.9 (108 118) 3.0 (118 128)
3.1 (128 134) 3.2 (139 151) 3.3 (152 165) 3.4 (165 180) 3.5 (184 188) 3.6 (192 197) 3.7 (201 206) 3.8 (197 215) 3.9 (199 215) 4.0 (201 215)
```

**Spec + capture**: every pair equals the (H, L) values the owner captured, with H and L swapped back (1.8 mm is
H 46, L 42; 4.0 mm is H 215, L 201). The table is specific to this model: the Apex Pro TKL Gen 3 has its own
(`apex_pro_tkl_2024.lisp`, 0.1 mm = (4 4), 4.0 mm = (213 219)). A second table, `global-percentage-lookup`
(20 entries), maps the keyboard's own 20 on-board levels; GG's source says to keep it in sync with
`baseMmPrecisionActuationMapping` in its frontend.

### 2.6 Events from the keyboard

The Apex Pro Gen 3 reports on the `0xFFC1` collection (`sync-interface 0xffc1 0x0001 4`). Byte 1 is the profile
+ 1, byte 2 the setting, then data (**Spec**, `translate_sync_data`):

| Setting | Meaning | What GG does |
|---------|---------|--------------|
| `02` | Macro event (2 = assigned, 4 = deleted) | Reads macros and all binding layers back, hands them to its core |
| `03` | Current profile changed | Switches its own config to the one mapped to that slot |
| `04` | Built-in illumination chosen | Updates its config's lighting; a pack also sets the idle timeout to never |
| `06` | Profile saved | Reconnects the device |
| `0D` | Idle timeout changed | Updates its config |
| `13` | Rapid Tap toggled | Updates its config |
| `05`, `0F`, `10` | Actuation, release mode, new actuation | Handled in `base_apex_pro` |
| `01`, `07`–`0C` | Brightness, profile key, favourites, timeout, OLED brightness, lock keys, factory reset | Ignored |

### 2.7 The Apex Pro Gen 3 file itself

On top of the family, `apex_pro_2024.lisp` adds (**Spec**):

- firmware `4.16.8/4.16.8` (keyboard / lighting MCU);
- `has-second-actuation-layer`, and HID code 255 ignored for bindings;
- the 40-level actuation table above;
- 113 lighting zones, including `251`, the play/pause button over the numpad (the matrix uses `0xFB` for it);
- the per-key coordinates GG's lighting engine (Prism Sync) uses to draw effects across the board;
- the OLED: System Monitor pictures go out as `{gamesense_oled_display: {data: …}}` (command `61`) from a
  640-byte, 128×40 picture, and `{disable_gamesense_oled: {}}` (command `69`) gives the screen back;
- the bootloader `1641`, which accepts only full flashes (`fw_update_full_flash`), with a 1 MiB file system.

## 3. Family B — Apex 2022, wired

The keyboards launched from 2022 share a firmware design with different command numbers and a simpler file
transfer.

### 3.1 Report sizes

The feature report size is per model: 513 bytes (Apex Pro Mini, Apex 9 Mini, Apex 9 TKL) or 645 bytes
(Apex Pro TKL 2023, and through it the Gen 3, Cyberpunk and Steel TKLs). Output and input reports are 65.

### 3.2 Commands

| Command | Bytes | Report | API |
|---------|-------|--------|-----|
| `34` | `00 34 v` | Out 65 | `set_profile_volatile` |
| `35` | `00 35 hid` | Out 65 | `meta_toggle_hid` |
| `36` | `00 36 layer n {hid fn k1 k2 k3 k4}×n` | Feature | `mappings`: live key bindings (layer 0, 1 META, 2 second actuation) |
| `37` | `00 37 off16 len16 data` | Feature | inside `mappings`: macro data |
| `3C` | `00 3C bitmap…` | Out 65 | inside `mappings`: which keys have a META action |
| `B6` | `00 B6 layer n …` | Feature | `read_button_mappings`: read the live bindings back |
| `40` | `00 40 n {hid r g b}×n` | Feature | `direct_write`: live per-key colours |
| `41` | `00 41` | Out 65 | `clear_direct_write` |
| `75` | `00 75 region` | Out 65 | `write_region_id`: writes flash every time; GG only sends it on a real change |
| `90` | `00 90 00` | Out 65 | `fw_version`; answer `00 90 err text…` |
| `B2` | `00 B2 slot` (0–4) | Out 65 | `load_profile` |
| `F2` | `00 F2` | Out 65 | `read_layout`; answer `00 F2 err layout` |
| `F5` | `00 F5` | Out 65 | `read_region`; answer `00 F5 err region` |

On the TKL models with a screen (`apex_pro_tkl_2022.lisp`, reached by `1628`, `1642`, `1660`, `1662`):

| Command | Bytes | API |
|---------|-------|-----|
| `1F 81` | `00 1F 81 …` | `oled_direct_write` |
| `1F 82` | `00 1F 82` | `oled_reset_direct_write` |
| `38 61` | `00 38 61 …` | `hall_thresholds`, `second_actuation_thresholds` |
| `38 62` | `00 38 62 …` | `release_mode` |
| `38 65` | `00 38 65 …` | `rapid_trigger_sensitivity` |
| `38 83 00` | `00 38 83 00 …` | `oled_display` |

**Start-up** (`base_apex_2022_wired`): read the region (`F5`); if it is 0 or 255, read the layout (`F2`), derive a
region from it, and write it back after start-up. No `0x4B` and no driver-mode command is sent by these files.

### 3.3 On-board profiles

| Step | Bytes | Report |
|------|-------|--------|
| Erase | `00 02 01 <file>` (timeout 5000 ms) | Out 65, answered |
| Write, per 512 bytes | `00 03 01 <file> <size16> <offset32> <data>` | Feature |
| Validate | `00 B1 <slot>` | Out 65, answered |
| Read, per 512 bytes | `00 83 01 <file> <size16> <offset32>` | Feature |
| Run | `00 B2 <slot>` | Out 65 |

The profile file id is `0x80` + slot. The image is padded with `FF` (family A pads with `00`), and the CRC is
the same `stm32-crc` over the struct without its id. Each write carries its own offset, so there is no separate
push step. Schemas are numbered per device (`device_schema_N`), picked from the firmware: on the Apex Pro TKL
2023, ≥ 1.14.0 → 6, ≥ 1.17.6 → 7, ≥ 1.19.0 → 8, below → 5; the TKL Gen 3 moves schema 7 to ≥ 1.17.0.

## 4. Family C — Apex 2022, wireless

Same ideas as family B, other numbers, plus the radio. Command bytes are built as `op | mask`, where the mask is
`0x40` through the 2.4 GHz receiver and `0x00` over the cable or Bluetooth (`device-identifier-mask` in each
model file). Over Bluetooth the report id is `4` and the vendor id is `0x0111`.

| Op | API | Op | API |
|----|-----|----|-----|
| `11` | `save_global_device_settings` | `2F` | `hall_thresholds`, `second_actuation_thresholds` |
| `13` | `load_profile` | `36` | `release_mode` |
| `17` | `rapid_tap_enable` | `37` | `rapid_trigger_sensitivity` |
| `18` | `rapid_tap_pairs` | `92` | `read_battery_status` |
| `1C` | `write_region_id` | `9C` | `read_region` |
| `20` | `lighting_config` | `A0` | `read_lighting_config` |
| `21` | `direct_write` (live colours) | `A9` | `read_power_saving` |
| `22` | `clear_direct_write` | `AA` | `read_button_mappings` (not tunnelled) |
| `28` | `set_profile_volatile` | `B4` | `read_layout` |
| `29` | `power_saving` | `BC` | `read_connection_status` (not tunnelled) |
| `2A` | `meta_toggle_hid` | | |

So the live colour frame is `00 61 …` through the receiver and `00 21 …` over the cable. The feature report is
642 bytes. "Not tunnelled" reads are answered by the receiver itself and never get the mask.

## 5. Family D — zone lighting (Apex 3, Apex 3 TKL, Apex 150)

No on-board profiles and no per-key lighting. Two command sets:

**Apex 3 and Apex 150** (33-byte output reports): `00 01 00` reset, `00 04 00` polling rate, `00 05 00` / `00 0A 00`
colour or brightness (the two models swap them), `00 06 00` effect, `00 09 00` save to flash, `00 0B 00` all
LED colours, `00 10 00` firmware version, `00 03 00 00 01` driver mode (Apex 3).

**Apex 3 TKL** (65-byte output reports, `apex_3_tkl.lisp`):

| Bytes | API |
|-------|-----|
| `00 21 mask {r g b}×8` | `direct_write`: 8 zones, `mask` selects them (`FF` = all) |
| `00 22 FF` | `reset_all_illumination` |
| `00 23 level` / read `00 A3` | `global_brightness` / `global_brightness_read` |
| `00 6C 00 01 01` / `00 6C 00 00 00` | `start_driver_mode` / `end_driver_mode` |
| `00 90 00` | `fw_version` |

At start-up GG sends `start_driver_mode` ("driver mode must be enabled for the key combos (brightness/macro) to
be sent to engine"), reads the brightness and writes it back after start-up; at shutdown it sends
`end_driver_mode` and resets the lighting.

## 6. Family E — older keyboards

The keyboards before the Apex Pro (2019). No on-board profiles. Four command sets (**Spec**):

| Set | Models (PID) | Frame | Report |
|-----|--------------|-------|--------|
| **Classic** | Apex RAW `1200`, Apex `1202`, Apex 350 `1206`, Apex 300 `1208`, Guild Wars 2 `1204`, HP Omen Apex 350 `120A` | `00 op 00 …` | 33-byte output reports |
| **Classic small** | Apex M400 `160C`, M500 `1607` (+ editions), Apex 100 `160E` | `00 op 00 …` | 33-byte output reports |
| **M800** | Apex M800 `1600` (`apex-mech`), Dota 2 editions `1603`/`1605` | `00 op 00 …` | 33-byte output reports, 515-byte feature reports for per-key colour |
| **M750 / M650** | Apex M750 `0616`, M750 TKL `0617` (+ PUBG `0619`), Apex M650 `0615` | 7-byte header, then data | 513-byte feature reports (M650: 65) |

**Classic.** `02` Apex mode, `04` polling rate, `05` brightness, `06` region / layout id, `07` all zones,
`08 0z` colour of zone `z` (5 zones on the Apex `1202`), `09 00` save, `10 00` firmware, `17` read the current
zones. The Apex RAW (one colour) moves brightness to `05 01`.

**Classic small.** The same low numbers: `01` reset, `04` polling, `05` brightness, `06` region, `07` pulsation,
`09` save, `10` firmware. The Apex 150 (family D by its lighting) speaks this set too, plus `06` colour effect and
`0A` / `0B` zone colours. The Apex 100 and 150
are Holtek-based (firmware update `HOLTEKFW`).

**M800** (`apex-mech.lisp`): `06` layout, `09` save, `0B` lock-key lighting, `0C` per-key direct write (feature
report), `0D` button mappings / reset lighting mode, `0E` idle time and key illumination blocks, `0F` lock-key
lighting on/off, `10` firmware, `16` read layout, `29` hint mode, `30` all illumination, `31` reset illumination,
`40` lighting reset, `47` single-colour direct write, `52` key blink.

**M750 / M650.** Every frame starts with a header (`apex-m750.lisp`):

| Byte | Field |
|------|-------|
| 0 | report id `00` |
| 1 | status (`00` sent; `02` in an answer) |
| 2 | packet id |
| 3–4 | data size (one byte `reserved` + one byte `data_size` in short frames; high and low byte in `custom_led_raw`) |
| 5 | command class |
| 6 | command id |

| Class / id | API | Data |
|------------|-----|------|
| `00 81` | `fw_version` (read) | |
| `00 03` | `debounce_time` | |
| `00 04` | `polling_rate` | level |
| `00 85` | `region_layout_id` (read) | |
| `01 00` | `led_effect` | |
| `01 01` | `back_light`, `write_all_illumination` | |
| `01 02` | `brightness` | |
| `01 03` | `custom_led`, `custom_led_raw` | `06 16` (6 rows, 22 columns), then 6 × 22 × 3 colour bytes |
| `01 04`, `01 05`, `01 06` | input LED effect, backlight, brightness | |

`custom_led_raw` is `00 00 00 01 8E 01 03 06 16` + 396 bytes: `01 8E` is the data size, 0x18E = 398 = 2 + 396.
Which key sits in which of the 132 grid positions is in the file: `nonvariant-hid-to-offset-list` (keys the
same on every layout, e.g. HID `0x04` (A) → position 45) and `variant-hid-to-offset-list` (per layout id: US,
and the others), merged by `hid-to-offsets`. At lighting start GG sends `input_led_custom_effect` once, then a
full `custom_led_raw` frame; every later frame is the cached grid with the changed keys merged in. The M750 TKL
has its own lists (`apex-m750-tkl.lisp`).

## 7. Facts that differ from common assumptions

Each is **Spec** unless marked.

- The Apex Pro TKL Gen 3 (`1642`) is not a family A keyboard: it includes the Apex Pro TKL 2023 file and speaks
  family B (`40` colour frame, 645-byte feature reports, `B2` to run a profile). GG sends it no `4B`.
- The wireless keyboards' colour command depends on the connection: `61` through the receiver, `21` over the
  cable.
- Family A's live colour frame `3A` holds at most 124 keys; family B's `40` holds the model's key count.
- Family A runs a profile with slot + 1 (`89 01`–`89 05`); family B with the slot itself (`B2 00`–`B2 04`).
- Family A writes a profile through a 1 KiB buffer (`03`, `03`, `05`) and validates with `EB`; family B writes
  each 512 bytes in place and validates with `B1`.
- The Apex 3 TKL needs driver mode for its key combos to reach GG.
- On the Apex Pro Gen 3 the Windows key (`E3`) has an entry in the actuation arrays (it is in
  `device-analog-hid-codes`), but in the owner's captures GG never changed that entry: it set the key's point
  live with `31` only, while it did store `E3`'s second actuation point. The specification explains it: when GG
  turns a configuration into the on-board file it overwrites the left Windows key's first point with a constant,
  `h = 0x3F`, `l = 0x3A`, whatever the configuration says ("add constant value for left windows key",
  `base_apex_pro.lisp`, lines 706-709). (**Spec + capture**.)
