# 🔬 How SteelSeries GG drives its devices

How official SteelSeries GG works inside, reverse-engineered. This half of the documentation describes GG;
the other half, [../opengg/](../opengg/getting-started.md), describes OpenGG. A statement here says what GG
does, not what OpenGG sends: OpenGG's own evidence levels are in
[supported devices](../opengg/reference/supported-devices.md) and
[protocol status](../opengg/reference/protocol-status.md).

The family pages below describe GG 125.0.0 (engine `SteelSeriesEngine.exe` 111.0.0), as it can be read from
the 489 device specifications the engine ships and from captures of the engine at work. They were written
from scratch on 2026-12-07; nothing in them is taken from the earlier GG 80 notes. They describe; they do not
prescribe code. Nothing here is meant to be copied into a driver as is.

## Pages

| Page | Content | State |
|------|---------|-------|
| [The engine and the specification language](engine.md) | How a specification becomes HID traffic: devices, includes, structs, APIs, transports, the JSON dispatch, timing | First version |
| [Keyboards](devices/keyboards.md) | The keyboard families, the commands of each, the on-board profile protocols, the Apex Pro Gen 3 in depth | First version |
| [Mice](devices/mice.md) | The eight mouse command sets, wireless masks, resolution bytes, events, reconnection rewrites | First version |
| [Headsets](devices/headsets.md) | Transmitter/headset pairs, the Nova, Nova Pro, GameBuds and older command sets, EQ encoding, the base-station screen, events | First version |
| [Other devices](devices/other-devices.md) | QcK Prism, Arena speakers, Aeon Pro (8 on-board profiles), Stratus/Nimbus, MSI laptop and monitor lighting, Tobii | First version |
| [Firmware updates and bootloaders](firmware.md) | Shipped images, the Apex legacy application update and full flash byte by byte, engine-handled updates, bootloader ids | First version |

Earlier notes, written before the family pages and kept for the detail they hold:

| Page | Content | State |
|------|---------|-------|
| [Device specifications](specifications.md) | Decrypting the specifications; the `0x1628` command table and profile blob; the lighting engines; the key-binding model; Apex Pro schemas A–F with OpenGG's code paths | Written from GG 80.0.0, every section re-checked against GG 125.0.0 on 2026-12-07; changes marked **GG 125** |
| [System Monitor](system-monitor.md) | GG's `STATS` app: launcher, sensors and line formats, GameSense events, bindings, screener, icons, OLED writes, removal in GG 82 | Rewritten 2026-12-07 from GG 80.0.0 (app 1.0.1.0); the app is gone since GG 82 |
| [Database](database.md) | GG engine, Prism and Sonar SQLite schemas | Read 2026-05; per-key fields 2026-10-15; millimetre tables 2026-10-29 |
| [Product ids](product-ids.md) | Product ids, keyboard control endpoint, command codes | Checked against source 2026-10-20 |
| [Apex 7 captures](captures/apex-7.md) | Apex 7 wired (`0x1612`) GG wire protocol: read/write frames, payload layout, checksum | Frames confirmed 2026-10-20 |
| [Apex Pro TKL 2023 captures](captures/apex-pro-tkl-2023.md) | Apex Pro TKL 2023 wired (`0x1628`): lighting, profile blob, slot map, Frida trace | 2026-10 |

Imported from upstream (Ven0m0's repository) on 2026-12-08, unchanged, with a note on top: there "Confirmed" means
tested on that repository's hardware, which here counts as experimental.

| Page | Content |
|------|---------|
| [Firmware notes](upstream/firmware-notes.md) | Static read (Ghidra) of the Apex Pro TKL 2023 Gen 3 firmware: command handlers, macro records, what a live write does to the RAM profile |
| [GG keyboard APIs](upstream/gg-keyboard-apis.md) | The keyboard APIs of GG's device specifications, read for the 2022 wired family |
| [GG parity](upstream/gg-parity.md) | What GG does for the Apex Pro TKL 2023 and what upstream's CLI covers of it |
| [Apex Pro TKL 2023 captures (upstream)](upstream/apex-pro-tkl-2023-gg-capture.md) | Upstream's longer `0x1628` capture notes: GG's frames, the 2026-11-10 capture, OLED, profile read and write |
| [GG engine GameSense surface](upstream/gg-gamesense-engine.md) | Static read of `SteelSeriesEngine.exe` for its GameSense endpoints |

Generated references. They, the decrypted specifications and the scripts stay **outside the repository**,
in `REA/gg-125/`: the specifications are GG's own content, and one script finds the passphrase. Rebuild the
references with the scripts in `REA/gg-125/tools/`:

| File | Content |
|------|---------|
| `REA/gg-125/index/devices.md` | Every device id in GG: VID:PID, spec file, usage page, lighting and screen type, firmware, includes |
| `REA/gg-125/index/includables.md` | Every shared block and how many devices reach it |
| `REA/gg-125/index/device-apis.md` | For every device: its include chain, its APIs and the engine commands it sends itself |
| `REA/gg-125/index/files/<name>.md` | One page per specification file: structs field by field with offsets, APIs with transports |

## Sources and how sure each statement is

Every statement names its source. The labels:

| Label | Meaning |
|-------|---------|
| **Spec** | Read in a decrypted specification (`REA/gg-125/specs/<file>.lisp`), with the file and the form named. This is what GG's engine is told to do; it is not proof that a device answers as described. |
| **Spec + capture** | The specification agrees with a USB capture of GG at work. |
| **Spec + firmware** | The specification agrees with the device's own firmware (decompiled). |
| **Capture** | Seen in a USB capture of GG; the specification does not explain it. |
| **Inferred** | A reading of the specification that the text supports but does not state; the reasoning is given. |
| **Unknown** | Not answered by any source yet. |

Captures and firmware cited are the owner's (Apex Pro Gen 3, `1038:1640`, firmware 4.16.8); the captures of
other models are in [captures/](captures/apex-7.md).

## Tools

All in `REA/gg-125/tools/`, Python 3, standard library only, data only (no LISP is evaluated):

| Script | Does |
|--------|------|
| `find_passphrase.py` | Finds the specification passphrase in the engine binary (see `REA/gg-125/README.md`) |
| `sexpr.py` | Reader for the specification language |
| `index_specs.py` | Builds `REA/gg-125/index/devices.md`, `includables.md`, `device-apis.md`, `specs.json` |
| `file_pages.py` | Builds `REA/gg-125/index/files/*.md` |
| `command_table.py FILE…` | Prints the command table of the files named |
| `device_struct.py DEVICE STRUCT [--fs]` | Lays out a struct as one device sees it, through its include chain |
| `device_api.py API[,API…] DEVICE…` | Leading bytes and report of named APIs, as each device sees them |

Run each with `python -I tools/<script>` from `REA/gg-125`.
