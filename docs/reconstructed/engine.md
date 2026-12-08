# The engine and the specification language

GG does not hard-code its devices. `SteelSeriesEngine.exe` (a Go program) loads one specification per device
family from `apps/engine/deviceSpecifications/*.edevice`, and the specification says what to send, in which
report, and what the answer means. This page explains that machinery; the family pages build on it.

## 1. The files

**Spec.** GG 125 ships **489** `.edevice` files. Each is an OpenPGP message with the armor header
`DESCRIPTOR` instead of `PGP MESSAGE`, encrypted with a passphrase that is two 64-byte constants in the
engine's read-only data, concatenated. In engine 111.0.0 they sit at VA `0x140A19E68` and `0x140A19EA8`
(`REA/gg-125/README.md` explains how `tools/find_passphrase.py` finds them). The encryption protects nothing: the key
ships in the binary, there is no signature, and the engine decrypts every file at start-up.

The plaintext is a LISP dialect (GG's `golisp`). A file holds one of three things:

| Top-level form | Files | Meaning |
|----------------|-------|---------|
| `(device ID …)` | most | A device the engine can open: `ID` is `0xVVVVPPPP` (vendor in the high half, product in the low half). One file often holds two: the application and its bootloader. |
| `(includable …)` | 104 | A shared block, pulled in with `(include "name")`. |
| `(define …)`, `(defmacro …)` only | a few | Helpers. |

Across the 489 files there are **633 device ids** (`REA/gg-125/index/devices.md`). Vendor `0x1038` is SteelSeries;
`0x0111` appears on the Bluetooth side of wireless keyboards and mice.

## 2. A device form

```lisp
(define apex-pro-2024-id 0x10381640)

(device apex-pro-2024-id
    (usage-page 0xffc0)            ; the HID interface the engine opens
    (usage 0x0001)
    (sync-interface 0xffc1 0x0001 4) ; the interface the device reports events on
    (include "base_apex_legacy")   ; shared blocks, in order
    (include "base_apex_pro")
    (define (fw_version_supported) "4.16.8/4.16.8")
    …)
```

(**Spec**, `apex_pro_2024.lisp`.)

- **`usage-page` / `usage`** pick the HID collection the engine opens for commands. Almost every SteelSeries
  device uses the vendor page `0xFFC0`.
- **`sync-interface PAGE USAGE N`** names a second collection the engine *listens* to. What arrives there goes
  to the device's `translate_sync_data`. On the Apex keyboards it carries "the user did something on the
  keyboard" events: a config switched with the keyboard's own key, a macro recorded, an illumination pack
  chosen, a profile saved (**Spec**, `base_apex_legacy.lisp`, `translate_sync_data`, settings `0x01`–`0x13`).
- **`include`** splices a shared block in place. A later `define` replaces an earlier one, so a device file
  includes the generic blocks first and then overrides what differs. A device file can also include *another
  device's* file: `apex_pro_tkl_2024` includes `apex_pro_tkl_2022` and overrides the ids, the firmware range and
  a few tables. (**Inferred** from how the files are written: the device's own `define`s after an include are
  always the device-specific values.)

## 3. Structs and APIs: the core idea

Each operation on a device is a pair with the same name:

- a **`struct`** describes the bytes, field by field;
- an **`api`** says how those bytes travel.

```lisp
(struct load_profile
    (unaligned)
    (field report_id  uint8 (constant 0x00))
    (field command    uint8 (constant 0x89))
    (field profile_id uint8 (range 1 5)))
(api load_profile
    (api-write HID
        (chunk HIDIO 65 payload)                  ; send the struct in a 65-byte output report
        (chunk HIDSLEEP 4 (uint32-to-bytes 250)))) ; then wait 250 ms
```

(**Spec**, `base_apex_legacy.lisp`.)

The rest of GG calls an operation **by name with JSON**. In the specs themselves:

```lisp
(write-to-device (get-pid-for-device-write) (lisp->json {start_driver_mode: {}}) #t)
(read-from-device (get-pid-for-device-write) "{\"fw_version\": []}")
```

The key of the JSON map is the API name, its value fills the struct's fields (constants fill themselves), and
for a read the answer comes back as JSON shaped by the struct. **Inferred**, firmly: every
`write-to-device` / `read-from-device` in the 489 files uses a key that is an API of that device, and the
answers are read back through the field names of the struct of the same name. (Checked over every device: the
only keys that are not an API in the generated index are `fw_update_full_flash` and `fw_update_apps_only`, and
both are APIs too, defined by the `macho-fw-update-api-macro-*` macros, which the index does not expand.)

So the user interface never builds bytes. It sends `{"load_profile": {"profile_id": 2}}`, and the
specification decides that this is `00 89 02` in a 65-byte report followed by a 250 ms pause.

### Struct features

| Form | Meaning |
|------|---------|
| `(field NAME TYPE opts…)` | One field. Types: `uint8/16/32`, `int8/16/32`, `float`, `bytearray (size N)`, or another struct's name. Little-endian (**Spec + capture**: the CRC and the `uint16` lengths of the macho frames match the owner's captures). |
| `(constant V)` | The field is always `V`; the caller does not give it. |
| `(range A B)`, `(values …)` | Valid values, checked before sending. |
| `(repeat N)` | An array of `N` elements. |
| `(outgoing …)` / `(incoming …)` | A struct whose request and answer differ. `fw_version_kb` sends `00 90 00` and reads back `report_id` plus a 64-byte version string. |
| `(unaligned)` | Packed, no padding. |
| `(derived-struct NEW OLD (constant-replacement f v))` | A copy with one constant changed: the five on-board profile slots are one struct and four derived ones. |
| `(fields-from-struct S)` | Splices another struct's fields. |

### API features

| Form | Meaning |
|------|---------|
| `(api-write TRANSPORT chunk…)`, `(api-read TRANSPORT chunk…)` | What a write or a read does. An API can have both: `layout` writes `00 74 …` and reads with byte 1 replaced by `0xF4`. |
| `(derived-api NEW OLD)` | Same steps under another name (the five slots again). |
| `(api-let …)`, `(api-let* …)` | Values computed from the payload first (a file id, a CRC). |
| `(chunk-loop N …)` | Repeat the chunks `N` times, with `loopcount` counting from 0. |
| `(write-chunk …)`, `(read-chunk …)` | Inside a mixed API: this chunk is sent, or sent and answered. |
| `(mixes-reads-writes)` | The API interleaves writes and reads. |
| `(read-chunks-byte-specifiers …)` | Which bytes of which answers make up the result (the profile reads assemble a file from many answers this way). |
| `(api-finally …)` | Always run at the end, even after a failure. The on-board profile APIs use it to restore the normal pacing. |
| `(api-on-write-success …)`, `(api-on-read-success …)` | Run after success. |
| `(cache-exempt)` | Always send, even if the engine believes the device already holds this value. Without it the engine skips a write whose payload equals the cached one. (**Inferred** from the name and from which APIs carry it: layout, profile writes, region.) |

## 4. Transports and chunks

The transport after `api-write` / `api-read` says who carries the bytes:

| Transport | Uses | Meaning |
|-----------|------|---------|
| `HID` | 2135 | The device's HID interface. |
| `SSE` | 403 | Handled inside the engine, not sent as such. Firmware updates (`SSFW*` chunks) and helpers that talk to GG's kernel driver (**Spec**: "communicate with the kernel driver. Hence, the SSE protocol type instead of HID", `rival-*` files). |
| `READCONST` | 45 | Nothing is sent; the API answers from constants. `standard-boilerplate` gives every device a `fw_version` that answers 1.0 this way until the device file replaces it. |
| `AVNERA`, `CNXT`, `BERENA`, `SSHZ_DTSHPX*` | 91 | Audio chips (headsets, the Arena speakers, DTS Headphone:X). See [Headsets](devices/headsets.md). |
| `HIDIO` as a transport | 4 | Rare spelling, seen in a few older files. 4 more `api-write` forms have their transport computed, not written. |

The chunk kind says what one step does. The ones that matter for keyboards:

| Chunk | Meaning |
|-------|---------|
| `HIDIO N` | An N-byte **output** report; when the API reads, the answer is the next **input** report. 65 bytes is report id 0 plus 64. |
| `HIDFEATURE N` | An N-byte **feature** report (set, or get when reading). Sizes seen: 513, 643, 645, 642, 1025. |
| `HIDCONFIG 12` | Not sent: sets the engine's pacing for this device. Three `uint32`: time between commands (ms), file-access mode, USB timeout (ms). |
| `HIDSLEEP 4` | Not sent: wait the `uint32` milliseconds. |
| `HIDNOW`, `HIDIONOFAIL` | Variants of `HIDIO` (**Inferred** from the names: send at once; do not fail on a missing answer). Used around firmware updates and resets. |
| `READCONST N` | The constant answer. |

## 5. Pacing

**Spec**, `standard-boilerplate.lisp`: every device starts with 10 ms between commands, read-write access and a
500 ms USB timeout, and `standard-init` sends `{"hidconfig": []}` after `init-sleep-length` (100 ms by default)
to apply them. Device files change these:

| Family | Between commands | Init wait | After a deploy |
|--------|------------------|-----------|----------------|
| Apex legacy (`base_apex_legacy`) | 10 ms | 1000 ms | 50 ms |
| Apex 2022 wired | 10 ms (13 ms for on-board feature reports) | — | — |
| Apex 2022 wireless | 1 ms | 1000 ms | 100 ms |

During an on-board profile transfer the specs drop the gap to 1 ms, and raise the timeout to 5000 ms for the
erase step only (see [Keyboards](devices/keyboards.md#23-on-board-profiles)).

## 6. Life of a device in the engine

From `standard-boilerplate.lisp` (**Spec**):

1. **`init`**: `standard-init` (wait, apply pacing), then the device's `custom-init`. On the Apex legacy
   keyboards `custom-init` reads the firmware version up to ten times, decides whether the firmware is supported
   and which on-board profile schema it speaks, reads the layout, and sends `start_driver_mode` (`00 6C 00 01`).
2. **`post-init`**: notifications to GG's core (Discord certification, region write-back on the 2022 keyboards).
3. **Deploys**: GG applies a configuration by calling APIs by name, then `post_deploy` (optionally
   `save_to_flash`, then a short sleep).
4. **Events from the device** arrive on the sync interface and go through `translate_sync_data`, which may read
   the device again and pass results to GG's core with `device-event … PROCESSINCORE` (`switchConfig`,
   `syncDataToConfig`, `reconnectDevice`, …).
5. **System hooks**: `on-system-suspend`, `on-system-resume`, `on-lid-close`, `on-lid-open`, `on-fw-update`.

`device-event … PROCESSINCORE` is the way back from a specification to GG's core (the user interface and its
database). The specification never touches the database itself.

## 7. Types and the interface object

`standard-boilerplate` defines `device-type` from `base-device-type`, `base-lighting-type`, `base-tactile-type`,
`base-screen-type` and `additional-device-type-identifiers`, plus `screened-WxH` when the device has a screen.
Many recent specs leave `base-device-type` at `'none`; the user interface must take the family from elsewhere
(**Inferred**: 167 device ids reach no `base-device-type` other than `none`). For that reason the index groups
devices by file name, and says so.

`(interface)` returns an object (`proto*:` for inheritance) with behaviour the engine asks for by key, for
example `get-screen-write-command-frame:` on keyboards with a screen. On the Apex Pro Gen 3 it builds the OLED
frame `{gamesense_oled_display: {data: …}}` from a 640-byte image (**Spec**, `apex_pro_2024.lisp`).

## 8. Firmware support

`fw_version_supported` names the firmware the specification is written for (`"4.16.8/4.16.8"` on the Apex Pro
Gen 3: keyboard MCU / lighting MCU). `required-fw-range` is the minimum the engine accepts for full support
(`">=3.8.12"` on the Apex legacy family), and `requires-full-flash` the range that needs a full flash rather
than an application update (`"<3.8.12"`). Below the range, `is-supported-version` is false and, for example,
on-board profile writes are skipped (`write-onboard-profile` starts with `(when (is-supported-version) …)`).
