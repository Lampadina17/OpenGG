# Headsets

How GG 125 drives SteelSeries headsets and microphones. Read [The engine](../engine.md) first. Everything
on this page is **Spec** unless marked: no headset capture exists yet. 118 device ids belong to this family
(`REA/gg-125/index/devices.md`, family "headset"), counting each half of a wireless pair and each bootloader.

## 1. Wireless headsets are two devices

Every recent wireless Arctis appears in GG as **two device ids**, named `_tx` and `_rx` in the files:

| Half | Example (Arctis Nova 7) | What its specification does |
|------|-------------------------|-----------------------------|
| `tx` | `2202` | Every setting (sidetone, microphone, EQ, timers), the status read, the events |
| `rx` | `2200` (bootloader `2201`) | Firmware versions and firmware update only (`fw_versions`, `00 10`) |

The `tx` firmware answer has three versions (`mcu_ver`, `headset_ver`, `bt_ver`), the `rx` answer two
(`headset_ver`, `bt_ver`). **Inferred** from that and from the names: `tx` is the USB transmitter (the 2.4 GHz
dongle or base station, which sends the audio), and `rx` is the headset itself when it is plugged into the
computer by cable. Settings always go through the transmitter, which relays them over the radio.

Older wireless models follow the same split with other names: `arctis7dongle` / `arctis7` (`1260` / `1261`),
`arctis-9-tx` / `arctis-9-rx`, `arctis-1w-tx` / `-rx`.

## 2. Command sets

| Set | Models | Frame | Report |
|-----|--------|-------|--------|
| **Nova wireless (2022–)** | Nova 7 / 7X / 7P and editions, Arctis 7+ line, Nova 4, Nova 5 / 5X, Nova 3 Wireless, Nova 7 Gen 2 and "upgrade" ids | `00 op value` | 65-byte output report (`HIDIO 65`) |
| **Nova Pro family** | Nova Pro wired `12CB`/`12CD`/`12FA`, Nova Pro Wireless `12E0`/`12E5`/`225D` (+ `rx`), Nova Elite `2244`/`2270`, Nova Pro Omni `2290` | `RID op value`, RID `06` (Nova Pro), `01` (Elite) | 64-byte output reports; the screen and firmware in large feature reports |
| **GameBuds** | dongle `230A`/`2317`, case `230C`/`231A` | `00 op value` | `HIDIO 65` |
| **Nova 3 (wired)** | `12EC` | `06 op …` | `HIDIO 64` |
| **Arctis 1/7/7P/7X (2017–2020)** | `arctis7dongle`, `arctis-1w-tx`, `arctis-7p-tx` and editions | `06 op …` | 31-byte output reports; audio chip through `AVNERA` |
| **Arctis 9** | `12C2` (tx) | `00 op 00 …` | `HIDIO 65`; audio chip through `CNXT` |
| **Arctis 5 / Pro (USB)** | `1250`, `1252`, `12AA`, editions | Conexant register writes `04 40 …`, lighting `03 …` | 39-byte output reports |
| **Siberia / C-Media** | Siberia Elite, RAW Prism, v3, 150, 350, 650 | `cmedia_base` | 16-byte output reports |
| **Siberia 840 / Arctis Pro Wireless** | `1240`, `1290` (+ `1292`) | | 33-byte output reports, 1025-byte feature report |
| **Alias microphones** | Alias `1B04`, Alias Pro `1B06` | `00 op value` | `HIDIO 65` |

## 3. Nova wireless

The Nova 7 transmitter (`base_arctis_nova_7_tx.lisp`):

| Op | API | Value |
|----|-----|-------|
| `09` | `save_to_flash` | |
| `10` | `fw_versions` (read) | MCU, headset and Bluetooth versions, 12 bytes each |
| `33` | `eq` | 10 bands; see below |
| `37` | `mic_volume` | 0–7 |
| `39` | `sidetone` | 0 off, 1 low, 2 medium, 3 high |
| `3A` | `volume_limiter` | 0–1 |
| `A3` | `inactivity_timer` | minutes, 0 = never |
| `AE` | `muted_mic_brightness` | 0–3 |
| `B0` | `headset_status` (read) | Answer: connection 0–3, battery 0–4, charging 0–3, ChatMix game 0–100, chat 0–100 |
| `B2` | `bluetooth_startup` | 0–1 |
| `B3` | `bt_call_default` | |

**The EQ.** GG's interface gives ten gains as 32-bit floats from −10 to +10 dB. The `eq` API converts each one
before sending: byte = `2 × (gain + 10)`, so 0x00 = −10 dB, 0x14 = 0 dB, 0x28 = +10 dB, in 0.5 dB steps
(`eq_gain_float_to_int`). The frame on the wire is `00 33` plus ten bytes.

**Events** (sync interface, `translate_sync_data`):

| Byte 1 | Meaning |
|--------|---------|
| `45` | ChatMix dial moved (game, chat) |
| `B7` | Battery level |
| `B9` | Connection status; 3 = paired and connected. GG also tells Sonar (`wirelessDevConnStatusEvent`) |
| `BB` | Charging status |

**Later lines differ in numbers**, not in shape:

| Line | Changes from the Nova 7 |
|------|-------------------------|
| Nova 4 | Same set, no Bluetooth commands |
| Nova 5 / 5X, Nova 3 Wireless | `20` / `22` audio settings (radio / Bluetooth), `27` volume limiter (not `3A`), `35`/`36` range extend, `A5 00` parametric EQ, `A6` preset names, `A7` EQ sync, `A0` "UX settings"; Nova 3 Wireless adds `49` software ChatMix, `52` mic status, `AA`/`AB` audio mode. Events also report EQ changes made on the phone app (`33` radio EQ, `34` Bluetooth EQ, `A5` preset name) |
| Nova 7 Gen 2 / upgrade | `20` audio settings, `32` read EQ preset, `A0` UX settings, `A6` preset name, `A7 00` parametric EQ, `B2` Bluetooth power default, `FD` factory reset |
| Arctis 7+ | `03` pairing mode on the transmitter |

## 4. Nova Pro family

The Nova Pro (wired GameDAC Gen 2) and Nova Pro Wireless base station share one set, with report id `06`
(`base_arctis_nova_pro.lisp`, `base_arctis_nova_pro_wireless.lisp`); the Nova Elite uses the same numbers with
report id `01`.

| Op | API | Notes |
|----|-----|-------|
| `01` | `reset_mcu` | |
| `09` | `save_to_flash` | |
| `10` | `fw_versions` | |
| `20` | `audio_settings` | |
| `27` | `high_gain` | (Elite: `volume_limiter`) |
| `2E` / `33` | `selected_eq_preset` / `custom_eq` | Elite: `1B` parametric EQ, `1D`/`1F` microphone and Bluetooth EQ |
| `37` / `39` | `mic_volume` / `sidetone` | Elite splits sidetone: `38` boom mic, `39` on-ear |
| `43` | `line_out_mode` | |
| `47` / `49` | `stream_mix` / `software_chatmix_status` | |
| `80` | `ux_settings` | |
| `83` / `85` / `89` | screen dim timer / brightness / home screen | |
| `8D` | `set_sonar_present` | Tells the base station Sonar is running |
| `93` | `draw_bitmap` | Screen image, see below |
| `95` | `reload_display` | |
| `B0` | `wireless_settings` | Wireless only |
| `B2` / `B3` | Bluetooth power / call default | Wireless only |
| `B7` | `battery_status` (read) | Headset and spare battery 0–8, charging state |
| `B8` / `B9` / `BD` | ANC / transparency / mode | Elite |
| `BF` / `C1` / `C3` | muted mic brightness / inactivity timer / wireless mode | Wireless |
| `FD` | `restore_factory_default` | Elite |

**The screen.** The base station has a 128 × 64 monochrome screen. `draw_bitmap` is
`RID 93 x y width height` and the image, column-packed with the least significant bit at the top
(`convert-to-column-packed-byte-format-with-LSB-y-flipped`). The API sends it as 1024-byte feature reports,
520 bytes of image per report (`chunk-loop`), then `95` makes the screen show it. This is how GameSense and
Sonar draw on the base station.

**Events.** The base station reports what the user changes on its own knob and menu, so GG can follow: `27`,
`2E`, `31` (custom EQ band), `37`, `39`, `43`, `45` (ChatMix), `47`, `83`, `85`, `89`, `B2`, and `B5` (radio
connection, also sent to Sonar).

## 5. GameBuds

Dongle (`base_arctis_gamebuds_dongle.lisp`): `09` save, `10` firmware (`10 01` ANC chip version), `18`/`19`
EQ preset name and parametric EQ, `20` audio settings, `22`–`25` Bluetooth and 2.4 GHz volume (read / write),
`27` volume limiter, `37` mic volume, `39` sidetone, `AA`/`AB` audio mode, `B0` settings, `B8` ANC, `B9`
transparency, `BD` transparency and ANC mode, `C1` inactivity timer, `C5` wear sensing, `C9` touch control
mapping, `FD` factory reset. Events mirror almost every one of these (the phone app can change them too), plus
`B5` connection and `B7` battery.

## 6. Older headsets

- **Arctis 7 (2017), Arctis 1 Wireless, 7P, 7X.** Report id `06`, 31-byte reports: `01` reset, `09` save,
  `12`/`14` status, `18` battery, `24` ChatMix, `30` mic status, `32`/`33` mic volume, `34`/`35` sidetone,
  `44`/`45` mute light, `51`/`53` inactivity timer, `55` transmitter LED. Firmware and pairing go through the
  Avnera radio chip (`AVNERA` transport, `VMIFW`, `VMIPAIR` chunks).
- **Arctis 9.** `00 op 00` with read = op + `0x10`: `03` custom EQ, `04` timer, `05` mic gain, `06` sidetone,
  `07` surround, `0B` EQ preset, `0D` surround source, `20` info table, `2A`–`2C` Bluetooth. Audio chip:
  Conexant (`CNXT`).
- **Arctis 5 and Arctis Pro (USB).** No command set of their own for audio: GG writes Conexant chip registers
  over HID (`04 40 len …`): sidetone `04 40 02 12 C6`, mic volume `04 40 02 10 10`, noise reduction, DRC and EQ
  profile, then `04 40 01 11 54 9B` to commit. Lighting is a separate set (`03 …` direct write, `05` reset).
- **Siberia (C-Media).** `cmedia_base`: 16-byte reports, 106 chunks, most of them lighting.
- **DTS Headphone:X.** Many headsets include `sshz_dtshpx*`; its `SSHZ_DTSHPX*` transports program the virtual
  surround in GG's own audio driver, not the headset (**Inferred** from the transport not being `HID`).

## 7. Alias microphones

`base_alias_microphones.lisp`: `09` save, `10` firmware, `23` mute (0–1), `33` sidetone (0–10), `A3` reload
lighting, `A7` direct lighting, `AD` ambient lighting.

## 8. Facts that differ from common assumptions

- The same op number is stable across the Nova family for the core settings (`37` mic, `39` sidetone, `09` save,
  `10` firmware, `B0` status), but not for the rest: the volume limiter is `3A` on the Nova 7 and `27` on the
  Nova 5; `B0` is a status read on the Nova 7 and wireless settings on the Nova Pro.
- The Nova Pro family is not `00`-prefixed: report id `06` (Nova Pro) or `01` (Elite) comes first.
- A wireless headset seen by GG is usually two USB devices; the one that takes settings is the dongle, not the
  headset.
- An EQ gain is not sent as a float: GG turns it into half-decibel steps from −10 dB.
