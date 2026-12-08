# Other devices

Mousepads, speakers, controllers, MSI laptops and monitors, and the odd ones out. Read
[The engine](../engine.md) first. Everything here is **Spec**; no capture exists for any of these devices.

| Family | Ids | Files |
|--------|-----|-------|
| Mousepads | 11 | `qck-prism-base`, `qck-prism-cloth*` |
| Speakers | 2 | `base_arena_speakers`, `arena_shared_lighting` |
| Controllers | 12 | `base_aeon_pro_*`, `stratus-xl`, `stratus_plus`, `nimbus_plus` |
| MSI laptops and monitors | 109 | `msi-*`, `msi_*`, `ss-alc-base` |
| Other | 5 (Tobii is one form with 3 ids) | `sims4-plumbob`, `ae2-150`, `tobii_sentry` |

## 1. QcK Prism mousepads

`qck-prism-base.lisp`: the hard QcK Prism (`1507`) and the base of the cloth line (`150A`–`1520`, sizes M to 5XL
and editions). Commands go in 65-byte output reports, lighting in **525-byte feature reports**.

| Op | API | Report |
|----|-----|--------|
| `01` | `reset_device` | Output |
| `02` | `work_mode` (`00 02 00 mode`, mode `01` or `10`) | Output |
| `09` | `save_to_flash` | Output |
| `0A` | element info | Output |
| `0B` | effect | Feature |
| `0C` | `global_brightness` (output) / `direct_write` (feature) | |
| `0D` | `reset_all_illumination` (output) / `zone_coordinates` (feature) | |
| `0E` | `zone_illumination` | Feature |
| `10` | `fw_version` | Output |
| `40` | `restore_default_settings` | Output |
| `50` / `51` / `52` | write all illumination / colour scale / clear direct write | |

The same op number means one thing in an output report and another in a feature report (`0C`, `0D`). The cloth
pads have **2 zones** (`qck-prism-cloth.lisp`, `number-of-zones 2`).

## 2. Arena speakers

Arena 7 `1A00`, Arena 9 `1A05`. Report id `06`, 64-byte output reports, the same shape as the Nova Pro headsets:

| Op | API |
|----|-----|
| `01` | `reset_mcu` |
| `09` | `save_to_flash` |
| `15` | `demo_mode` |
| `2E` / `33` | selected EQ preset / custom EQ |
| `8F` | `sleep_timer` |
| `A0` / `A1` | illumination settings / zones |
| `A3` | `reset_all_illumination` |
| `A7` | `direct_write`: `06 A7 mask {r g b}×4` |

## 3. Aeon Pro controller

Controller `143C`/`144A` (white `1444`/`1448`), dock `143E`/`144B` (white `1446`/`1449`). Commands are
`00 op …` in 65-byte output reports; a read is the op with `0x80`.

**It has on-board profiles**, the only device outside the Apex keyboards that does (`(support-onboard-profiles)`,
`base_aeon_pro_shared.lisp`), with **8 profiles** (`onboard_profile_count`). The model differs from the
keyboards:

- There is no file transfer. A profile is a set of ordinary settings commands (name `33`, GUID `4E`, buttons
  `2A 00` and meta layer `2A 01`, GG actions `2B`, dead zones `42`, motors `43`, inversion `44`, response curve
  `46`, input swap `4B`, stick circularity `2C`).
- `93 N` (`load_scratch_profile`) loads profile `N` into a working copy, "scratch" profile 0; `83 01` then reads
  it. GG reads all eight this way and always returns to `93 00` afterwards.
- `14 N+1` (`profile_selection`) makes a profile active; `13 N` (`save_profile`) saves the active one.
- The keyboard-style hook `write-onboard-profile` is empty (`'()`); GG writes with
  `write-onboard-profile-full`, one setting at a time.

Other commands: `0C` screen timeout, `0F` factory reset, `11` save global settings, `16` haptic test, `28`
system wake, `29` sleep timeout, `40` vibration, `66` screen brightness, `7B`/`7D`/`7F` stick and trigger
calibration, `90` firmware, `92` battery, `BC` connection (dock).

**Events**: `3C` wireless connection (after 2 s GG asks its core to reconnect the device), `11` profile settings
changed on the controller (GG reads the profile back), `12` battery, `14` profile changed.

## 4. Stratus and Nimbus

- **Stratus XL** `1418` (Bluetooth `0111:1419`): report ids `01`/`02` (sticks, triggers), `05` (`05 10 00`
  firmware, `05 40 00` hardware dead zone). Stick, trigger and button mapping APIs use the `SSE` transport with
  `GAMEPADANALOGSTICK`, `GAMEPADTRIGGER` and `BUTTON` chunks: GG remaps in its own driver, not in the controller
  (**Inferred** from the transport).
- **Stratus+** `1434`: firmware read `00 12` and firmware update only.
- **Nimbus+** `1422`: Avnera chip only (`AVNERA` transport): firmware and lights.

## 5. MSI laptops and monitors

109 ids, all with vendor `1038`: SteelSeries makes the lighting controllers. Two kinds, by file name and by the
comment at the top of `ss-alc-base.lisp` ("Base file used for ALC displays. This is pretty much KLC stripped
down"):

- **KLC**, the keyboard lighting controller of MSI laptops (`msi-klc` `1122`, `msi-ge63-klc`, GE76, Raider 18,
  Titan 18, Stealth 18, Vector 18, and the "coffee-lake", "disco", `071`, `496` variants).
- **ALC**, the light bars and zone lighting outside the keyboard: laptop light bars (`msi-ge66-alc`,
  `msi-ge76-alc`, Titan 18, GE78) and **monitors** (`msi-mpg27c` `1126`, `msi-mpg341cq` `1128`,
  `msi-meg381cqr` `1136`), plus `msi-mystic-light` `1124`.

Both use 65-byte output reports and 525-byte feature reports, with the same numbers as the QcK Prism:

| Op | Meaning |
|----|---------|
| `09 00` | save to flash |
| `0C` | direct write (feature) / global brightness |
| `0D` | zone coordinates / reset lighting mode |
| `0E` | zone illumination blocks |
| `10 00` | firmware |
| `50` | write all illumination |
| `51` | colour scale: a per-device colour correction, e.g. `51 00 FF FF 99` on the Mystic Light, `51 00 F0 FF FF` on the GE78 bar |

The KLC frame nests a second header: `00 0C 00 0C 00 len 00 {key}×n` (`msi-ge63-klc.lisp`: `klc-ftr-rep 0x0C`,
`klc-rep-id 0`, `command 0x0C`). Zone counts differ per device: 103 on the MPG27C, 69 on the MEG381CQR, 55 on
the GE78 bar, 24 on Mystic Light, 6 on the Titan 18 bar. Firmware updates go through `SSFWKLC` (280-byte
chunks). Two MSI-branded mice (`rival-50-msi`, `rival-95-msi`) are Rival 100 files.

## 6. The rest

- **Sims 4 Plumbob** `1500`: a lamp; one command, `00 07 00 r g b` (`plumbob_color`), 33-byte reports.
- **`ae2-150`** `122A`: a C-Media sound card, the Siberia 150 base (`cmedia_base`).
- **Tobii** (`tobii_sentry`): ids `0x10381501`, `0x21040010`, `0x21040080` (vendor `0x2104`). The file sends
  nothing: it defines the functions the engine expects and returns `{ unsupported-device: #t }`, so GG
  recognises the eye tracker and ignores it.

## 7. Facts that differ from common assumptions

- On-board profiles are not keyboard-only: the Aeon Pro has eight, written setting by setting instead of as a
  file.
- The lighting command numbers of the QcK Prism, the MSI laptops and the MSI monitors are one shared set (`0C`,
  `0D`, `0E`, `50`, `51`), with the meaning depending on whether the report is an output or a feature report.
- The MSI laptop keyboard and light-bar controllers, and the monitor lighting, are SteelSeries USB devices
  (vendor `1038`), which is why GG drives them.
