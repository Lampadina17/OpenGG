# 🗃️ File formats

JSON files are UTF-8. Required fields and validation vary by format; do not assume an
unrecognized field will be rejected or preserved.

## On-board decode report

Written by `opengg onboard read --out` and `opengg onboard decode --out`. Read by
`opengg onboard encode` and `opengg onboard write`.

Common top-level fields:

| Field | Type | Meaning |
|-------|------|---------|
| `product_id` | number | USB PID, decimal. |
| `product` | string | Model name from the device table. |
| `firmware` | string | Firmware version read from the keyboard. |
| `slot` | number | Zero-based slot the image came from. |
| `schema` | number | Schema word at payload offset 0 (`11` = `0x000B`, for example). |
| `schema_name` | string | Human label of the schema. |
| `name` | string | Profile name stored on the board, decoded. |
| `name_hex` | string | The same bytes, hex. |
| `lighting` | object | Lock/meta/disabled-Win key colours, OLED illumination, dimmers, timeouts. |
| `button_mappings` | array | Offset, HID code, function number, function name, binding, key codes, macro index. |
| `wheel_mappings`, `button_meta_mappings`, `wheel_meta_mappings` | arrays | The other three binding tables. |
| `meta_toggle_hid` | number | HID code of the META toggle. |
| `oled` | object | OLED settings and image data. |
| `rapid_tap` | object | Rapid Tap block, where the schema has one. |
| `macro_data`, `macros` | object / array | Raw macro block and decoded macros. |
| `guid`, `guid_padding` | string | Profile identity bytes, hex. |
| `crc_stored`, `crc_computed`, `crc_ok`, `crc_region_len` | numbers / bool | Checksum as stored, as computed, whether they match, and the covered length. |
| `payload_len` | number | Payload length in bytes. |
| `source` | string | Where the report came from (read, file, backup). |

Schema `0x000F` reports (Apex Pro 2024) additionally carry the Pro settings:

```json
{
  "read_only": false,
  "source": "onboard-read",
  "button_second_actuation_mappings": [],
  "hall_thresholds": { "keys": [ { "hid": 4, "h": 0, "l": 0 } ] },
  "second_actuation_thresholds": { "keys": [] },
  "release_mode": { "keys": [] },
  "rapid_trigger_sensitivity": { "keys": [] },
  "protection_mode": { "keys": [] },
  "protection_mode_sensitivity": { "keys": [] },
  "protection_mode_duration": 0,
  "is_per_key_hall_sens": 0,
  "global_hall_sens_percent": 0,
  "name_null_terminator": 0,
  "decode_notes": [],
  "schema_f_raw": { "0x0000": "0f 00 ..." }
}
```

`schema_f_raw` retains uninterpreted bytes for inspection. Schema `0x000F` encoding and
hardware writes are currently blocked. `read_only: true` marks a document that must not
be written back; the app refuses hardware writes for it.

`opengg onboard encode` recomputes the checksum and ignores `crc_stored`. Use
`--check` against the original `--bin` image to prove the round trip.

## Backup directory

```text
OpenGG-Apex-backup-20261116-143012-123456-00/
├── manifest.json
├── manifest.sha256
├── slot0.bin
├── slot1.bin
└── ...
```

`manifest.json`:

| Field | Meaning |
|-------|---------|
| `format` | Always `opengg-onboard-backup/1`. Another value is refused, not guessed at. |
| `created_unix` | Creation time, Unix seconds. |
| `product_id` | PID the backup was read from. |
| `product` | Model name. |
| `firmware` | Firmware string, when the read returned one. |
| `pulls_per_slot` | Resource windows read per slot (`40` for the full region). |
| `bytes_per_slot` | Image length. |
| `slots` | One entry per slot. |

Each slot entry:

| Field | Meaning |
|-------|---------|
| `config` | GG's 1-based config number. |
| `slot` | Zero-based slot. |
| `file` | Plain file name inside the directory. Path separators are refused. |
| `bytes` | File length. |
| `sha256` | Lowercase hex SHA-256 of the image. |
| `schema` | Schema word at payload offset 0 (`0` for an empty slot). |
| `schema_f` | Whether the image carries the observed Apex Pro 2024 schema `0x000F`. |
| `crc_ok` | `true`/`false` for schema F, `null` otherwise. |

`manifest.sha256` is a hash of `manifest.json` to detect accidental corruption. It is
not an authenticity signature: an attacker who can rewrite both files can forge a
backup. The recovery gate, not the hash, is what stops an unqualified restore.

Loading verifies, in order: format tag, plain file names and containment, length,
SHA-256, recorded schema, and (for `0x000F`) CRC-32/MPEG-2. The first mismatch stops the
load.

## Local profile

`profiles/<name>.json`, written by `opengg profile save`.

```json
{
  "name": "Desk",
  "description": "Evening lighting",
  "keyboard": {
    "effect": { "Static": { "color": { "r": 255, "g": 68, "b": 0 } } },
    "brightness": 70
  },
  "headset": {
    "sidetone": 50,
    "mic_volume": 100,
    "eq_preset": "Flat",
    "auto_off_minutes": 15
  }
}
```

`keyboard` and `headset` are optional. `effect` uses the Rust enum's externally tagged
form (`Static`, `Breathing`, `Spectrum`, `Wave`, `Reactive`, `Gradient`, `Off`, …).
Profile names are sanitized for the filesystem; the `name` field keeps the display name.

These files are not on-board profiles and are not interchangeable with a decode report.

## `device_state.json`

A map from a stable device key to its last state:

```json
{
  "1038:1628:0:SN123:9f3a01c2": {
    "keyboard": {
      "effect": { "Breathing": { "color": { "r": 255, "g": 0, "b": 0 }, "speed": 0.5 } },
      "brightness": 80
    },
    "headset": null
  }
}
```

The key is `{vendor:04x}:{product:04x}:{interface}:{serial}:{path_hash}`. Missing serial
and path fields in older files are tolerated. Writes are atomic: a temporary file is
written and renamed. The daemon flushes dirty state in the background and once more at
shutdown.

Deleting the file clears the saved lighting; it does not change what the keyboard is
showing until the next write.

## Bug report

`opengg bug-report` writes a JSON object:

| Field | Content |
|-------|---------|
| `timestamp` | RFC 3339 UTC. |
| `system_info` | OS name, kernel version, CPU count and brand, total/used memory, uptime. |
| `device_states` | Device ID, summary (name, vendor, product, interface, usage page, serial), stored state and connection flag. |
| `performance_metrics` | `null` unless performance collection is implemented. |
| `recent_errors` | Timestamped messages recorded by the process. |
| `hid_logs` | `null` unless `--include-hid-logs`; then an array of log lines. |

Review before sharing: serial numbers and user paths can be present.

## HID diagnostic log

`logs/opengg_hid_diagnostics_<YYYYMMDD>_<HHMMSS>.log`, created by `--debug-hid` and by
`opengg hid-logs --file`. Plain text, one entry per transfer, followed by a summary at
exit. It is a debugging artifact, not a stable format.
