# Firmware updates and bootloaders

How GG 125 updates device firmware. Read [The engine](engine.md) first. Labels as in the README; nothing
on this page was observed during a real update.

> Firmware writes are the riskiest operation GG performs. This page describes them; it is not a procedure.
> A wrong or interrupted full flash can leave a device in its bootloader or worse.

## 1. Two ways a specification updates firmware

1. **Spelled out in the specification.** Every report is listed in the specification; the engine only
   executes it. Only the Apex legacy ("macho") keyboards do this (`base_apex_legacy.lisp`).
2. **Handed to the engine.** The `fw_update` API writes over the `SSE` transport with one `SSFW…` chunk: the
   specification gives a header (product ids, file ids, file name) and code inside `SteelSeriesEngine.exe`
   does the rest. The HID traffic of these updates is **not in the specifications** (**Unknown** until the
   engine or a capture is studied).

Both report progress through `SSFWSTATUS 8` chunks (`FW_STARTED`, `FW_PROGRESS` with a percentage,
`FW_FINISHED`).

## 2. Where the firmware comes from

GG ships the images: `C:\Program Files\SteelSeries\GG\apps\engine\firmware\<id>\`, where `<id>` is the device
id in decimal (310 folders, 139 MB in GG 125). For the Apex Pro Gen 3 (`0x10381640` = `272111168`):

| File | Size | Used by |
|------|------|---------|
| `keyboard-app.bin` | 118 784 (`0x1D000`) | Application update, keyboard MCU |
| `lighting-app.bin` | 118 784 (`0x1D000`) | Application update, lighting MCU |
| `layout.bin` | 1 024 (`0x400`) | Application update, layout file |
| `firmware-apex-pro-2024-v4.16.8.bin` | 1 048 576 (`0x100000`) | Full flash from the bootloader |
| `version.json` | | `"firmware_version": "4.16.8/4.16.8"` |

The sizes are exactly the specification's `fw_size` (`0x1D000`), `layout_size` (`0x400`) and `fs_size`
(`0x100000`) (**Spec**, checked against the installed files).

## 3. Apex legacy ("macho") keyboards

### Which update

`fw_update` reads the keyboard firmware version, then (**Spec**, `base_apex_legacy.lisp`):

- version in `requires-full-flash` (`"<3.8.12"`): **full flash** (`fw_update_full_flash`);
- otherwise: **application update** (`fw_update_apps_only`).

The bootloader device (`1641` for the Apex Pro Gen 3, `apex_pro_2024.lisp`) only has the full flash: "full
flashes only in bootloader mode".

### Application update

Three files, written with the **same file protocol as the on-board profiles** (see [Keyboards](devices/keyboards.md)): `88`
opens a file, `03` writes half a kibibyte in a 643-byte feature report, `05` pushes each kibibyte.

| Step | Bytes | Notes |
|------|-------|-------|
| Pacing | `HIDCONFIG`: 5 ms between commands, timeout 5000 ms | Long timeout for the open |
| Open layout | `00 88 00 0A 00` (answered) | File `0x000A` |
| Write | `00 03 00 off16 00 02 data[512]` ×2, then `00 05 00 0A 00 off32 00 04` | 1 KiB per round, 1 round |
| Open lighting | `00 88 00 03 00` | File `0x0003` |
| Write | as above, 116 rounds | `lighting-app.bin` |
| Open keyboard | `00 88 00 02 00` | File `0x0002` |
| Write | as above, 116 rounds | `keyboard-app.bin` |
| Restart | `00 01` (`HIDIONOFAIL`: no answer expected) | |

So the firmware files are `0x0002` (keyboard application), `0x0003` (lighting application) and `0x000A`
(layout), next to the profile files `0x0201`+slot and `0x0301`+slot. (**Spec**; the profile half of this
protocol is confirmed on hardware, the firmware half is not.)

### Full flash (bootloader)

| Step | Bytes |
|------|-------|
| Pacing | 6 ms between commands |
| Wait | 100 ms |
| Erase | `00 08 00 00 00` (file `0x0000`) |
| Wait | 3000 ms |
| Write, ×4096 | `00 03 00 off16 00 01 data[256]` (643-byte feature report), then `00 05 00 00 00 off32 00 01` |
| Restart | `00 01` |

The whole 1 MiB image goes to file `0x0000` in 256-byte steps. Unlike the application update, there is no
`88` open: `08` comes first. (**Spec**.) The 16-bit offset in the `03` frame cannot address 1 MiB; it carries
only the offset inside the current step (always 0 here), while the `05` push carries the 32-bit position
(**Inferred** from `macho-write-payload` and `macho-push-payload`).

## 4. Engine-handled updates

| Chunk | Header size | Used by |
|-------|-------------|---------|
| `SSFWFIZZ` | 522 | 2022–2024 keyboards (Apex Pro TKL 2022/2024, Mini, Apex 9, Apex 3 TKL), Aerox 3 / 5, Aeon Pro |
| `SSFWFIZZFEATURE` | 529 | GameBuds, Nova 3 Wireless, Nova 5, Nova Elite, Aeon Pro |
| `SSFWBATCHFIZZ` | 574 | Aerox 3 Wireless Gen 2 |
| `SSFWARCTISNOVA7GEN2` | 531 | Nova 7 family, Gen 2 and "upgrade" |
| `SSFWNOVAPROWIRELESS*` | 520 | Nova Pro Wireless (MCU tx/rx, DSP, QCC Bluetooth) |
| `SSFWSENSEIRIVALPRO` | 522 | Sensei / Rival Pro |
| `SSFWKLC`, `SSFWKLCV2` | 280, 272 | MSI laptops and monitors, QcK Prism cloth |
| `SSFW` | 520 | Older Apex, Rival 300 family, Kinzu, Rival bootloaders |
| `SSFWLEGACY` | 520 | Oldest Apex, Sensei RAW, Siberia 840 |
| `SSFWGENERIC` | 280 | Apex M400/M500, Rival 500/600/700/710 |
| `HOLTEKFW` | 520 | Holtek-based Apex 100/150, Rival 100–110, Rival 300S |
| `VMIFW`, `AVNERAFW`, `LIGHTXFW` | 268, 268, 1034 | Avnera radio chips (Arctis 1/7/9 lines, Nimbus+) |
| `BERENAFW` | 268 | Nova Pro, Nova 3, Arena speakers (audio chip) |

**The Fizz header** (Apex Pro TKL 2022, `apex_pro_tkl_2022.lisp`): `pid uint32 (0x1628)`,
`blpid uint32 (0x1629)`, `fs_id 01`, `fs_file 02`, then the file name in 511 bytes and a terminating zero. The
Nova 7 header adds a block size (52), a report id, the bootloader mode (MCU 0 or Bluetooth 1) and a
read-acknowledge flag (`create_fw_update_payload`, `base_arctis_nova_7_rx.lisp`). Each target firmware is named
by `fw_version_supported` and, on the headsets, by separate MCU and Bluetooth file names (Nova 7 rx: MCU 2.31,
Bluetooth 2.29).

## 5. Bootloaders

235 device ids in the index are bootloaders. A bootloader id is usually the application id + 1 (`1640` →
`1641`, `1628` → `1629`, `2200` → `2201`). Its device form sets `get-main-product-id` to the application, so GG
shows one device, and contains only what an update needs: the `fw_update` API and a fake `fw_version` of
`0.0.0.0` on the Rival bootloaders. When a device shows up as its bootloader, GG can offer the full flash again, which is how an interrupted update
is resumed (**Inferred** from the bootloader forms holding only `fw_update`).

## 6. Facts that differ from common assumptions

- The Apex legacy firmware update is not a separate protocol: it reuses the on-board profile file commands
  (`88`/`03`/`05`) on file ids `0x0002`, `0x0003`, `0x000A`.
- Only a full flash needs the bootloader; an application update runs on the normal device and ends with `00 01`
  (restart).
- For every family other than the Apex legacy one, the update bytes are produced by engine code, not by the
  specification: the specifications alone cannot document them.
