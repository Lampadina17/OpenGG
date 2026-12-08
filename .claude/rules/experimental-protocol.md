# Experimental Protocol Rules

Protocol work has three states. Never mix them up or upgrade a status without hardware evidence.

## Status table

| Status | Meaning | Doc label |
|--------|---------|-----------|
| Confirmed | Tested on real hardware | (none) |
| Experimental | Reverse-engineered, untested | `[EXPERIMENTAL]` |
| Placeholder | Code exists, actual command unknown | `[PLACEHOLDER]` |

## Current command code status

| Constant | Code | Status |
|----------|------|--------|
| `CommandCode::PerKeyRgb` | `0x23` | Placeholder — actual per-key command unknown |
| `CommandCode::Apex2023Direct` | `0x40` | Experimental — one solid-colour frame replayed on `0x1628` (2026-10-14); per-key frame confirmed on hardware 2026-10-21 (lit one key; at that time unlisted keys were sent black because a frame replaces all keys, and a later per-key request now merges onto the last frame opengg saved, `rgb perkey set-key W red` lit W with other keys unaffected, 2026-10-21); software brightness scaling of the frame (replaces the `00 22` report on direct models) and other colours and Linux untested |
| `CommandCode::Apex2023DirectWireless` / `DirectFrameCommand` | `0x61` | Experimental — wireless Apex Pro TKL models (`0x1630`, `0x1632`, `0x1644`, `0x1646`); a code comment reports it working on Gen 3 wireless, no test record in this repo |
| `CommandCode::Apex2023Init` / `DirectInitCommand` | `0x4B` | Experimental — Gen 3 init feature report from OpenRGB, sent once before the first direct frame; not sent to `0x1628` (GG does not) |
| `CommandCode::ApexGen1Direct` / `DirectFrameCommand` | `0x3A` | Experimental — original Apex Pro `0x1610`, from OpenRGB, untested |
| Legacy keyboard output path (`GenericKeyboard::send_report*`, so `send_raw`) | all (`0x21`/`0x22`/`0x2D`/...) | Experimental — fixed 2026-12-08, ported from upstream (2026-10-25): frames go out as built (`00 <cmd>`), not `00 00 <cmd>`. Every earlier result through this path came from boards that read the command `00`. APPLY (`0x09`) is no longer sent from `GenericKeyboard::initialize()` / `apply()` (a flash save in several GG specs); `0x2D` is refused on `0x1640`; `opengg screen` no longer sends the `00 00 69` that followed its picture (read as `00`); `opengg fuzz` needs `--yes` and skips the known flash commands. Untested on hardware |
| Apex 3 TKL `0x1622`: no APPLY (`0x09`) from `initialize()` / `apply()` | `0x09` (not sent) | Experimental — OpenRGB's 8-zone controller never sends it; suspected cause of issues #173/#257, untested on hardware |
| `CommandCode::Apex2023Direct` on Apex 9 TKL `0x1634` (513-byte report, 112-key table, no `0x4B` init, no firmware poll) | `0x40` | Experimental - community-fork table, untested on hardware |
| `CommandCode::ApexGen1Direct` on Apex 5 `0x161C`, Apex 7 TKL `0x1618` | `0x3A` | Experimental - community-fork table, untested on hardware |
| `CommandCode::ApexGen1Direct` on Apex Pro TKL `0x1614` | `0x3A` | Experimental - tested upstream, not here: in Ven0m0's repository, on that repository owner's board, Linux, 2026-12-02, firmware 4.8.1, the same code lit colour, brightness, off, per-key `W`, the ISO keys `#` / `ISO\` (2026-12-03) and a 25 fps wave. The board answers `90 00` with bare NUL-padded ASCII (no `90` echo), which the firmware poll reads as Gen 1 and keeps `0x3A`. Ported 2026-12-08, not run on hardware here; the Gen 3 branch (`4B` + `40` on 1.19.7+ firmware) is untested |
| `CommandCode::ApexGen1Direct` on Apex 5 (2024) `0x1650` | `0x3A` | Experimental - frame shape from a user report upstream (issue #339, Linux, 2026-11-15, US, KBD fw 2.2.3): a hand-built 108-usage `00 3A` feature report lit the board with no init; OpenGG's 112-key frame has not been replayed on hardware. Before 2026-12-08 the board got the generic `21 FF` frame |
| Firmware-picked frame on Apex Pro TKL `0x1614` (`90 00` poll before the first frame; an answer echoing `90` at its start with 1.19.7+ is Gen 3: `0x4B` init, then `0x40` instead of `0x3A`) | `0x90`, `0x4B`, `0x40` | Experimental - OpenRGB `SendInitialization`, via upstream (2026-10-25, refined 2026-12-02); a failed poll or an un-echoed answer keeps the legacy frame. The Gen 3 branch is untested. Upstream also polls the Apex 9 TKL `0x1634`; not ported, because its Gen 3 branch sends the 643-byte `0x4B` init to a 513-byte board |
| `CommandCode::Apex2023Direct` on Apex Pro Mini `0x161E`, Apex Pro Mini (2024) `0x1648` and Apex 9 Mini `0x1620` (513-byte report, 61-key Mini layout, no `0x4B` init, no firmware poll) | `0x40` | Experimental - GG specs `apex_pro_mini`, `apex_pro_mini_2024`, `apex_9_mini`, via upstream (2026-11-11); untested. US layout only (a warning is logged when the board opens). Before 2026-12-08 the two Pro Minis got the generic `21 FF` frame and the Apex 9 Mini the 112-key table |
| Apex Pro TKL (2024) Cyber `0x1660` and Steel `0x1662` (new PIDs, built like `0x1642`: `0x4B` init, then the 643-byte `0x40` frame) | `0x40`, `0x4B` | Experimental - GG specs `apex_pro_tkl_2024_cyber`, `apex_pro_tkl_2024_steel`, via upstream (2026-11-11); untested. GG sizes the report at 645 bytes, so the frame sent differs from the spec as on `0x1642` |
| `CommandCode::Apex3Lighting` (tag `0xF5`) / `Apex3Command`, Apex 3 `0x161A`: `00 0B 00 <RGB x10>` colours, `00 0A 00 <0..=100>` brightness, 33-byte output reports | `0x0B`, `0x0A` | Experimental - GG spec `apex_3`, via upstream (2026-10-25); class `Apex3`, never APPLY (`00 09 00` is `save_to_flash` there), GG's driver-mode frame `00 03 00 00 01` not sent; untested. Before 2026-12-08 the board got the generic `21 FF` frame |
| `CommandCode::ApexGen1Direct` on Apex Pro (2024) `0x1640` | `0x3A` | Confirmed - Apex Pro Gen 3 `0x1640`, fw 4.16.8, Windows: OpenGG's lighting on the owner's board (in use before 2026-12-08, the owner's hot-plug test that day relit it). Per-key by key name through the full-size Apex Pro map without Menu: confirmed upstream by a sweep of all 106 keys of an ISO-DE board (fw 4.16.8, Linux, 2026-11-02), ported 2026-12-08; ANSI untested |
| `CommandCode::ApexMDirect` / `ApexMDirectCommand` (Apex M750 `0x0616`, 513-byte feature report on interface 2) | `0x8E` (byte 4 of header `00 00 00 01 8E 01 03 06 16`) | Experimental - community fork, untested; byte for byte GG's `custom_led_raw` (GG 125). `01 8E` is GG's data size, the command is class `01` id `03`. Solid colour only; GG's `apex-m750` spec holds the slot-to-key map, not used yet |
| `CommandCode::ApexMEnable` / `ApexMEnableCommand` (Apex M750 three-report enable sequence) | `0x01` (byte 4 of reports 1 and 3 only; no shared leading byte) | Experimental - community fork, untested. In GG's header terms: layout read (`00 85`), GG's `input_led_custom_effect`, layout read plus an `FF` GG does not send; `0x01` is a data size |
| `Apex8ZoneBrightnessCommand` | `0x23` | Experimental — Apex 3 TKL brightness, from OpenRGB, untested; GG's `global_brightness` `00 23 <0..16>` on that model |
| `CommandCode::ProfileChunk` / `ProfileChunkCommand` (Gen3 header `03 01 80`) | `0x03` | Experimental — `0x1628` profile upload chunk; checksum matches captures; never sent (no read-back) |
| `CommandCode::AnalogKeys` / `AnalogKeyCommand` (`00 38 <sub>`, wired Apex Pro TKL 2023 `0x1628` only, gated by `caps::ModelCaps::can_set_actuation_live`) | `0x38` | Experimental - GG spec `apex_pro_tkl_2022`, via upstream. A `38 61` layer-0 frame with one distance on every key was sent upstream once (`set 0.1`, Windows, fw 1.19.7, 2026-10-25); `opengg actuation set` / `set-value` send that frame shape with any of GG's 40 distances without `--yes` (the `0x1628` is off the whitelist, so unsafe mode is needed for any of it). Ported 2026-12-08, not run on hardware here. Per-key frames (`set-key`), layer `02`, release mode `38 62`, rapid-trigger sensitivity `38 65`, rapid tap `38 66` and its pairs `38 67` (at most 5, upstream owner's report, not hardware-verified) are untested and need unsafe mode and `--yes`; a saved merge base is used only if every pair is a step of GG's table. Whether any setting survives a power cycle is unknown. `set-key` merges onto the last frame opengg sent (`SentFrames`) |
| `ACTUATION_POINTS` (`0x1628` mm-to-hall table, profile offsets 1084/1154 and the `38 61` frame) | data | Experimental - GG's 40-step table (spec `hall-thresholds-to-actuation-alist`, UI bundle), via upstream (f070eea); matches the six points read here from `baseActuationMapping` (2026-10-29) |
| `Gen3ProfileReadCommand` (tag `0xF6`; wire `00 83 01 <fs id> <size u16> <offset u32>`, 645-byte feature report, `opengg onboard gen3-read`) | `0x83` | Experimental - read only. GG spec `base_apex_2022_wired`, via upstream; tested upstream on `0x1628` (Windows, fw 1.19.7, 2026-11-10: all five slots, CRC matching, reply header `00 83 00`), not here. A `90 00` firmware poll goes first. Ported 2026-12-08. The CLI runs on `0x1628` only; the 2024 TKLs may read in the library, untested |
| `Apex2022DisplayCommand` (`CommandCode::Apex2023DirectClear` tag `0xF7`, `CommandCode::Apex2023Oled` `0x1F`): `00 41` leave direct mode (`opengg rgb release`), `00 1F 81 <640>` OLED direct write, `00 1F 82` OLED reset, `00 38 83 00 <640>` on-board OLED image (`opengg oled`) | `0x41`, `0x1F`, `0x38` | Experimental - GG spec `base_apex_2022_wired`, via upstream; tested upstream on `0x1628` (Windows, fw 1.19.7, 2026-11-10). Ported 2026-12-08, not run here; `0x1628` only, which is off the whitelist, so every one of these needs unsafe mode. The on-board image is kept by the board and also needs `--yes`; GG follows it with a profile rewrite OpenGG does not send, so whether it survives a power cycle is unknown |
| `CommandCode::ActuationControl` | `0x2D` | Experimental — firmware command unknown. The "no-op on `0x1628` wired" owner test (2026-10-21) went through the generic write that doubled the report ID, so the board only ever read `00`: it says nothing about `0x2D`. Since 2026-12-08 it arrives as sent on every model but `0x1640` (refused there), untested. Live HID trace the same day showed GG itself never queries or sets actuation through any HID command on this model — it rewrites the on-board profile instead (see `docs/reconstructed/captures/apex-pro-tkl-2023.md`, "Live HID trace and engine memory read") |
| Gen 3 `0x1640` Rapid Trigger write (`CanaryChange::Keys::release`, release mode at profile offset `2657 + i`) | `0x02` / `0x00` (profile bytes, not a command) | Confirmed - Apex Pro Gen 3 `0x1640`, fw 4.16.8, Windows, 2026-12-08: written from the Keybind page, Rapid Trigger works; byte-exact with GG's `RT.pcapng` |
| `ScreenCommitCommand` as `disable_gamesense_oled` (OLED Off mode, window close; Apex Pro 2024 `0x1640` only) | `0x69` (Out 65) | Confirmed - Apex Pro Gen 3 `0x1640`, fw 4.16.8, Windows, 2026-12-08: sent alone, as built (report ID first, not through `send_raw`), it gives the screen back to the keyboard, which shows its own picture again; as GG's engine when a GameSense screen ends (`schermoreset.pcapng`). The 2022/2024 TKL family uses `oled_reset_direct_write` instead, not sent |
| `RestartGraphicsCommand` / `CommandCode::RestartGraphics` (GG `restart_graphics`) | `0x6A` (Out 65) | Experimental - in GG's config apply on `0x1640` (`schermoreset.pcapng`); defined, not sent |
| `OnboardDriverModeCommand` | `0x6C` | Experimental — `6c 00 01` is `DriverModeEnable` in the engine's init-sequence descriptor and is the fourth frame of GG's opening chain (read capture, answered by nothing); `6c 00 00` closes the mode at session close (engine-side only, not in the capture). Nothing in `opengg` sends either |
| `OnboardFirmwareVersionCommand` | `0x90` | Confirmed — Apex 7 `0x1612`, Linux, 2026-10-20: `90 00` and `90 01` both answered |
| `OnboardPayloadPullCommand` | `0x85` | Confirmed — Apex 7 `0x1612`, Linux, 2026-10-20: 121 pulls answered by the input report |
| `OnboardBufferReadCommand` | `0x83` | Confirmed — Apex 7 `0x1612`, Linux, 2026-10-20: a full profile slot collected |
| `OnboardFileOpenCommand` | `0x88` | Confirmed — Apex 7 `0x1612`, Linux, 2026-10-20: answered `88 01 …` |
| `OnboardBufferWriteCommand` (legacy header `03 00`) | `0x03` | Confirmed — Apex 7 `0x1612`, Linux, 2026-10-20: both halves of every write window |
| `OnboardPayloadPushCommand` | `0x05` | Confirmed — Apex 7 `0x1612`, Linux, 2026-10-20: every push answered `05 01 …` |
| `OnboardFileCommitCommand` | `0xEB` | Confirmed — Apex 7 `0x1612`, Linux, 2026-10-20: accepted with no write-specific answer |
| `OnboardProfileDeployCommand` | `0x89` | Confirmed — Apex 7 `0x1612`, Linux, 2026-10-20: the keyboard runs the slot named |
| `MouseDpiCommand` / `CommandCode::MouseDpi` (tag `0xF2`, wire `0x2D`, `0x34` on Rival 3 Gen 2) | `0x2D` | Experimental — Modern-family mice, community rivalcfg-derived fork, untested. The wire byte clashes with `ActuationControl`, hence the tag |
| `MouseColorCommand` / `CommandCode::MouseColor` (tag `0xF3`, wire `0x21`, `0x61` on a 2.4 GHz receiver PID) | `0x21` | Experimental — Modern-family mice, community rivalcfg-derived fork, untested. The wire bytes clash with `RgbControl` and `Apex2023DirectWireless`, hence the tag |
| `CommandCode::MousePollRate` / `MousePollRateCommand` | `0x2B` | Experimental — Modern-family mice, community rivalcfg-derived fork, untested (`0x6B` on a receiver PID) |
| `CommandCode::MouseBattery` / `MouseBatteryQueryCommand` | `0x92` | Experimental — wireless Modern-family mice, community rivalcfg-derived fork, untested (`0xD2` on a receiver PID) |
| Mouse save to on-board memory (`11 00`) | `0x11` | Not implemented — persistent write, no hardware-confirmed family; `opengg mouse` has no save action |
| `CommandCode::HeadsetSidetone` / `HeadsetSettingCommand` | `0x39` | Experimental — Arctis Nova 7 family sidetone `00 39 <0..=3>`, from community forks, untested |
| `CommandCode::HeadsetMicVolume` / `HeadsetSettingCommand` | `0x37` | Experimental — Arctis Nova 7 family mic volume `00 37 <0..=7>`, from community forks, untested |
| `CommandCode::HeadsetAutoOff` / `HeadsetSettingCommand` | `0xA3` | Experimental — Arctis Nova 7 family auto-off `00 a3 <minutes>`, from community forks, untested |
| `CommandCode::HeadsetStatus` / `HeadsetStatusQueryCommand` | `0xB0` | Experimental — Arctis Nova 7 family status query `00 b0` and `b0 …` reply, from community forks, untested |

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
OpenGG's own Apex Pro Gen 3 editors (Keybind, OLED modes) stay on `0x1640` in unsafe mode.
