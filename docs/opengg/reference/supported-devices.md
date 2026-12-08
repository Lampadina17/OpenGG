# Supported devices

OpenGG recognises SteelSeries devices by vendor ID `0x1038` and product ID (PID). This page says, for each one,
how far its support has been checked. A PID in the table does not by itself mean the device works.

## What the evidence levels mean

| Level | Meaning |
|-------|---------|
| **Tested** | Run on that physical model; the owner saw the effect. |
| **Byte-exact with GG** | What OpenGG writes equals, byte for byte, what official GG wrote in a USB capture of the same change. Checked by tests. |
| **Matches GG's specification** | The frame OpenGG sends is the one GG's own device specification defines for that PID (GG 125.0.0, engine 111.0.0, 489 specifications, compared 2026-12-07). Not run on hardware. |
| **Differs from GG** | GG's specification defines a different frame for that PID. Expect it not to work. |
| **Not in GG** | GG 125 has no specification for the PID; the frame comes from a community source and cannot be checked. |

Only one keyboard is tested end to end: the **Apex Pro Gen 3 (2024, `0x1640`)**. Everything else came with the
project and is, at best, checked against GG's specifications.

## Apex Pro Gen 3 (2024), `0x1640`: the reference keyboard

Firmware 4.16.8. Every row is **Tested**.

| Area | What works | Further evidence |
|------|-----------|------------------|
| Key bindings | Any normal key to any normal key, per config | Byte-exact with GG |
| META bindings | A normal key, a media key or nothing | Byte-exact with GG |
| Actuation point | 0.1–4.0 mm in GG's 40 steps, per key or every key of the layout | Byte-exact with GG |
| Dual actuation | A second action (key or media) and a second point, or a second point alone | Byte-exact with GG (captures 0–6) |
| Configs | Read the five configs; switch between them | Every write is read back twice |
| Lighting | Effects, brightness, per-key colours (`0x3A` frame) | Matches GG's specification |
| OLED | System Monitor screens through GameSense (`0x61`), images | `0x61` frame matches GG's System Monitor |
| Backup | `opengg onboard backup` of the five configs | Two reads per config, CRC checked |

Rapid Trigger on/off is written (tested 2026-12-08). Not done yet:
the Rapid Trigger sensitivity, Protection Mode and Rapid Tap. The layout query (`0xF4`) gets no answer on
the test keyboard; the Keybind page then draws ANSI.

Writing is on in every build; see [Desktop app](../guides/desktop-app.md#keybind-page).

OpenGG works from a whitelist (`src/devices/whitelist.rs`): only devices tested end to end get more than the lighting. Today that is
this keyboard. Every other keyboard below gets the lighting only; headsets and mice get nothing. With unsafe mode on, keyboards
with a class of their own, the headsets of the Nova table and the Modern and Rival 600 mice get the support they
inherited (see [configuration](../guides/configuration.md)). The code they
inherited stays in the tree, and the comparison with GG below is where testing one should start.

## Keyboards

"Lighting" compares the colour frame OpenGG sends with GG's. "Protocol" is the on-board profile protocol GG's
specification gives the PID: `macho` (the frames `88`/`03`/`05`/`EB`/`89`) or `apex_2022`.

| PID | Model | GG specification | Protocol | Lighting | Other evidence |
|-----|-------|------------------|----------|----------|----------------|
| `0x1640` | Apex Pro Gen 3 | `apex_pro_2024` | macho | **Tested** | See above |
| `0x1660` | Apex Pro TKL (2024) Cyber | `apex_pro_tkl_2024_cyber` | apex_2022 | **Differs** as `0x1642` (643 bytes after a `0x4B` init; GG 645, no init) | New PID, 2026-12-08 |
| `0x1662` | Apex Pro TKL (2024) Steel | `apex_pro_tkl_2024_steel` | apex_2022 | **Differs** as `0x1642` | New PID, 2026-12-08 |
| `0x1642` | Apex Pro TKL Gen 3 | `apex_pro_tkl_2024` (= TKL 2023) | apex_2022 | **Differs**: `0x40` is right, but OpenGG sends 643 bytes after a `0x4B` init; GG sends 645 bytes, no init | — |
| `0x1644` | Apex Pro TKL Wireless Gen 3, receiver | `apex_pro_tkl_wireless_2024_dongle` | apex_2022 wireless | Matches (`0x61`); OpenGG adds a `0x4B` init GG does not send | A code note records `0x61` working on hardware |
| `0x1646` | Apex Pro TKL Wireless Gen 3, cable | `apex_pro_tkl_wireless_2024_keyboard` | apex_2022 wireless | **Differs**: OpenGG `0x61`, GG `0x21` | Same code note |
| `0x1648` | Apex Pro Mini Gen 3 | `apex_pro_mini_2024` | apex_2022 | Matches (`0x40`, 513 bytes, Mini layout, US keys only) since 2026-12-08 | — |
| `0x1628` | Apex Pro TKL (2023) | `apex_pro_tkl_2022` | apex_2022 | **Tested** (solid colour, one per-key frame); matches GG (`0x40`, 645 bytes) | `[EXPERIMENTAL]` live actuation (`38 61`), profile read (`83 01`), OLED and device queries from GG's spec, tested upstream, not here; unsafe mode |
| `0x1630` | Apex Pro TKL Wireless (2023), receiver | `apex_pro_tkl_wireless_dongle` | apex_2022 wireless | Matches (`0x61`), plus a `0x4B` init GG does not send | — |
| `0x1632` | Apex Pro TKL Wireless (2023), cable | `apex_pro_tkl_wireless_keyboard` | apex_2022 wireless | **Differs**: OpenGG `0x61`, GG `0x21` | — |
| `0x161E` | Apex Pro Mini (2022) | `apex_pro_mini` | apex_2022 | Matches (`0x40`, 513 bytes, Mini layout, US keys only) since 2026-12-08 | — |
| `0x1624` | Apex Pro Mini Wireless, receiver | `apex_pro_mini_wireless_dongle` | apex_2022 wireless | **Differs**: generic `21 FF`; GG `0x61` per-key frame | — |
| `0x1626` | Apex Pro Mini Wireless, cable | `apex_pro_mini_wireless_keyboard` | apex_2022 wireless | **Differs**: generic `21 FF`; GG `0x21` per-key frame | — |
| `0x1610` | Apex Pro (2019) | `apex_pro` | macho | Matches (`0x3A`) | RGB reported not working on Linux (issue #283) |
| `0x1614` | Apex Pro TKL (2019) | `apex_pro_tkl` | macho | Matches (`0x3A`) on Gen 1 firmware; a `90 00` firmware poll picks `0x4B` + `0x40` on Gen 3 firmware, which GG does not send (untested) | Tested upstream, not here (fw 4.8.1, Linux, 2026-12-02/03) |
| `0x1612` | Apex 7 | `apex_7` | macho | **Differs**: generic `21 FF`; GG `0x3A` | On-board read, write and deploy **Tested** (Linux, 2026-10-20) |
| `0x1618` | Apex 7 TKL | `apex_7_tkl` | macho | Matches (`0x3A`) | — |
| `0x1652` | Apex 7 (2024) | `apex_7_2024` | macho | **Differs**: generic `21 FF`; GG `0x3A` | — |
| `0x161C` | Apex 5 | `apex_5` | macho | Matches (`0x3A`) | — |
| `0x1650` | Apex 5 (2024) | `apex_5_2024` | macho | Matches (`0x3A`) since 2026-12-08 | Frame shape from an upstream user report (issue #339) |
| `0x1634` | Apex 9 TKL | `apex_9_tkl` | apex_2022 | Matches (`0x40`, 513 bytes) | — |
| `0x1620` | Apex 9 Mini | `apex_9_mini` | apex_2022 | Matches (`0x40`, 513 bytes, Mini layout since 2026-12-08, US keys only) | — |
| `0x1622` | Apex 3 TKL | `apex_3_tkl` | none | Matches (`00 21 FF` + 8 zones, brightness `0x23`) | Issues #173, #257: RGB not applied; the bytes are not the cause |
| `0x161A` | Apex 3 | `apex_3` | none | Matches for colours (`0x0B`, 10 zones) and brightness (`0x0A`) since 2026-12-08; GG's effects (`0x06`) are not sent | — |
| `0x1616` | Apex 150 | `apex-150` | none | **Differs**: GG uses `0x0B` colours, `0x05` brightness | — |
| `0x0616` | Apex M750 | `apex-m750` | none | Matches (`custom_led_raw`, 513 bytes); solid colour only, though GG's file has the key-to-slot map | Enable sequence: GG's layout read and custom-effect frame, plus one byte GG does not send |

Brightness: the generic driver sends `0x22`. GG's `macho` keyboards use `0x24`, so a brightness change on the
generic models above is not GG's. The Apex Pro (2023/Gen 3) driver scales the colours instead, which needs no
brightness command.

The models marked **Differs** use the generic driver (`KeyboardClass::Generic` in `src/devices/keyboards/models.rs`).
Routing them to the `0x3A` or `0x40` frame OpenGG already builds would bring them in line with GG.

## Headsets

| PIDs | Model | Evidence |
|------|-------|----------|
| `0x2202`, `0x2206`, `0x220A`, `0x223A`, `0x227A` | Arctis Nova 7, 7X, 7P, Diablo IV, WoW | Matches GG's specification (`base_arctis_nova_7_tx`): sidetone `0x39`, mic volume `0x37`, auto-off `0xA3`, status `0xB0` |
| `0x2298`, `0x22A1`, `0x22A4`, `0x22A7` | Nova 7P Gen 2 transmitter, Nova 7 / 7X / 7P "upgrade" ids | In GG 125: `0x2298` is `arctis_nova_7p_gen2_tx` (`base_arctis_nova_7_gen2_tx`); `0x22A1` and `0x22A7` are "upgrade" transmitters; `0x22A4` is the Nova 7X upgrade **receiver** (the headset side, firmware only), so settings sent to it do not match GG. The Gen 2 set keeps `0x37`, `0x39`, `0xA3`, `0xB0` |
| `0x227E`, `0x22AB` | Nova 7 Gen 2, Nova 7 WoW upgrade | `base_arctis_nova_7_gen2_tx`, percent battery. `0x227E` tested upstream (Linux, 2026-10-25), not here |
| `0x12F2`, `0x12F6` | Arctis Nova 4, 4X | GG's `arctis_nova_4_tx`: byte-identical to the Nova 7 TX |
| `0x2232`, `0x2253`, `0x2264`, `0x2269`, `0x226D` | Nova 5, 5X, 5X White, Nova 3 Wireless, 3X Wireless | Sidetone `0..=10`, mic `0..=15`, a gap byte before the battery; no ChatMix on `0x2232` (upstream report) |
| `0x12CB`, `0x12CD`, `0x12FA`, `0x12E0`, `0x12E5`, `0x225D`, `0x12EC` | Nova Pro (wired, Xbox, V2), Nova Pro Wireless (and Xbox, white), Nova 3 | Report ID `06`; battery `06 b7` on the wireless ones; mic `1..=10`; auto-off not sent |
| `0x220E`, `0x2212`, `0x2216`, `0x2236` | Arctis 7+, 7P+, 7X+, 7+ Destiny 2 | Battery `0..=5`, mic `1..=7` |
| Other Arctis and Nova PIDs | Arctis 1/5/7/9/Pro, Nova 1, Nova Pro Omni | Listed by `opengg devices`; never written |

No headset is tested here; upstream tested the Nova 7 Gen 2 `0x227E`. Every headset needs unsafe mode.

## Mice

The "modern" driver sends DPI `0x2D`, polling rate `0x2B`, colour `0x21` and battery `0x92`, with `0x40` added on
a 2.4 GHz receiver.

| PIDs | Model | Evidence |
|------|-------|----------|
| `0x1836`, `0x1838`, `0x183A`, `0x1878`, `0x187A` | Aerox 3, Aerox 3 Wireless (and DLE) | Matches GG's specification |
| `0x1850`, `0x1852`, `0x1854`, `0x185C`, `0x185E`, `0x1860`, `0x1862` | Aerox 5, Aerox 5 Wireless, Destiny 2, Diablo IV | Matches GG's specification |
| `0x1858`, `0x185A`, `0x1874`, `0x1876` | Aerox 9 Wireless, WoW Edition | Matches GG's specification |
| `0x184D`, `0x1848`, `0x184A` | Prime Mini, Prime Mini Wireless | Matches GG's specification |
| `0x1840`, `0x1842` | Prime Wireless | Matches GG's specification |
| `0x183C`, `0x183E` | Rival 5, Rival 5 Destiny 2 | Matches GG's specification (no battery) |
| `0x1870` | Rival 3 Gen 2 | Matches GG's specification (`rival-3-v2`): DPI `0x34` (`batch_xy_resolution`), colour `0x21`, polling `0x2B` |
| `0x1724`, `0x172E` | Rival 600, Rival 600 Dota 2 | rivalcfg's `rival600` profile (interface 0): DPI presets, polling rate, colour per LED, `mouse save --yes`; `0x1724` tested upstream (Linux, 2026-11-25 to 12-04), not here |
| `0x1824`, `0x182C`, `0x182E` | Rival 3, Prime+, Prime | Not driven: GG uses other bytes (`0x03`/`0x05`, `0x61`/`0x11`), and OpenGG leaves them alone |

No mouse is tested here; upstream tested the wired Rival 3 Gen 2 and the Rival 600 `0x1724`. Every mouse needs unsafe
mode. Saving to the mouse's memory (`11 00`) is not implemented on the Modern family; the Rival 600 has its own save.

## How detection works

1. hidapi lists the interfaces with vendor ID `0x1038`.
2. The PID gives the device type and name.
3. The HID collections of one device are merged, so `opengg devices` shows one row per device.
4. The control interface is picked by usage page (`0xFFC0` on the Apex keyboards); `[device]` in `config.toml`
   can pin it.
5. An unknown SteelSeries PID shows as "Unknown SteelSeries Device" and is never written to.

## How the comparison with GG was made

GG ships one encrypted specification per device (`apps/engine/deviceSpecifications/*.edevice`). The method to
read them is in [GG device specifications](../../reconstructed/specifications.md). For each PID the comparison
followed the specification's includes and took the command byte, the report kind and the report size of every
frame, then compared them with the frame OpenGG builds for that PID. Passing the test suite is not hardware
validation, and matching a specification is not either.

See [Protocol status](protocol-status.md) for the evidence behind each command.
