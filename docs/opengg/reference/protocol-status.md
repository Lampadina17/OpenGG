# Protocol status

Source of truth for every HID command OpenGG implements. The tables below record what is
confirmed on hardware, what is experimental, and what is a placeholder. Per-device
support is summarized in [Supported devices](supported-devices.md); raw captures and
layout notes are in [the development notes](../development/README.md).

Never upgrade a status without the evidence it names.

## Status table

| Status | Meaning | Doc label |
|--------|---------|-----------|
| Confirmed | Tested on real hardware | (none) |
| Byte-exact with GG | Equal, byte for byte, to what GG wrote in a USB capture of the same change | (none) |
| Matches GG's specification | The frame GG's device specification defines for that PID; not run on hardware | `[EXPERIMENTAL]` |
| Experimental | Reverse-engineered from another source, untested | `[EXPERIMENTAL]` |
| Placeholder | Code exists, actual command unknown | `[PLACEHOLDER]` |

The per-PID result of the comparison with GG's specifications is in [Supported devices](supported-devices.md).

## Apex Pro Gen 3 (2024, `0x1640`): on-board edits

Firmware 4.16.8. Each edit changes only the bytes below and the CRC at `0x310C` of the config it writes; the
written config is never the one running, and it is read back twice. All are **confirmed** on hardware and
**byte-exact with GG** (tests in `src/devices/keyboards/apex_pro/gen3/editor.rs`).

| Edit | Bytes of the config (schema `0x000F`) | Evidence |
|------|---------------------------------------|----------|
| Key binding | the key's code in the binding table | `rshift-prntscr.pcapng`; tested 2026-12-05 |
| META binding | entry at `1085 + 5 × slot`: function `0x51` key, `0x61` media, `0x00` cleared; bit of the key in the map at 42 | `metabindingset` / `metabindingreset.pcapng` |
| Actuation point | step pair at `2375 + i` / `2445 + i` (`i` = analog index), GG's 40 steps | `A.pcapng`, `attuazione.pcapng`; tested 2026-12-07 |
| Dual action | entry at `725 + 5 × i`: function `0x51` key, `0x61` media; removing clears the function byte only | captures 0–6, D, E |
| Second point | step pair at `2517 + i` / `2587 + i`; `FF FF` = off | captures 0–6, E |
| Rapid Trigger | release mode at `2657 + i`: `02` on, `00` off; GG writes no other value | `RT.pcapng`; tested 2026-12-08 |
| Config switch | GG's deploy `89` | tested 2026-12-05 |

GG also sends the actuation live (`31 47`, `32 47`, `33 02`); OpenGG does not need to: the keyboard applies the
written config. Not yet written: the Rapid Trigger sensitivity (`2727 + i`, 1..40 = 0.1..4.0 mm), Protection
Mode (bitmask at 2871) and Rapid Tap (2887): known from GG's spec, no capture yet.

## Current command code status

| Constant | Code | Status |
|----------|------|--------|
| `CommandCode::PerKeyRgb` | `0x23` | Placeholder (refuted by GG) — no per-key command at `0x23` exists in GG. GG 125's specifications name `0x23` `global_brightness` (`00 23 <level 0..16>` on the Apex 3 TKL); the per-key command of the 2022+ family is `0x40` (see `Apex2023Direct`). Retire this constant, keep `Apex8ZoneBrightnessCommand` |
| `CommandCode::Apex2023Direct` | `0x40` | Experimental — layout confirmed by GG's own shipped device specification (`base_apex_2022_wired`: `00 40 <len> [hid R G B]×n`, HIDFEATURE 645 on `0x1628`, max 91 blocks; GG sends 84 = lighting zone `all` minus `0x32`); one solid-colour frame replayed on `0x1628` (2026-10-14); per-key frame confirmed on hardware 2026-10-21 (lit one key; at that time unlisted keys were sent black because a frame replaces all keys, and a later per-key request now merges onto the last frame opengg saved, `rgb perkey set-key W red` lit W with other keys unaffected, 2026-10-21); software brightness scaling of the frame is **not** a GG command on this family (no brightness HID command exists) and other colours and Linux are untested |
| `CommandCode::Apex2023DirectWireless` / `DirectFrameCommand` | `0x61` | Experimental — **not** an independent packet type: it is the dongle-tunnelled form of `0x21`. GG ORs `device-identifier-mask` (`0x40` on the 2.4 GHz receiver, `0x00` on the peripheral) into the command byte, so the wireless keyboard endpoint uses `0x21` and the receiver `0x21 \| 0x40 = 0x61`. On the wired `0x1628` the byte `0x61` means something else entirely — the actuation threshold command (`00 38 61 <count> <layer> …`). No test record in this repo |
| `GameSenseOledDisplayCommand` / `gamesense_oled_display` | `0x61` (643-byte feature report `00 61 <640>` + padding) | **Confirmed** — Apex Pro 2024 `0x1640`, 2026-11-15: one 643-byte feature report painted the whole 128x40 panel with the icon and the figures of the screener, and the board painted nothing of its own over it. This is the frame of GG's System Monitor (`apex_pro_2024.lisp` → `gamesense_oled_display`, `(chunk HIDFEATURE 643 payload)`). Same byte as `Apex2023DirectWireless`, different report family. Written by `write_screen_gamesense`; the CLI `screen show` and the daemon screen writer both use it |
| OLED of the inherited keyboards (`devices::keyboards::oled`): GG's `gamesense_oled_display` `00 61 <640>` and `disable_gamesense_oled` `69` on the Apex Pro `0x1610`, Apex Pro TKL `0x1614`, Apex 7 TKL `0x1618`, Apex 5 `0x161C`, Apex 5 (2024) `0x1650`; `oled_direct_write` `00 1F 81 <640>` / `oled_reset_direct_write` `00 1F 82` on `0x1628` | `0x61`, `0x69`, `0x1F` | Experimental - the same commands GG 125's specs give those files; confirmed on the Apex Pro 2024 `0x1640` only (`61`, `69`), tested upstream on `0x1628` (`1F 81`/`1F 82`), not run here on the others. Volatile. Driven by the window and the daemon only in unsafe mode and once the user picks an OLED mode for that keyboard (2026-12-09); the `0x1640` keeps its OLED without either. The 2019-era GameSense boards get the `0x1640`'s column-by-column picture, an assumption. The CLI `screen` command reaches the GameSense family only. Apex 7 `0x1612`/`0x1652` (same GG family, no screen write in their class), the wireless TKLs and the 2024 TKLs (column-packed image) are not driven |
| `ScreenBitmapCommand` / `oled_display` | `0x65` (643-byte feature report `00 65 <640>`) | Experimental — the picture of a **profile**: the board paints its own status bar over the first rows. Not replayed on `0x1640`. Statistics must never use it (the first line of text ends under the status bar) |
| `disable_gamesense_oled` | `0x69` | Confirmed — Apex Pro Gen 3 `0x1640`, fw 4.16.8, Windows, 2026-12-08: the OLED page's Off mode and the window's close give the screen back to the keyboard. **Not** a frame confirmation: it switches the GameSense screen off and the board returns to its own picture. Not a commit to send behind each `0x61` frame. GG's engine sends it alone when a GameSense screen ends (`reset-zone-to-background-image`, `schermoreset.pcapng`). It goes out as built (`release_screen_picture`). Until 2026-12-08 the generic `send_raw` put a second `00` in front, and the board read `00`, which is why earlier tests showed nothing. Apex Pro 2024 only |
| `CommandCode::ApexGen1Direct` / `DirectFrameCommand` | `0x3A` | Confirmed on the Apex Pro Gen 3 `0x1640`; `opengg rgb perkey` names its keys through the full-size Apex Pro map without Menu (`0x3A` cannot address 101), tested upstream, not here, on an ISO-DE board (Linux, 2026-11-02; ANSI untested), with the ISO keys `#` (`0x32`) and `ISO\` (`0x64`). Matches GG's specification (`direct_write`, 643-byte feature report) on every `macho` keyboard; on the original Apex Pro `0x1610` untested |
| Legacy keyboard output path (`GenericKeyboard::send_report*`, so `send_raw`) | all (`0x21`/`0x22`/`0x2D`/...) | Experimental — fixed 2026-12-08, ported from upstream (2026-10-25): frames go out as built (`00 <cmd>`), not `00 00 <cmd>`. Every earlier result through this path came from boards that read the command `00`. APPLY (`0x09`) is no longer sent from `GenericKeyboard::initialize()` / `apply()` (a flash save in several GG specs); `0x2D` is refused on `0x1640`; `opengg screen` no longer sends the `00 00 69` that followed its picture (read as `00`); `opengg fuzz` needs `--yes` and skips the known flash commands. Untested on hardware |
| Apex 3 TKL `0x1622`: no APPLY (`0x09`) from `initialize()` / `apply()` | `0x09` (not sent) | Experimental — OpenRGB's 8-zone controller never sends it; suspected cause of issues #173/#257, untested on hardware |
| `CommandCode::Apex2023Direct` on Apex 9 TKL `0x1634` (513-byte report, 112-key table, no `0x4B` init, no firmware poll) | `0x40` | Experimental - community-fork table, untested on hardware |
| `CommandCode::ApexGen1Direct` on Apex 5 `0x161C`, Apex 7 TKL `0x1618` | `0x3A` | Experimental — community-fork table, untested on hardware; the frame matches GG's specification. The Apex 7 `0x1612` and Apex 7 2024 should take it too, but get the generic `21 FF` frame |
| `CommandCode::ApexGen1Direct` on Apex Pro TKL `0x1614` | `0x3A` | Experimental - tested upstream, not here: in Ven0m0's repository, on that repository owner's board, Linux, 2026-12-02, firmware 4.8.1, the same code lit colour, brightness, off, per-key `W`, the ISO keys `#` / `ISO\` (2026-12-03) and a 25 fps wave. The board answers `90 00` with bare NUL-padded ASCII (no `90` echo), which the firmware poll reads as Gen 1 and keeps `0x3A`. Ported 2026-12-08, not run on hardware here; the Gen 3 branch (`4B` + `40` on 1.19.7+ firmware) is untested |
| `CommandCode::ApexGen1Direct` on Apex 5 (2024) `0x1650` | `0x3A` | Experimental - frame shape from a user report upstream (issue #339, Linux, 2026-11-15, US, KBD fw 2.2.3): a hand-built 108-usage `00 3A` feature report lit the board with no init; OpenGG's 112-key frame has not been replayed on hardware. Before 2026-12-08 the board got the generic `21 FF` frame |
| Firmware-picked frame on Apex Pro TKL `0x1614` (`90 00` poll before the first frame; an answer echoing `90` at its start with 1.19.7+ is Gen 3: `0x4B` init, then `0x40` instead of `0x3A`) | `0x90`, `0x4B`, `0x40` | Experimental - OpenRGB `SendInitialization`, via upstream (2026-10-25, refined 2026-12-02); a failed poll or an un-echoed answer keeps the legacy frame. The Gen 3 branch is untested. Upstream also polls the Apex 9 TKL `0x1634`; not ported, because its Gen 3 branch sends the 643-byte `0x4B` init to a 513-byte board |
| `CommandCode::Apex2023Direct` on Apex Pro Mini `0x161E`, Apex Pro Mini (2024) `0x1648` and Apex 9 Mini `0x1620` (513-byte report, 61-key Mini layout, no `0x4B` init, no firmware poll) | `0x40` | Experimental - GG specs `apex_pro_mini`, `apex_pro_mini_2024`, `apex_9_mini`, via upstream (2026-11-11); untested. US layout only (a warning is logged when the board opens). Before 2026-12-08 the two Pro Minis got the generic `21 FF` frame and the Apex 9 Mini the 112-key table |
| Apex Pro TKL (2024) Cyber `0x1660` and Steel `0x1662` (new PIDs, built like `0x1642`: `0x4B` init, then the 643-byte `0x40` frame) | `0x40`, `0x4B` | Experimental - GG specs `apex_pro_tkl_2024_cyber`, `apex_pro_tkl_2024_steel`, via upstream (2026-11-11); untested. GG sizes the report at 645 bytes, so the frame sent differs from the spec as on `0x1642` |
| `CommandCode::Apex3Lighting` (tag `0xF5`) / `Apex3Command`, Apex 3 `0x161A`: `00 0B 00 <RGB x10>` colours, `00 0A 00 <0..=100>` brightness, 33-byte output reports | `0x0B`, `0x0A` | Experimental - GG spec `apex_3`, via upstream (2026-10-25); class `Apex3`, never APPLY (`00 09 00` is `save_to_flash` there), GG's driver-mode frame `00 03 00 00 01` not sent; untested. Before 2026-12-08 the board got the generic `21 FF` frame |
| `CommandCode::ApexMDirect` / `ApexMDirectCommand` (Apex M750 `0x0616`, 513-byte feature report on interface 2) | `0x8E` (byte 4 of header `00 00 00 01 8E 01 03 06 16`) | Matches GG's specification — the frame is byte for byte GG's `custom_led_raw` (`apex-m750.lisp`). GG's header is `report_id status packet_id size_hi size_lo class id`: `01 8E` is the data size (0x18E = 398 = rows, columns and 6 × 22 × 3 colour bytes), and the command is class `01` id `03`, so `0x8E` is not a command byte. The slot-to-key map is in the same file (`nonvariant-hid-to-offset-list`, `variant-hid-to-offset-list` per layout id; HID `0x04` → slot 45); OpenGG does not use it yet and sends solid colour only. Untested on hardware |
| `CommandCode::ApexMEnable` / `ApexMEnableCommand` (Apex M750 three-report enable sequence) | `0x01` (byte 4 of reports 1 and 3 only; no shared leading byte) | Experimental — read with GG's header (`apex-m750.lisp`), report 1 is `region_layout_id` (class `00` id `85`, a layout read), report 2 is GG's `input_led_custom_effect` (`03 01 00 FF`, the frame GG sends before its first `custom_led_raw`), and report 3 is the layout read again with an extra `FF` GG does not send. `0x01` is a data size, not a command. Community fork, untested |
| `Apex8ZoneBrightnessCommand` | `0x23` | Experimental — GG's own specifications name this command `global_brightness`: `00 23 <level 0..16>` on the Apex 3 TKL (the range matches `MAX_LEVEL`). The wired Aerox 3, Rival 5 and Prime Mini use the same byte with `0..100`. The "Apex 3 TKL brightness" naming comes from OpenRGB. Untested on hardware |
| `CommandCode::ProfileChunk` / `ProfileChunkCommand` (Gen3 header `03 01 80`) | `0x03` | Experimental — `0x1628` profile upload chunk; checksum matches captures; never sent (no read-back) |
| `CommandCode::AnalogKeys` / `AnalogKeyCommand` (`00 38 <sub>`, wired Apex Pro TKL 2023 `0x1628` only, gated by `caps::ModelCaps::can_set_actuation_live`) | `0x38` | Experimental - GG spec `apex_pro_tkl_2022`, via upstream. A `38 61` layer-0 frame with one distance on every key was sent upstream once (`set 0.1`, Windows, fw 1.19.7, 2026-10-25); `opengg actuation set` / `set-value` send that frame shape with any of GG's 40 distances without `--yes` (the `0x1628` is off the whitelist, so unsafe mode is needed for any of it). Ported 2026-12-08, not run on hardware here. Per-key frames (`set-key`), layer `02`, release mode `38 62`, rapid-trigger sensitivity `38 65`, rapid tap `38 66` and its pairs `38 67` (at most 5, upstream owner's report, not hardware-verified) are untested and need unsafe mode and `--yes`; a saved merge base is used only if every pair is a step of GG's table. Whether any setting survives a power cycle is unknown. `set-key` merges onto the last frame opengg sent (`SentFrames`) |
| `ACTUATION_POINTS` (`0x1628` mm-to-hall table, profile offsets 1084/1154 and the `38 61` frame) | data | Experimental - GG's 40-step table (spec `hall-thresholds-to-actuation-alist`, UI bundle), via upstream (f070eea); matches the six points read here from `baseActuationMapping` (2026-10-29) |
| `Gen3ProfileReadCommand` (tag `0xF6`; wire `00 83 01 <fs id> <size u16> <offset u32>`, 645-byte feature report, `opengg onboard gen3-read`) | `0x83` | Experimental - read only. GG spec `base_apex_2022_wired`, via upstream; tested upstream on `0x1628` (Windows, fw 1.19.7, 2026-11-10: all five slots, CRC matching, reply header `00 83 00`), not here. A `90 00` firmware poll goes first. Ported 2026-12-08. The CLI runs on `0x1628` only; the 2024 TKLs may read in the library, untested |
| `Apex2022DisplayCommand` (`CommandCode::Apex2023DirectClear` tag `0xF7`, `CommandCode::Apex2023Oled` `0x1F`): `00 41` leave direct mode (`opengg rgb release`), `00 1F 81 <640>` OLED direct write, `00 1F 82` OLED reset, `00 38 83 00 <640>` on-board OLED image (`opengg oled`) | `0x41`, `0x1F`, `0x38` | Experimental - GG spec `base_apex_2022_wired`, via upstream; tested upstream on `0x1628` (Windows, fw 1.19.7, 2026-11-10). Ported 2026-12-08, not run here; `0x1628` only, which is off the whitelist, so every one of these needs unsafe mode. The on-board image is kept by the board and also needs `--yes`; GG follows it with a profile rewrite OpenGG does not send, so whether it survives a power cycle is unknown |
| `DeviceQueryCommand` (tags `0xFB` / `0xFC`; wire `00 F2` layout, `00 F5` region, answered `00 <F2|F5> <err> <id>`) and `MacroReadCommand` (tag `0xFA`; wire `00 B7 <offset u16> <len u16>` in 4-byte events, 645-byte feature report, 16 chunks; `opengg device info`, `device macros`) | `0xF2`, `0xF5`, `0xB7` | Experimental - read only. GG spec `base_apex_2022_wired`, via upstream; tested upstream on `0x1628` (Windows, fw 1.19.7, 2026-11-11; Linux untested), not here. `0x1628` only, which is off the whitelist, so unsafe mode is needed |
| `MetaToggleCommand` (`CommandCode::MetaToggle`, `00 35 <hid>`, `opengg device meta-key`) and `RegionWriteCommand` (`CommandCode::RegionWrite`, `00 75 <id>`, writes flash, `opengg device region`) | `0x35`, `0x75` | Experimental - GG spec `base_apex_2022_wired`, via upstream; never sent on hardware anywhere. `0x1628` only, unsafe mode and `--yes`; the region write is skipped when the board already reports that id |
| `CommandCode::ActuationControl` | `0x2D` | Experimental — firmware command unknown. The "no-op on `0x1628` wired" owner test (2026-10-21) went through the generic write that doubled the report ID, so the board only ever read `00`: it says nothing about `0x2D`. Since 2026-12-08 it arrives as sent on every model but `0x1640` (refused there), untested. Live HID trace the same day showed GG itself never queries or sets actuation through any HID command on this model — it rewrites the on-board profile instead (see `docs/reconstructed/captures/apex-pro-tkl-2023.md`, "Live HID trace and engine memory read") |
| `CommandCode::Apex2024Thresholds` / `Apex2024ThresholdCommand` | `0x31` | Experimental, transmission disabled — GG's own specifications confirm the frame: `base_apex_pro` defines `hall_thresholds` as `00 31 47 [hid l h]×0x47` — the `47` byte is the **key count (71)**, not a magic header, and the entries are the hall-sensor low/high thresholds. That family is the **legacy** one (`0x1610`, `0x1614`, `0x1640`), 643-byte feature report. On the wired `0x1628` the equivalent frame is `00 38 61 <count=0x44> <layer> [hid h l]×68` (the `0x38` device-command prefix and the layer byte are new in that generation), so `0x31` does not apply to `0x1628`. GG API traces 2026-10-29 on Apex Pro 2024 `0x1640`, firmware `4.16.8`: 643-byte feature `00 31 47`, 68 `(HID, trigger, reset)` tuples, zero padding. Owner reported both `69/31` and `6C/69/31` ineffective despite HID success. Not sent: since 2026-12-07 the Keybind page sets the actuation point through the config, byte-exact with GG and confirmed on hardware (see the Apex Pro Gen 3 section). |
| `OnboardDriverModeCommand` | `0x6C` | Experimental — `6c 00 01` is `DriverModeEnable` in the engine's opening chain. Only the **legacy** Apex family defines it (`base_apex_legacy`: `start_driver_mode` / `end_driver_mode`); the 2022+ wired family has no `0x6C` frame at all. Also observed on the exact `0x1640` interface-1 handle, firmware `4.16.8`, after USB reconnect on 2026-10-29. Adding this to `69/31` did not apply thresholds in the owner's test; that GUI writer is now disabled. `6c 00 00` at close is engine-side historical evidence only and is not sent by this path. |
| `ApexVolatileProfileCommand` | `0x41` | Experimental — GG's own specifications: the **legacy** family calls `0x41` `set_profile_volatile` (`base_apex_legacy`); on the **2022+ wired** family (including `0x1628`) `0x41` is `clear_direct_write` and the volatile flag is **`0x34`** (`00 34 <0/1>`). `00 41 01` selects volatile state after a deployment without an onboard slot. Observed at seq 359 in `gg-hid-init-19000-1793304174987.jsonl` (2026-10-29, PID `0x1640`, firmware `4.16.8`); owner confirmed GG's W change from 4.0 to 0.1 mm physically worked. This does **not** verify the isolated `31/41` sequence. `examples/apex2024_threshold_test.rs` provides an explicit opt-in comparison, preserving the other 67 primary values from a selected trace. No GUI writer is enabled. `0x69` is named `disable_gamesense_oled` in the recovered definitions and `0x6A` is `restart_graphics`, not a threshold commit. |
| `OnboardFirmwareVersionCommand` | `0x90` | Confirmed — Apex 7 `0x1612`, Linux, 2026-10-20: `90 00` and `90 01` both answered |
| `OnboardPayloadPullCommand` | `0x85` | Confirmed — Apex 7 `0x1612`, Linux, 2026-10-20: 121 pulls answered by the input report |
| `OnboardBufferReadCommand` | `0x83` | Confirmed — Apex 7 `0x1612`, Linux, 2026-10-20: a full profile slot collected |
| `OnboardFileOpenCommand` | `0x88` | Confirmed — Apex 7 `0x1612`, Linux, 2026-10-20: answered `88 01 …` |
| `OnboardBufferWriteCommand` (legacy header `03 00`) | `0x03` | Confirmed — Apex 7 `0x1612`, Linux, 2026-10-20: both halves of every write window |
| `OnboardPayloadPushCommand` | `0x05` | Confirmed — Apex 7 `0x1612`, Linux, 2026-10-20: every push answered `05 01 …` |
| `OnboardFileCommitCommand` | `0xEB` | Confirmed — Apex 7 `0x1612`, Linux, 2026-10-20: accepted with no write-specific answer |
| `OnboardProfileDeployCommand` | `0x89` | Confirmed — Apex 7 `0x1612`, Linux, 2026-10-20: the keyboard runs the slot named |
| `MouseDpiCommand` / `CommandCode::MouseDpi` (tag `0xF2`, wire `0x2D`, `0x34` on Rival 3 Gen 2) | `0x2D` | Experimental - tested upstream, not here: the `0x34` frame on the wired Rival 3 Gen 2 `0x1870` (contributor, Linux, fw 1.1.6, 2026-11-17/18: `dpi 400` / `3200` changed the pointer speed, each frame echoed `34 00`). It is stored with no save command (one value replaced the four stages after a replug), so `opengg mouse dpi` needs `--yes` there. The `0x2D` frame of the other models never ran. Rivalcfg-derived |
| `MouseColorCommand` / `CommandCode::MouseColor` (tag `0xF3`, wire `0x21`, `0x61` on a 2.4 GHz receiver PID) | `0x21` | Experimental - tested upstream, not here: one colour on all three zones and one zone alone on the wired Rival 3 Gen 2 `0x1870` (contributor, Linux, 2026-11-16 to 18; each frame echoed `21 00`; zone 1 front, 2 middle, 3 rear). Not kept across a replug. Other models untested |
| `CommandCode::MousePollRate` / `MousePollRateCommand` | `0x2B` | Experimental - tested upstream, not here: 125 and 1000 Hz on the wired Rival 3 Gen 2 `0x1870` (contributor, Linux, 2026-11-17: report counts 625 and 4920 per 5 s, echo `2b 00`); not kept across a replug. 250 / 500 Hz, other models and receiver PIDs (`0x6B`) untested |
| `CommandCode::MouseBattery` / `MouseBatteryQueryCommand` | `0x92` | Experimental — confirmed by GG's own specifications for the **Prime wireless** family: `0x92` on the mouse, `0x92 \| 0x40 = 0xD2` on the receiver. The answer is decoded by GG as `raw = status & 0x7F`, `percent = 5 × (raw − 1)`, `charging = (status & 0x80) ≠ 0`. The Rival 3 Wireless reads `battery_voltage` (`0xAA`) instead. Untested |
| `CommandCode::MouseDpiStages` (tag `0xFE`) / `MouseDpiStagesCommand` (`00 34 <count 1..5> <active, 0-based> x1 y1 .. xn yn`; `opengg mouse dpi <values> --active <n> --yes`) | `0x34` | Experimental - tested upstream, not here: 2 stages with the first active and 4 with the second active on the wired Rival 3 Gen 2 `0x1870` (contributor, Linux, 2026-11-17/18; the stages survived a replug). Other counts untested. Upstream's tag `0xF6` is `Gen3ProfileRead` here |
| `OnboardFirmwareVersionCommand::KEYBOARD` on Modern-family mice (`00 90 00`, `opengg mouse info`) and `CommandCode::MousePollRateQuery` / `MousePollRateQueryCommand` (`00 AB`, `mouse info --poll-rate`) | `0x90`, `0xAB` | Experimental - tested upstream, not here: read only, on the wired Rival 3 Gen 2 `0x1870` (contributor, Linux, 2026-11-17: firmware `1.1.6 +e57ff6a1`; `ab 01` at 1000 Hz, `ab 04` at 125 Hz). Not sent to models with a wireless mode |
| Setting echo on wired Modern-family mice (`<opcode> <status>` input report read after every setting frame) | - | Experimental - tested upstream, not here: every frame sent to the wired Rival 3 Gen 2 `0x1870` echoed status `00` (contributor, Linux, 2026-11-17/18). Other statuses have no known meaning; a missing echo is not an error |
| `Rival600DpiCommand` / `CommandCode::Rival600Dpi` (tag `0xF9`; output report `00 03 00 <preset 1|2> <dpi / 100 - 1> 00 42`), `Rival600PollRateCommand` / `CommandCode::Rival600PollRate` (tag `0xF1`; `00 04 00 <4..1 = 125..1000 Hz>`), `Rival600ColorCommand` / `CommandCode::Rival600Color` (tag `0xF8`; feature report `00 05 00` + 28-byte header + `<RGB> <RGB> 00`, LEDs 0-7); Rival 600 `0x1724` / `0x172E`, interface 0 | `0x03`, `0x04`, `0x05` | Experimental - tested upstream, not here: on the Rival 600 `0x1724` (upstream owner, Linux, 2026-11-25 to 12-04): DPI presets 1 and 2 by feel, all four polling rates measured, all eight LEDs and each LED alone. None kept across a replug without a save. `0x172E` untested. From rivalcfg's `rival600` profile. Upstream's tag `0xF7` is `Apex2023DirectClear` here |
| `Rival600SaveCommand` / `CommandCode::Rival600Save` (tag `0xFD`; output report `00 09 00`; `opengg mouse save --yes`) | `0x09` | Experimental - tested upstream, not here: on the Rival 600 `0x1724` (upstream owner, Linux, 2026-12-04) DPI 1600 / 800, 500 / 1000 Hz and a steady blue survived a replug after the save; the GG lighting effect was replaced by the saved colour, a GG rapid-fire binding stayed. **Persistent write**: needs unsafe mode (the mouse is off the whitelist) and `--yes`. `0x172E` untested |
| Mouse save to on-board memory (`11 00`) | `0x11` | Not implemented on the Modern family - persistent write, no hardware-tested family; `opengg mouse save` refuses there (`can_save_settings` is false). The wired Rival 3 Gen 2 keeps its DPI without it (contributor, upstream). The Rival 600's own save is the `Rival600SaveCommand` row |
| `HeadsetSettingCommand` report ID `06` and `HeadsetBatteryQueryCommand` / `CommandCode::HeadsetProBattery` (`06 b7`) for the Nova Pro family; Nova 5 / Nova 3 Wireless (sidetone `0..=10`, mic `0..=15`, a gap byte before the battery), Arctis 7+ (battery `0..=5`, mic `1..=7`), Nova 4 rows in `headsets::nova7` | `0x39`, `0x37`, `0xA3`, `0xB0`, `0xB7` | Experimental - GG specs, via upstream (2026-10-25); untested here. Upstream read the `b7` state byte on a Nova Pro Wireless `0x12E0` (2026-11-21: `1` off or unpaired, `8` on air) and found no ChatMix dial on the Nova 5 `0x2232` (2026-11-24). Unlocked by unsafe mode with the rest of the family |
| `CommandCode::HeadsetSidetone` / `HeadsetSettingCommand` | `0x39` | Experimental — sidetone `<id> 39 <level>`; range per model in `headsets::nova7` (`0..=3` Nova 4/7, Arctis 7+, Nova Pro; `0..=10` Nova 5 family), report ID `06` on the Nova Pro family. From community forks and GG's specs, via upstream. Tested upstream on the Nova 7 Gen 2 `0x227E` for levels 0 and 3 (Linux, 2026-10-25), not here |
| `CommandCode::HeadsetMicVolume` / `HeadsetSettingCommand` | `0x37` | Experimental — mic volume `<id> 37 <level>`; range per model (`0..=7` Nova 4/7, `1..=7` Arctis 7+, `1..=10` Nova Pro, `0..=15` Nova 5 family). From community forks and GG's specs, via upstream. Tested upstream on the `0x227E` for lowest and highest (Linux, 2026-10-25), not here |
| `CommandCode::HeadsetAutoOff` / `HeadsetSettingCommand` | `0xA3` | Experimental — inactivity timer `00 a3 <minutes>` (0 = never) on the Nova 4/5/7 TX and Arctis 7+; not sent to the Nova Pro family (GG uses `0xC1` there). From community forks and GG's specs, via upstream. Upstream saw `a3 01` turn the `0x227E` off after about a minute (Linux, 2026-10-25), not here; other values untested |
| `CommandCode::HeadsetStatus` / `HeadsetStatusQueryCommand` | `0xB0` | Experimental — status query `00 b0`, reply `b0 power [gap] battery charge game chat` on the Nova 4/5/7 TX and Arctis 7+ (the Nova Pro Wireless reads its battery with `0xB7`). From community forks and GG's specs, via upstream. Tested upstream on the `0x227E` (battery, charging, ChatMix; Linux, 2026-10-25), not here |

### Commands identified in GG's own device specifications

Read out of the decrypted `.edevice` files of GG 125.0.0 (engine 111.0.0; `REA/gg-125`), re-checked against that
version on 2026-12-07; see
`docs/reconstructed/specifications.md` for the method and the full tables. All of
these are **Experimental**: they are what GG sends, but nothing has been replayed from
`opengg` on hardware yet.

| Command | Byte | Family | Status |
|----------|------|--------|--------|
| `clear_direct_write` | `0x41` | 2022+ wired (incl. `0x1628`) | Experimental — `00 41`, HIDIO 65 |
| `clear_direct_write` | `0x22` | 2022+ wireless (dongle: `0x62`) | Experimental — `00 22` |
| `reset_all_illumination` | `0x3B` | legacy Apex | Experimental — `00 3B` |
| `global_brightness` | `0x24` | legacy Apex | Experimental — `00 24 <level>` |
| `idle_mode_dimmer` | `0x42` | legacy Apex | Experimental — `00 42 <value>` |
| `idle_timeout` | `0x6D` | legacy Apex | Experimental — `00 6D <pad×3> <timeout u32>` |
| `enter_exit_idle` | `0x6E` | legacy Apex | Experimental — `00 6E <0/1>` |
| set lighting type (software) | `0x68` | legacy Apex | Experimental — `00 68 02 00`, opens the 12,288-byte SSE lighting-config push |
| `restart_graphics` | `0x6A` | legacy Apex | Experimental — `00 6A`, closes the SSE lighting-config push |
| `hall_thresholds` (2nd generation) | `0x38 0x61` | 2022+ wired (`0x1628`, `0x1642`, Apex 9, Apex Pro Mini) | Experimental — `00 38 61 <count=0x44> <layer> [hid h l]×68`; layer `0x00` primary, `0x02` second actuation |
| `release_mode` | `0x38 0x62` | 2022+ wired | Experimental — `00 38 62 <count> [hid mode]×68`, mode ∈ {0,2,3,4} |
| `rapid_trigger_sensitivity` | `0x38 0x65` | 2022+ wired | Experimental — `00 38 65 <count> [hid sensitivity]×68` |
| `rapid_tap_enable` | `0x38 0x66` | 2022+ wired | Experimental — `00 38 66 <0/1>` |
| `rapid_tap_pairs` | `0x38 0x67` | 2022+ wired | Experimental — `00 38 67 <count> [idx-1 hid1 hid2 mode\|0x80 rsv rsv]×6` |
| `oled_display` | `0x38 0x83` | 2022+ wired | Experimental — `00 38 83 00 <640 B>`, HIDFEATURE 645 |
| `oled_direct_write` (GameSense) | `0x1F 0x81` | 2022+ wired | Experimental — `00 1F 81 <640 B>` |
| `oled_reset_direct_write` | `0x1F 0x82` | 2022+ wired | Experimental — `00 1F 82` |
| `erase_profile_slot` | `0x02 0x01` | 2022+ wired | Experimental — `00 02 01 <0x80+slot>`, first step of a profile push |
| `validate_profile` | `0xB1` | 2022+ wired | Experimental — `00 B1 <slot>`, last step of a profile push |
| `load_profile` (deploy slot) | `0xB2` | 2022+ wired | Experimental — `00 B2 <slot 0..4>` |
| `set_profile_volatile` | `0x34` | 2022+ wired | Experimental — `00 34 <0/1>` |
| `write_region_id` | `0x75` | 2022+ wired | Experimental — `00 75 <region_id>` |
| `read_layout` / `read_region` | `0xF2` / `0xF5` | 2022+ wired | Experimental — `00 F2` / `00 F5`, answer carries a layout or region id (`LAYOUTS` / `REGIONS` in `hid_reports.rs`) |
| `meta_toggle_hid` | `0x35` | 2022+ wired | Experimental — `00 35 <code>` |
| live key bindings, write | `0x63` | legacy Apex | Experimental — `00 63 <layer> <count> [hid fn k0 k1 k2 k3] x count`, a 643-byte feature report; GG sends the table in two frames, 95 entries and the rest (`base_apex_legacy`, `part1_write_button_mappings`). Not tested on hardware |
| live key bindings, read | `0xE3` | legacy Apex | Experimental — `00 E3 <layer> <count> [hid 00 00 00 00] x count`; the request names the keys it wants filled in (`base_apex_legacy`, `part1_read_button_mappings`). Where the answer comes from is not established: `cargo run --example keybind_readback` sends the request and dumps what arrives on the feature report and on the interrupt endpoint. Not tested on hardware |
| live key bindings, write | `0x36` | 2022+ | Experimental — `00 36 <layer> <count> [hid fn k0 k1 k2 k3] x count`; the feature report holds `floor((size - 5) / 6)` entries (`base_apex_2022_wired`, `write-button-mappings`). Not tested on hardware |
| live key bindings, read | `0xB6` | 2022+ | Experimental — `00 B6 <layer> <count> [hid 00 00 00 00] x count` (`base_apex_2022_wired`, `read_button_mappings`); the answer carries a five-byte header, `[report id][command][error][layer][count]`. Not tested on hardware |
| META bitmap | `0x4D` | legacy Apex | Experimental — `00 4D <32 bytes>`, one bit per HID code; GG writes it after the frames of a layer (`base_apex_legacy`). Not tested on hardware |
| META bitmap | `0x3C` | 2022+ | Experimental — `00 3C <32 bytes>`, one bit per HID code (`base_apex_2022_wired`). Not tested on hardware |
| macro block, write | `0x71` | legacy Apex | Experimental — `00 71 <offset/4 u16> <len/4 u16> <data>`; the offsets and the lengths are in four-byte units. Not tested on hardware |
| macro block, read | `0xF1` | legacy Apex | Experimental — `00 F1 <offset/4 u16> <len/4 u16>`. Not tested on hardware |
| macro block, write | `0x37` | 2022+ | Experimental — `00 37 <offset/4 u16> <len/4 u16> <data>`, 600 bytes a frame (`base_apex_2022_wired`). Not tested on hardware |
| macro block, read | `0xB7` | 2022+ | Experimental — `00 B7 <offset/4 u16> <len/4 u16>` (`base_apex_2022_wired`, `read_macro_data`). Tested upstream on `0x1628` (Windows, fw 1.19.7, 2026-11-11), not here: `opengg device macros`, unsafe mode |
| on-board profile, read | `0x83 0x01` | 2022+ | Experimental — `00 83 01 <file> <size u16> <offset u32>`, one frame per chunk of 500 bytes (`base_apex_2022_wired`, `flashfs-read-payload`); the answer carries the chunk behind a three-byte header. Tested upstream on `0x1628` (Windows, fw 1.19.7, 2026-11-10: all five slots, CRC matching), not here: `opengg onboard gen3-read`, unsafe mode (see the `Gen3ProfileReadCommand` row) |
| on-board profile, erase | `0x02` | 2022+ | Experimental — `00 02 01 <file>`, the slot is erased before the chunks go in. Not tested on hardware |
| on-board profile, validate | `0xB1` | 2022+ | Experimental — `00 B1 <slot>`, after the chunks and before the deploy. Not tested on hardware |
| on-board profile, write (the legacy platform) | `0x88`, `0x71`, `0x05`, `0x89` | legacy | Experimental — the Apex 7 write capture, frame for frame; the Apex Pro family (`0x1610`, `0x1614`, `0x1640`) speaks the same frames with its own payload layout (the schema word of the firmware, `0x000A` .. `0x000F`). The write is confirmed on hardware on an Apex 7 (`0x1612`), and on the Apex Pro Gen 3 (`0x1640`) for the verified edits of the Keybind page; the rest of the Apex Pro family is not tested on hardware |
| on-board profile, write (the whole blob) | `0x02`, `0x03 0x01`, `0xB1`, `0xB2` | 2022+ | Experimental — the sequence GG uses, byte for byte as its own traffic shows it: erase the slot (`00 02 01 <file>`), the 25 chunks of 500 bytes (`00 03 01 <file> <size u16> <offset u32>`), validate (`00 B1 <slot>`), deploy (`00 B2 <slot>`). The file of the profile is `0x80` plus the slot (`config-fs-profile-1`). The blob is built out of the configuration of the profile the way GG's own specification does it (`convert-config-to-onboard`). The `hidconfig` write that tells the keyboard how long it has to wait between two commands (13 ms) belongs to GG's engine and is not part of the HID traffic, so the same time is waited between the frames instead. Not tested on hardware |

Mice and headsets, from the same source:

| Command | Byte | Family | Status |
|----------|------|--------|--------|
| mouse direct write | `0x05` | Rival 100, Rival 3 | Experimental — `00 05 <selector> <zone> <r g b> <brightness>`; only the Rival 3 carries the brightness byte (constant `0x64`) |
| mouse colour | `0x08` | Rival 300 (`rival_base`) | Experimental — `00 08 <zone> <r g b>` |
| mouse direct write | `0x07` | Rival 310/500/600/700 | Experimental — `00 07 <selector> <zone> <r g b>` (7 bytes) |
| mouse direct write, all zones | `0x27` | Rival 600 | Experimental — `00 27 <selector> <mask u8> <8 × (r g b)>` (28 bytes) |
| mouse direct write | `0x13` | Rival 3 Wireless, Rival 650 | Experimental — `00 13 <led_mask> <r g b>` (6 bytes) |
| mouse direct write | `0x21` | Modern mice (Aerox, Rival 5, Rival 3 Gen 2, Prime Mini, wireless lines) | Experimental — `00 21 <mask or zone> <r g b>…`; `0x61` through the 2.4 GHz receiver |
| mouse direct write | `0x11` | Prime wired (`prime_base`: Prime, Prime+, Prime Neo Noir, Prime R6) | Experimental — `00 11 …` |
| `element_info` | `0x1C` | Rival 3 wireless / 600 / 650 | Experimental — `00 1C <zone> <x i16> <y i16> <effect_index u8>` (8 bytes); a position plus the index of the effect bound there, **not** a colour |
| `global_brightness` | `0x1F` | Rival 3 wireless | Experimental — `00 1F <brightness u16>` |
| `draw_bitmap` | `0x93` | Arctis Nova Pro / Nova Pro Wireless / Nova Elite | Experimental — report id first: `06 93 <x> <y> <w> <h> <buffer>` (Nova Pro), `01 93 …` (Elite); feature report 521 B (wired) or 1024 B (wireless, 520 bytes of picture per report); the picture is split when it does not fit, then `95` (`reload_display`) shows it |
| `battery_status` | `0xB7` | Arctis Nova Pro Wireless | Experimental — read; headset and charger level 0..8, charging status |
| `power_inactivity_timer` | `0xC1` | Nova Pro Wireless, Nova Elite, GameBuds dongle | Experimental — `00 C1 <minutes>`; the auto-off byte of those families |
| `i2c_tunnel` | `0x50` | Arctis Pro GameDAC | Experimental — `00 50 <i2c_address> <write_count> <read_count> <buffer[60]>` on HIDIO 65; a combined write+read on the headset's internal I2C bus |

## Differences from GG's specifications

Compared on 2026-12-07 against GG 125's specifications (the frames GG defines per PID are the same as in the
earlier GG 80 comparison). Each of these sends something GG does not:

| What OpenGG sends | On | What GG sends |
|-------------------|----|---------------|
| generic zone frame `00 21 FF <r g b>…` | Apex 7 `0x1612`, Apex 7 2024 `0x1652` | `0x3A` per-key frame |
| the same | Apex Pro Mini Wireless `0x1624` / `0x1626` | per-key frame `0x61` (receiver) / `0x21` (cable) |
| the same | Apex 150 `0x1616` | another protocol: `0x0B` colours, `0x0A` / `0x05` brightness, `0x06` effect |
| 10-zone `0x0B` colours and `0x0A` brightness, no `0x06` effect | Apex 3 `0x161A` | the same, plus effects (`0x06`) |
| generic brightness `0x22` | the generic keyboards | `0x24` on the `macho` keyboards |
| `0x4B` init, then a 643-byte `0x40` frame | Apex Pro TKL Gen 3 `0x1642` | no init, 645 bytes (as on `0x1628`) |
| `0x4B` init, then `0x40` | Apex Pro TKL `0x1614` when its firmware answers Gen 3 (untested branch) | `0x3A` per-key frame |
| `0x4B` init | the wireless TKLs `0x1630`–`0x1632`, `0x1644`–`0x1646` | no such frame on any keyboard (only the Aeon Pro and the Arena 9 files have a `0x4B`, with other meanings) |
| `0x61` frame | the wireless TKLs on cable `0x1632`, `0x1646` | `0x21`: `0x40` is added on the receiver only |

## Rules

**Adding new protocol code:** Label it `[EXPERIMENTAL]` or `[PLACEHOLDER]` — silence implies confirmed.

**Promoting experimental to confirmed:** Only after testing on physical hardware. Include device model and date in the commit. Remove the label.

**Never:** State experimental protocol as production-ready in docs or user-facing output. The `experimental-apex-2023`
feature flag was removed on 2026-10-15; experimental paths are labelled in code and docs instead of feature-gated.
Writes that could change persistent device state are sent only on an explicit request (`opengg onboard write --yes`),
and only on a family whose write sequence is confirmed on hardware — a family without a hardware-confirmed write
sequence stays unwired, unless the user has turned on **unsafe mode** (`unsafe_mode` in `config.toml`, the
switch in the window's sidebar). The owner decided on 2026-12-08 that unsafe mode lifts the whitelist and this rule
together, so inherited untested support, persistent writes included, runs on the user's explicit choice. Code
behind it still carries its `[EXPERIMENTAL]` label, and still asks for confirmation where it did (`--yes`).
OpenGG's own Keybind editor stays on `0x1640` in unsafe mode. The OLED modes reach the other keyboards with a known OLED family (`devices::keyboards::oled`) in unsafe mode, and only once the user picks an OLED mode or picture with that keyboard selected (owner, 2026-12-09: lighting on everywhere, the OLED of an inherited keyboard experimental).
