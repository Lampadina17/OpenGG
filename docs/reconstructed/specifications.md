# SteelSeries GG device specifications — the deobfuscated wire protocol

Everything in this file was read out of the SteelSeries GG installation
(GG **125.0.0**, engine `SteelSeriesEngine.exe` 111.0.0) after decrypting GG's own device
specifications; the decrypted files are kept outside the repository, in `REA/gg-125/specs`. Each
statement is labelled **observed** (read in a file or a binary) or **derived** (computed
from observed values, with the arithmetic shown). Nothing here comes from the internet.

An earlier version of this file was written from GG 80.0.0. On 2026-12-07 every section was
re-checked against GG 125: the protocol facts below hold in GG 125 unless a paragraph says
otherwise, and the changes are marked **GG 125**. A family-by-family description of how GG drives
keyboards, mice, headsets and the other devices, written from GG 125 alone, is kept with the
decrypted files (`REA/gg-125/docs`).

The GG device specifications are the single most useful artefact of the whole
installation: they are GG's own, per-device description of the HID wire protocol —
command bytes, payload layouts, key tables, lighting zones, OLED geometry — written in
GG's internal Lisp dialect.

---

## 0. How the device specifications were read

### 0.1 The envelope

`apps/engine/deviceSpecifications/*.edevice` in the GG installation — **489 files** in GG 125
(424 in GG 80), one per device or per device family, together about 6.5 MB encrypted. Each file is an ASCII-armored
**OpenPGP message**, symmetrically encrypted:

```
-----BEGIN DESCRIPTOR-----

wx4EBwMI1Ul8RE8PCWJgUxeOiErTKw1gXI6bBo4D7rbS5wGrs5j9pZwiELb5wbxp
7JT1XaK+gwFyr6KfdklWutPO3bEnul5Yc0hLD83WsKkvbW2p6kT4vqvMyl+q9Rja
...
=my2o
-----END DESCRIPTOR-----
```

The armor header is `DESCRIPTOR`, not `PGP MESSAGE`; the payload is a standard OpenPGP
SKESK + SEIPD pair:

```
symkey enc packet: version 4, cipher 7 (AES-128), aead 0, s2k 3, hash 8 (SHA-256)
    salt D5497C444F0F0962, count 65536, seskey 128 bits
encrypted data packet: mdc_method 2
```

(The packet dump is of a GG 80 file. **GG 125:** all 489 files carry the same version-4
symmetric-key packet, cipher 7, iterated and salted S2K, SHA-256; the salts differ per file.
OpenPGP cipher 7 is AES-128; the earlier version of this file called it AES-192.)

### 0.2 The passphrase is in the engine

**Observed** (engine 80.0.0; the function names are still present in engine 111.0.0).
`SteelSeriesEngine.exe` (a Go program, `github.com/steelseries/engine`)
carries the package `github.com/steelseries/engine/pkg/utils/fileencryption`. Its
function `DecryptDeviceFile` (`0x140579DE0` in engine 80, 423 bytes) builds the prompt callback of
`openpgp.ReadMessage` from two 64-byte constants in read-only data; the closure
`DecryptDeviceFile.func1` (`0x140579FA0`) concatenates them with
`runtime.concatstring2`:

```
140579fb3  48 8d 1d 2a b2 79 00   lea rbx, [rip+0x79b22a]   ; first constant
140579fba  b9 40 00 00 00         mov ecx, 0x40             ; length 64
140579fbf  48 8d 3d 5e b2 79 00   lea rdi, [rip+0x79b25e]   ; second constant
140579fc6  48 89 ce               mov rsi, rcx              ; length 64
140579fc9  e8 32 b1 ad ff         call runtime.concatstring2
```

So the passphrase is the concatenation of the two constants.

| constant | VA in engine 80.0.0 | VA in engine 111.0.0 (GG 125) | content |
|---|---|---|---|
| 1 | `0x140D151E4` | `0x140A19E68` | `<redacted>` (64 bytes) |
| 2 | `0x140D15224` | `0x140A19EA8` | `<redacted>` (64 bytes) |

The constants themselves are not published here: read them from your own copy of the engine.

**GG 125.** The instruction pattern above does not occur in engine 111.0.0, and the addresses an
earlier note gave for "engine 111" (`0x140D151E4`, `0x140D15229`) are wrong for that build. The
constants were found instead by scanning the binary for pairs of RIP-relative loads of 64-byte
printable strings next to a `0x40` length and testing each pair as the passphrase; the pair above
decrypts all 489 files. Addresses move with every engine build: find them again rather than reuse
them.

### 0.3 Research extraction

The research script read the engine as a byte container (no execution), pulled the
two constants out of `.rdata`, derived the passphrase and called `gpg --decrypt`
on each file. **424 of 424 decrypted** with an intact MDC in GG 80, **489 of 489** in GG 125.
The plaintext is LISP.
The script is no longer shipped; the resulting protocol notes and Rust tables are
stored in the project and do not require GnuPG to build.

### 0.4 What the encryption is worth

None. The passphrase is a constant inside the binary that ships with the product, there
is no public key, no signature, and the MDC only protects against corruption. The armor
keeps casual users and casual copy-paste out; it is not security. GG's own engine
decrypts every file at start-up.

---

## 1. The dialect

The plaintext is **LISP** (GG's `golisp` sandbox dialect). A file is a list of forms:

```lisp
(includable
    (include "standard-boilerplate")
    (include "lighting-type-keyboard")
)
```

The vocabulary that matters:

| form | meaning |
|---|---|
| `(device <usb-id> (usage-page 0xffc0) (usage 0x0001) …)` | declares the device and its HID identity |
| `(struct NAME (unaligned) (field f uint8 (constant 0x3A)) …)` | a wire structure; the field list *is* the byte layout |
| `(api NAME (api-write HID (chunk HIDFEATURE 645 payload)))` | an operation; `HIDFEATURE` / `HIDOUTPUT` / `HIDINPUT` / `READCONST` are the transports |
| `(write-chunk …)`, `(read-chunk …)`, `(chunk-loop n …)` | the chunked read/write helpers |
| `(derived-struct …)`, `(fields-from-struct …)` | struct composition |
| `(define (get-main-product-id) …)`, `(define (report-id) 0)` | device constants |
| `(device-profile-macro)` | a **built-in** that defines the `device_profile` struct |
| `(support-onboard-profiles)`, `(current-profile-schema)` | the on-board profile machinery |

`struct` is the important one: **a struct declaration is a byte-exact wire layout**,
with `(unaligned)` meaning no padding and `(constant 0xNN)` fixing a byte.

---

## 2. The link mask — why the same command has two byte values

**Observed.** The wireless families do not use a fixed command byte. They OR a mask
into it:

```lisp
;; base_apex_2022_wireless.edevice.lisp
(define (write-op-mask) (binary-or write-mask (device-identifier-mask)))
(define (write-op op) (binary-or (write-op-mask) op))
```

`device-identifier-mask` is **`0x40` on the 2.4 GHz dongle / receiver** and **`0x00` on
the peripheral itself** (mouse, keyboard, Bluetooth side):

| file | mask |
|---|---|
| `apex_pro_tkl_wireless_dongle.edevice.lisp` | `0x40` |
| `apex_pro_tkl_wireless_keyboard.edevice.lisp` | `0x00` |
| `apex_pro_tkl_wireless_bluetooth.edevice.lisp` | `0x00` |
| `aerox_5_wireless_dongle.edevice.lisp` | `0x40` |
| `aerox_5_wireless_mouse.edevice.lisp` | `0x00` |

**Derived.** A command written as `(write-op 0x21)` appears on the wire as `0x21` when it
goes to the device and as `0x21 | 0x40 = 0x61` when it is tunnelled through the
receiver. This single rule explains every "the wire byte clashes" entry in
`docs/opengg/reference/protocol-status.md`:

| repo claim | GG's rule |
|---|---|
| `MousePollRateCommand` `0x2B`, `0x6B` on a receiver PID | `0x2B \| 0x40 = 0x6B` |
| `MouseColorCommand` `0x21`, `0x61` on a receiver PID | `0x21 \| 0x40 = 0x61` |
| `Apex2023DirectWireless` `0x61` | `direct_write` = `(write-op 0x21)` on the 2022 wireless base → `0x61` on the dongle |

The dongle is itself a HID device with `usage-page 0xffc0`, `usage 0x0001` and a vendor
sync interface `(sync-interface 0xffc1 0x0001 4)`; the STM tunnel prepends
`device-identifier-mask | 0x05 = 0x45`.

**This should replace the per-model byte tables in `src/devices/hid_reports.rs` with one
mask.**

---

## 3. Apex Pro TKL 2023 (`0x1628`) — the full command table

Files: `apex_pro_tkl_2022.edevice.lisp` → includes `base_apex_2022_tkl_layout_lighting_with_oled`
and `base_apex_2022_wired`. The 2024 TKL `0x1642` includes `apex_pro_tkl_2022` and
therefore inherits the whole protocol.

Device constants (observed):

```lisp
(define (report-id) 0)
(define (input-report-size) 65)      ;; 64 bytes + report ID
(define (output-report-size) 65)
(define (feature-report-size) 645)    ;; 644 bytes + report ID
(define (time-between-commands) 10)
(define (time-between-commands-onboard-override) 13)
(define (macro-data-size) 9600)
(define (num-firmware-analog-keys) 70)
(define (num-firmware-mechanical-keys) 24)
```

**Derived** counts from `device-key-idx-to-hid` (100 entries, 3 zero, 6 in
`device-ignore-hid-codes`): `num-keys = 91`, `num-analog-keys = 68`.

### 3.1 Feature reports (645 bytes)

| API | bytes | direction | payload |
|---|---|---|---|
| `direct_write` | `00 40 <len> [hid R G B]×n` | write | 3 + 91·4 = 367 used, zero padded to 645 |
| profile push | `00 03 01 <0x80+slot> <size u16> <offset u32> <data>` | write | 509 used, 25 chunks |
| profile pull | `00 83 01 <0x80+slot> <size u16> <offset u32>` | read | 9-byte request |
| `mappings` | `00 36 <layer> <count> [<hid fn k0..k3>×6]` | write | 640 max |
| macro payload | `00 37 <offset/4 u16> <len/4 u16> <data>` | write | 606 used |
| `read_macro_data` | `00 B7 <offset/4 u16> <len/4 u16>` | read | 6-byte request |
| `read_button_mappings` | `00 B6 <layer> <count> …` | read | 640 |
| `hall_thresholds` | `00 38 61 44 00 [hid h l]×68` | write | 209 |
| `second_actuation_thresholds` | `00 38 61 44 02 [hid h l]×68` | write | 209 |
| `release_mode` | `00 38 62 44 [hid mode]×68` | write | 140 |
| `rapid_trigger_sensitivity` | `00 38 65 44 [hid sens]×68` | write | 140 |
| `oled_display` | `00 38 83 00 <640 B>` | write | 644 |
| `oled_direct_write` (GameSense) | `00 1F 81 <640 B>` | write | 643 |

### 3.2 Output reports (65 bytes)

| API | bytes |
|---|---|
| `clear_direct_write` | `00 41` |
| `write_region_id` | `00 75 <region_id>` |
| `meta_toggle_hid` | `00 35 <code>` |
| meta bitmap | `00 3C <32-byte mask>` |
| erase profile slot | `00 02 01 <0x80+slot>` |
| `load_profile` (deploy) | `00 B2 <slot 0..4>` |
| `set_profile_volatile` | `00 34 <0/1>` |
| `rapid_tap_enable` | `00 38 66 <0/1>` |
| `rapid_tap_pairs` | `00 38 67 <count> [<idx-1 hid1 hid2 mode\|0x80 rsv rsv>×6]` |
| `oled_reset_direct_write` | `00 1F 82` |
| `hidconfig` | 12 bytes: time-between u32, file-access u32, max-usb-timeout u32 |

### 3.3 Input reports (65 bytes)

| API | request | answer |
|---|---|---|
| `read_layout` | `00 F2` | `00 F2 <err> <layout 0..2>` |
| `read_region` | `00 F5` | `00 F5 <err> <region 0..2>` |
| `fw_version` | `00 90 00` | `00 90 00 <62-byte version string>` |
| profile validation | `00 B1 <slot>` | not modelled |

### 3.4 The per-key lighting frame (`0x40`)

```lisp
(struct direct_write_block (unaligned)
    (field hid uint8) (field red uint8) (field green uint8) (field blue uint8))

(struct direct_write (unaligned)
    (field report_id uint8 (constant (report-id)))
    (field command uint8 (constant 0x40))
    (field length uint8 (range 0 (num-keys)))
    (field keys direct_write_block (repeat (num-keys))))

(api direct_write (api-write HID (chunk HIDFEATURE (feature-report-size) payload)))
```

| buffer | wire | field |
|---|---|---|
| 0 | — | report ID `0x00` |
| 1 | 0 | command `0x40` |
| 2 | 1 | `length` — number of valid blocks |
| 3 + 4·i | 2 + 4·i | `hid` |
| 4 + 4·i | 3 + 4·i | `red` |
| 5 + 4·i | 4 + 4·i | `green` |
| 6 + 4·i | 5 + 4·i | `blue` |
| 7…644 | 6…643 | zero padding |

**This is byte-for-byte the layout `DirectFrameCommand` in
`src/devices/hid_reports.rs` already implements.** The struct allows up to 91 blocks;
GG sends 84 — the `all` lighting zone minus the ISO-`#` key `0x32`:

```lisp
;; base_apex_2022_tkl_layout_lighting.edevice.lisp
all: (append (interval 0x04 0x45) (interval 0x49 0x52) (interval 0xE0 0xE7) '(0xF0))
```

**Derived:** 66 + 10 + 8 + 1 = 85 usages, minus `0x32` = 84 = the `0x54` count byte the
repo's capture recorded. `WIRED_2023_KEYS` in `apex_pro/tkl_2023/mod.rs` is exactly that set.

---

## 4. The on-board profile blob of the `0x1628`

### 4.1 Three schemas, picked by firmware version

```lisp
;; apex_pro_tkl_2022.edevice.lisp
(define (device_schema_6_fw_range) ">=1.14.0")
(define (device_schema_7_fw_range) ">=1.17.6")
(define (device_schema_8_fw_range) ">=1.19.0")
```

`supported-profile-device-schemas = (4 5 6 7 8)`; the profile (non-device) schema is
always `3`.

### 4.2 Schema 8 — the one the repo's device runs (firmware 1.19.7)

| offset | size | field |
|---|---|---|
| 0 | 4 | `schema` u32 (= 3) |
| 4 | 24 | `name` |
| 28 | 48 | `lighting` (`lighting_profile`) |
| 76 | 4 | `meta_key_phys_hid` u32 |
| 80 | 500 | `button_mappings` — 100 × `profile_key_mapping` (5 B) |
| 580 | 500 | `button_meta_mappings` — 100 × 5 B |
| 1080 | 1624 | `device_profile` (`device_profile_schema_8`) |
| 2704 | 9600 | `macro_events` |
| 12304 | 16 | `guid` |
| **12320** | **4** | **`crc` u32** |

`device_profile_schema_8`:

| offset | size | field |
|---|---|---|
| 1080 | 4 | `device_profile_schema` u32 (= 8) |
| 1084 | 70 | `sensitivity_h` — actuation point, one byte per slot |
| 1154 | 70 | `sensitivity_l` — reset point |
| 1224 | 12 | `zone_levels` — 3 × u32, default `(4 4 4)` |
| 1236 | 70 | `zone_key_subscriptions` |
| 1306 | 704 | `multi_actuation` (`multi_actuation_v2`) |
| 2010 | 640 | `oled` |
| 2650 | 51 | `rapid_tap` |
| 2701 | 3 | padding |

`multi_actuation_v2`:

| offset | size | field |
|---|---|---|
| 1306 | 70 | `sensitivity_h` |
| 1376 | 70 | `sensitivity_l` |
| 1446 | 70 | `release_mode` |
| 1516 | 70 | `adaptive_dist_10` — rapid-trigger sensitivity |
| 1586 | 4 | `protection_dur_ms` u32, default 500 |
| 1590 | 70 | `protection_dist_10`, default 20 (`0x14`) |
| 1660 | 350 | `ma_mappings` — 70 × 5 B |

**Derived:** `device_profile_schema_8` = 4+70+70+12+70+704+640+51+3 = **1624**;
`keyboard_profile` = 4+500+500+1624+9600 = **12228**; `profile_fs` = 4+24+48+12228+16 =
**12320**; the struct with the `id` byte and the CRC is 12325 bytes, the payload
without the `id` byte is 12324, and `(/ (+ 12324 499) 500) = 25` chunks of 500 bytes =
**12,500 bytes on the wire**, the last 176 of them `0xFF` padding.

**Every offset the repo derived from its USBPcap captures is reproduced exactly**:
1084, 1154, 1224, 1446, 1516, 1590, 2650, 2700 and the checksum at 12320.

### 4.3 The checksum

```lisp
;; apex_pro_tkl_2022.edevice.lisp
(payload-without-crc (extract-bytes payload 1 (- (length payload) 5)))
(crc32 (stm32-crc payload-without-crc))
```

**Observed.** The algorithm is called `stm32-crc` and is computed over the profile bytes
without the leading `id` byte and without the trailing four CRC bytes — i.e. over blob
bytes `[0 … 12320)`. The repo already found that a CRC-32/MPEG-2 over exactly that
range matches all 26 captures; the name confirms it.

### 4.4 Push, validate, pull, deploy

| step | frame | transport |
|---|---|---|
| throttle | `hidconfig` 12 bytes | HIDCONFIG |
| erase slot | `00 02 01 <0x80+slot>` | HIDIO output |
| push chunk ×25 | `00 03 01 <0x80+slot> <size u16> <offset u32> <500 B>` | HIDFEATURE |
| validate | `00 B1 <slot>` | HIDIO input |
| pull chunk ×25 | `00 83 01 <0x80+slot> <size u16> <offset u32>` | HIDFEATURE |
| deploy slot | `00 B2 <slot 0..4>` | HIDIO |
| volatile flag | `00 34 <0/1>` | HIDIO output |

`config-fs-profile-1 = 0x80`, so the five on-board slots are file ids `0x80 … 0x84`.
`post_deploy_onboard` sets `volatile = 0` for a real slot and `1` when there is none.

### 4.5 Key slots

`device-key-idx-to-hid` (from `DEVICE_KEY_IDX_TO_HID in earth_keydefs.h`) is the
firmware slot order: 100 entries, of which 68 are analog keys. The profile tables are
indexed by that order; the wire commands list the same 68 codes **sorted ascending**.

**`WIRED_2023_PROFILE_SLOTS` in `src/devices/keyboards/apex_pro/tkl_2023/mod.rs` — the 68
entries the repo recovered from captures — is exactly GG's first 68 used entries of
`device-key-idx-to-hid`, in GG's order.** The repo's empirical table and GG's own table
agree byte for byte.

---

## 5. Actuation units

**Observed.** `h` and `l` are raw hall-sensor bytes, not millimetres. The file carries
the conversion table:

```lisp
(define (hall-thresholds-to-actuation-alist)
    (pairlis '(
        (5 5) (4 5) (5 6) (6 8) (8 10) (10 12) (12 14) (14 16) (16 18) (18 21)
        (21 24) (24 27) (27 30) (29 33) (33 36) (36 39) (40 43) (42 47) (47 52) (52 57)
        … (217 224) (219 224) (46 50))
        (append (interval 1 40) '(18))))
```

**Derived.** The keys are `(l, h)` pairs; the values are the levels 1…40, and the
consumer multiplies them by 100 (`base_prism_actuation_effect.edevice.lisp`), i.e. the
level is a tenth of a millimetre and level × 100 is µm.

| level | raw `(l, h)` | mm |
|---|---|---|
| 1 | (5, 5) | 0.1 |
| 10 | (18, 21) | 1.0 |
| 20 | (52, 57) | 2.0 |
| 30 | (123, 134) | 3.0 |
| 40 | (219, 224) | 4.0 |

These match the repo's `ACTUATION_POINTS` table (`(1, 0x05, 0x05)`, `(20, 0x39, 0x34)`,
`(30, 0x86, 0x7B)`, …) exactly. The file also records a quirk: a stored pair
`(h=57, l=62)` is reported to the UI as `(h=57, l=52)`, i.e. 2.1 mm is shown as 2.0 mm.

---

## 6. The lighting model

GG has **three different lighting engines** in the specifications. They are separate
protocols on separate devices and must not be mixed.

### 6.1 The three-layer graphics engine (`libsteel_lighting_graphics`)

Used by the Apex 7 line and later. The whole lighting configuration of a device is a
**declarative description** that the device firmware renders locally — it is *not* a
per-key RGB frame.

```lisp
;; base_apex_legacy.edevice.lisp
(struct lighting_config (unaligned)
    (field foundation_graphics libsteel_foundation_graphics_struct)
    (field reactive_graphics   libsteel_reactive_graphics_struct)
    (field idle_graphics       libsteel_idle_graphics_struct)
    (field zones               libsteel_zones_struct))
```

| Layer | Slots | Mask width | Structure |
|---|---|---|---|
| **foundation** | 16 | `uint16` | `libsteel_graphic` (208 B) + `focal_x`, `focal_y`, `num_assigned_codes`, `assigned_codes[]` |
| **reactive** | 16 | `uint32` | `libsteel_graphic` + `phase_frequency`, `is_local`, `num_trigger_codes`, `trigger_codes[]`, `num_affected_codes`, `affected_codes[]` |
| **idle** | 16 | `uint16` | same as foundation |

`libsteel_graphic` (208 B): `foreground` (`libsteel_gradient_wave`, 71 B),
`has_background` u8, `background` (71 B), `has_aperture` u8, `aperture`
(`libsteel_aperture`, 61 B), `z_index` u8, `initial_phase` u8, `type` u8
(0 gradient, 1 mask, 2 static-phased-color, 3 foundation-mask).

A **zone is one key**, identified by its HID usage code (`libsteel_zone`, 7 B: `hid` +
foundation default RGB + idle default RGB). A graphic claims keys through
`assigned_codes[]` (foundation, idle) or `trigger_codes[]` + `affected_codes[]`
(reactive); the per-zone layer masks are computed from that.

**Derived** for a 112-zone device: `lighting_config` = 18,100 bytes in memory, but the
wire frame is a compact rebuild (`llg-get-libsteel-graphics-map-bytes`):

| block | length |
|---|---|
| `num_graphics` u32 + graphic records (8 B each) | 4 + 8n |
| `num_gradient_waves` u32 + wave records (12 B each) | 4 + 12n |
| custom phase matrices u32 | 4 (always `0` — "not yet implemented") |
| `num_gradients` u32 + gradient records | 4 + … |
| `num_trigger_configs` u32 + 8 B each | 4 + 8n |
| `num_zones` u32 + 16 B each | 4 + 16n |
| `num_foundation_graphic_configs` u32 + 8 B each | 4 + 8n |
| `num_idle_graphic_configs` u32 + 8 B each | 4 + 8n |

A gradient is `initial RGB` + `final_num_sections` u8 + up to **16** sections of
`[R G B length]`; a wave record is `duration u16 | spatial_wavelength i16 |
repetitions u8 | 0 | origin_x u8 | origin_y u8 | phase_matrix_id u8 |
gradient_index u8 | is_fixed_origin u8 | 0`; a zone config is
`reactive_mask u32 | foundation_mask u16 | idle_mask u16 | foundation RGB | hid | 0 |
idle RGB`.

The frame is zero-padded to `12284` and gets a `stm32-crc` u32 appended → **12,288
bytes**, pushed in 24 × 512-byte chunks of a 643-byte feature report, between
`00 68 02 00` (lighting type = software) and `00 6A` (restart graphics).

### 6.2 The effect struct (`common_lighting`)

The older linear engine ("devices like ninja and knuckles"), used by the ALC/Mystic
Light family:

```lisp
;; 10 bytes
(struct lighting_element_info (unaligned)
    (field init   initial_lighting)      ; 3 bytes  r g b
    (field react  reactive_lighting)      ; 5 bytes  r g b time u16
    (field effect_index uint8 (range 0x00 0x11))   ; 18 effect slots
    (field settings_mask uint8 (values 0 1 2 4 8 16)))

;; 69 bytes
(struct lighting_effect (unaligned)
    (field type uint8 (values 0x00 0x01 0x02))          ; disabled / colorshift / breathe
    (field has_direction uint8 (values 0x00 0x01))
    (field direction_type uint8 (values 0x00 0x01 0x02)); horizontal / vertical / radial
    (field direction_inverted uint8 (values 0x00 0x01))
    (field focal_x uint16)
    (field focal_y uint16)
    (field speed uint16)
    (field scale uint16)
    (field num_colors uint8 (range 0 14))
    (field colors color_for_effect (repeat 14))         ; 14 × 3 bytes
    (field positions position_for_effect (repeat 14)))   ; 14 × 1 byte
```

The helper functions pin the offsets inside the effect payload:

```lisp
(define (get-effect-color-byte payload color-index offset)
  (extract-byte payload (+ offset (+ 13 (* color-index 3)))))
(define (get-effect-position-byte payload position-index)
  (extract-byte payload (+ 55 position-index)))
```

i.e. `type` at 0, `has_direction` 1, `direction_type` 2, `direction_inverted` 3,
`focal_x` 4…5, `focal_y` 6…7, `speed` 8…9, `scale` 10…11, `num_colors` 12, colours from
13, positions from 55 — 69 bytes in total, as the comment says.

The `settings_mask` bits are named: `0` effect, `1` steady, `2` host stream, `4`
override, `8` reactive.

`get-scaled-uint8` shows the device integrates colour in **1/16 units per tick**, which
is why the minimum section speed is 33 ("the deltas would exceed the −127…127 range").

### 6.3 The fancy engine (`fancy_lighting_engine`)

A third, unrelated format: a **151-byte** effect blob (16 sections × 8 bytes, plus the
focal point, the scale vectors and the tick count), sent as
`00 0B 00 <effect-index 0..19> 00 <151 bytes>` = 156 bytes.

### 6.4 The direct per-key path, and how a frame is assembled

```lisp
;; base_apex_2022_mini_layout_lighting.edevice.lisp
create-key-data: (lambda (colored-keys colors)
  (map (lambda (key-code key-color)
      {hid: key-code red: (red key-color) green: (green key-color) blue: (blue key-color)})
    (take (min (list (num-keys) (length colored-keys))) colored-keys)
    (take (min (list (num-keys) (length colors))) colors)))

get-write-command-frame: (lambda (colored-keys colors)
  (let* ((key-data (create-key-data colored-keys colors)))
    { direct_write: { length: (length key-data) keys: key-data } }))
```

**Observed:** `individually-lit-keyboard.edevice.lisp` keeps a **full** key/colour
cache (`supports-merged-lighting: #t`, `merge-key-data`) and `flush-merged-lighting`
always writes the complete set — "Newest write wins because later events overwrite
earlier events". So a per-key frame is never a patch: it is the whole key map, and the
repo's merge-onto-the-last-frame behaviour is the right model.

### 6.5 The direct-write paths, side by side

| family | write | clear | report |
|---|---|---|---|
| 2022+ **wired** (`0x1628`) | `00 40 <len> [hid R G B]×n` | `00 41` | HIDFEATURE 645 |
| 2022+ **wireless**, keyboard endpoint | `00 21 <len> …` | `00 22` | HIDFEATURE |
| 2022+ **wireless**, **dongle** (mask `0x40`) | `00 61 <len> …` | `00 62` | HIDFEATURE |
| Gen-1 legacy Apex (`0x1610`, Apex 7, Apex 5) | `00 3A <len> …` | `00 3B` | HIDFEATURE 643 |
| Apex 3 TKL, 8 zones | `00 21 <zone_mask> [R G B]×8` | — | HIDIO 65 |
| Apex Mech, per key | `00 0C …` | — | HIDFEATURE 515 |
| ALC / Mystic Light | `00 0C …` | — | HIDFEATURE 525 |
| Arena / Alias | `06 A7 …` / `00 A7 …` | `06 A3` / `00 A3` | HIDIO 64/65 |

Brightness, per family: legacy Apex `00 24 <level>`; ALC/Mystic Light `00 0C <level>`
and `00 51 <rgb>`; **the 2022+ wired family has no brightness HID command at all** —
brightness lives in the on-board `lighting_profile` and in the SSE lighting config.
The 2022+ *wireless* family has one combined settings command instead.


---

## 7. What the specifications contradict in `protocol-status.md`

Every row below is a **correction or refinement**, not a promotion: the status stays
`[EXPERIMENTAL]` until a frame has been replayed on hardware, per
`docs/opengg/reference/protocol-status.md`.

| repo entry | what GG's own files say |
|---|---|
| `0x40` = `Apex2023Direct` | **confirmed layout** for `0x1628`: `00 40 <len> [hid R G B]×n`, max 91 blocks, 645-byte feature report. GG sends 84 (zone `all` minus `0x32`). |
| `0x61` = `Apex2023DirectWireless` | on `0x1628`, `0x61` is the **actuation threshold** command (`00 38 61 <count> <layer> …`). The wireless direct frame is `0x21 \| 0x40 = 0x61` — right value, wrong family: it belongs to the wireless base, not to `0x1628`. |
| `0x4B` = `Apex2023Init` | **no `0x4B` anywhere** in the `0x1628` file set. Consistent with "GG does not send it". |
| `0x2D` = `ActuationControl` | **no `0x2D`** in the `0x1628` file set. (The repo's 2026-10-21 "no-op" test is void: the report ID was doubled.) |
| `0x31` = `Apex2024Thresholds` | `0x31` is the threshold opcode of the **legacy** family (`base_apex_pro`, count `0x47` = 71 keys, 643-byte report). On `0x1628` the equivalent frame is `00 38 61 44 00 …` with 68 keys. |
| `0x41` = `ApexProfileVolatile` | on `0x1628`, `0x41` is **`clear_direct_write`**. The volatile flag of that family is **`0x34`**. `0x41 = set_profile_volatile` is the **legacy** family. |
| `0x6C` = `OnboardDriverMode` | legacy family only (`start_driver_mode` / `end_driver_mode`). Absent from the `0x1628` set. |
| `0x69` / `0x6A` | legacy family only. On `0x1628` the equivalents are `00 1F 82` (reset screen) and `00 41` (clear lighting). |
| `0x09` = "APPLY" | in GG's vocabulary `0x09` is **`save_to_flash`** on the Gen-1 Apex. On `0x1628` `save_to_flash` is a stub and no `0x09` frame exists. |
| profile chunk `0x03`, header `03 01 80` | **confirmed byte for byte**: `[(report-id) 0x03 0x01 id (u16 size) (u32 offset) data]`, `id = 0x80 + slot`, `size = 500`. The read counterpart is `0x83 0x01`. |
| 643-byte feature report | 643 is the **legacy** family's size. `0x1628` uses **645**; `0x1642` includes `apex_pro_tkl_2022` and therefore also uses 645. |
| 12,500-byte profile blob | **confirmed and explained**: 25 chunks × 500; the real payload is 12,324 bytes (schema 8), the CRC-32 sits at blob offset 12,320, the tail is `0xFF` padding. |
| `0x90` firmware version, `0x83` buffer read | confirmed: `00 90 00` answers a 62-byte version string; `00 83 01 <id> …` is the profile pull. |
| `OnboardProfileDeploy` | `0xB2` on the `0x1628` family, `0x89` on the legacy family. |
| **`CommandCode::PerKeyRgb = 0x23`** | **refuted.** In every decrypted GG definition `0x23` is **`global_brightness`** (`00 23 <level 0..16>`) — on the Apex 3 TKL, the Aerox, the Rival 5 and the Prime Mini. The repo's own `Apex8ZoneBrightnessCommand` (`OPCODE 0x23`, `MAX_LEVEL 0x10`) is exactly that command; it is **not** a placeholder, and no per-key-RGB command at `0x23` exists in GG. `CommandCode::PerKeyRgb = 0x23` should be retired. |
| the "`00 22` brightness report on direct models" | **refuted.** `0x22` is never a brightness command in GG: on the 2022+ wireless family it is **`clear_direct_write`**. Legacy brightness is **`0x24`** (`00 24 <level>`); ALC/Mystic Light uses `0x0C` / `0x51`; the 2022+ **wired** family has **no** brightness HID command at all — brightness lives in the on-board `lighting_profile` and in the SSE lighting config. The repo's "software brightness scaling of the frame (replaces the `00 22` report)" is built on a command that does not exist. |
| "a per-key frame replaces all keys" | **confirmed and mechanised**: GG keeps a full key/colour cache (`supports-merged-lighting`, `merge-key-data`) and always writes the complete set. |
| `0x3A` = `ApexGen1Direct` | confirmed and extended: the whole Gen-1 family (Apex Pro `0x1610`, Apex 7, Apex 5) uses `0x3A`, and the clear is **`0x3B`**, not `0x41`. |

Two further repo-side items are now identified rather than unknown: `00 02 01 80` is
**erase profile slot 0**, `00 B1 <slot>` is **profile validation**, `00 B2 <slot>` is
**deploy**, `00 34 <v>` is **set profile volatile**, `00 38 66 <v>` is **rapid tap
enable** and `00 38 67 …` is **rapid tap pairs** (the captured `04 07` pair is the
default A/D pair).

A protocol surface the repo does not have at all: the **SSE lighting configuration**
of the legacy family — `00 68 02 00` (lighting type = software), a 12,288-byte
declarative lighting frame pushed in 24 × 512-byte chunks, then `00 6A` (restart
graphics) — plus `00 42` (idle dimmer), `00 6D` (idle timeout) and `00 6E` (enter/exit
idle). The frame describes the three layers (foundation, reactive, idle) and their
zones; the **device** renders it.

---

## 8. The Apex M family (`0x0616` M750, `0x0617` M750 TKL, `0x0615` M650)

A third protocol shape: a fixed LED matrix rather than a key list.

```lisp
;; apex-m750.edevice.lisp
(struct custom_led_single (unaligned) (field r uint8) (field g uint8) (field b uint8))

(struct custom_led (unaligned)
    (field report_id    uint8 (constant 0x00))
    (field status       uint8 (constant 0x00))
    (field packet_id    uint8 (constant 0x00))
    (field reserved     uint8 (constant 0x00))
    (field data_size    uint8 (constant 0xFF))
    (field command_class uint8 (constant 0x01))
    (field command_id   uint8 (constant 0x03))
    (field rows         uint8 (constant 0x06))
    (field columns      uint8 (constant 0x16))
    (field data custom_led_single (repeat (* 0x06 0x16))))
(api custom_led (api-write HID (chunk HIDFEATURE 513 payload)))
```

`custom_led_raw` is the same with `data_size_high = 0x01`, `data_size_low = 0x8E` and a
flat RGB array.

**The repo's `ApexMDirectCommand` header `00 00 00 01 8E 01 03 06 16` is byte-exact
with GG's `custom_led_raw`** — `0x8E` is the low byte of the data size, not a command
byte.

**Observed:** the file also carries the **HID-code → LED-offset map** the repo lists as
unknown:

```lisp
(define (nonvariant-hid-to-offset-list)
    '((0x04 45) (0x07 47) (0x08 69) (0x09 48) (0x0a 49) (0x0b 50) (0x0c 74) (0x0d 51) …
      (0xe7 10) (0xef 11)))       ;; 0xef = the SteelSeries key
```

plus `variant-hid-to-offset-list`, which re-patches the map per layout id (US, UK, …).
`gamesense_lighting` is a 3-byte RGB background colour written to a 513-byte feature
report. The M650 (`apex-m650`) uses the same header in 65-byte feature reports.

## 9. Mice and headsets

### 9.1 Mouse commands

GG's mouse families do **not** share one protocol. The opcode depends on the family:

| family | DPI | polling rate | colour (direct write) | battery |
|---|---|---|---|---|
| Rival 100/300 (`rival_base`) | `0x03` | `0x04` | `0x08` (logo/wheel, no brightness) | — |
| Rival 100 | `0x03` | `0x04` | `0x05` (**variable** brightness byte) | — |
| Rival 3 | `0x03` + `0x0B` | `0x04` | `0x05` (+ brightness `0x64`) | — |
| Rival 310 | `0x53` | `0x54` | `0x07` | — |
| Rival 500 | `0x03` | `0x04` | `0x07` | — |
| Rival 600 | `0x03` | `0x04` | `0x07` single zone / `0x27` all zones | — |
| Rival 700 | `0x03` | `0x04` | `0x07` | — |
| Rival 3 wireless | `0x15` / `0x20` | `0x17` | `0x13` | `0xAA` |
| Prime | `0x61` | `0x5D` | `0x11` | — |
| Prime Mini | `0x2D` | `0x2B` | `0x21` | — |
| Prime Wireless | `0x2D` (`0x6D` dongle) | `0x2B` (`0x6B` dongle) | `0x21` (`0x61` dongle) | `0x92` (`0xD2` dongle) |
| Aerox 3 / 5, Rival 5 (wired) | `0x2D` | `0x2B` | `0x21` | — |
| Rival 3 Gen 2 | `0x34` (X and Y per level) | `0x2B` | `0x21` | — |
| Aerox 3 Wireless Gen 2 | `0x2D` (X and Y per level, 29 bytes) | `0x2B` | `0x21` | `0x92` |
| Sensei / Rival Pro | `0x34` (34 bytes) | `0x2C` / `0x2D` (polling and report rate) | — | `0x92` |

**GG 125.** The level bytes of `0x2D` differ per model: one byte per level from a sensor table on
the Aerox and the wireless lines (`aerox-3.lisp`, `update_cpi_values_in_driver`: `0x24` = 1600 CPI,
`0xB9` = 8000, values not in the table = byte × 50), a `u16` of CPI ÷ 50 on the Prime Mini and the
Prime (`0x61`). The polling level is `1..4` on the wired Aerox 3 and `0..3` on the Prime Wireless;
which rate each level means is not in the specifications. The Sensei / Rival Pro file does map its
own polling values: 0 = 8000 Hz, 1 = 4000, 2 = 2000, 3 = 1000, 4 = 500, 5 = 250, 6 = 125.

**Direct-write frames, mouse by mouse:**

| model | command | bytes | layout |
|---|---|---|---|
| rival-3 | `0x05` | 8 | `report_id`, `command`, `selector`, `zone ∈ {1,2,3,4}`, `r`, `g`, `b`, **`brightness` = `0x64`** |
| rival-600 | `0x27` | 28 | `report_id`, `command`, `selector`, `mask u8`, 8 × (`r`,`g`,`b`) |
| rival-500 / 310 / 700 | `0x07` | 7 | `report_id`, `command`, `selector`, `zone`, `r`, `g`, `b` |
| rival-3 wireless | `0x13` | 6 | `report_id`, `op`, `led_mask = 0x01`, `r`, `g`, `b` |
| prime_mini | `0x21` | 6 | `report_id`, `op`, `led_mask = 0x00`, `r`, `g`, `b` |
| prime wireless | `0x21` / `0x61` | 7 | `report_id`, `op`, `length = 0x01`, `zone`, `r`, `g`, `b` |

**Observed:** the Rival 3 direct write is a **two-frame** operation — writing zone 3 also
writes zone 4 (the logo) with the same colour, because GameSense exposes only three of
the four zones.

**Observed:** the battery answer is `level-raw = status & 0x7F`, `level-% = 5 × (raw − 1)`,
`charging = (status & 0x80) ≠ 0`.

### 9.2 Two different things called "element info"

| | `element_info` | `lighting_element_info` |
|---|---|---|
| size | **5 B** | **10 B** |
| content | `x i16`, `y i16`, `effect_index u8` | steady RGB (3), reactive RGB (5), reaction time u16, `effect_index` u8, `settings_mask` u8 |
| models | rival-3 wireless, rival-600, rival-650 wireless | rival-500, rival-700 |
| effect payload | `libsteel_lighting_effect` (82 B), staged in flash | `lighting_effect` (69 B), in band |
| frame | `00 1C <zone> <5 B>` (HIDIO 65) | part of the `00 05` zone-lighting frame (83 B) |

The first is a **position** inside a zone plus the index of the effect bound there; it
carries no colour at all. The second is the colour descriptor of the older engine.

### 9.3 Headset commands

| opcode | meaning | families |
|---|---|---|
| `0x09` | save to flash | all |
| `0x10` | firmware versions | all |
| `0x12` | unique id | all |
| `0x20` | audio settings (read) | Nova 5, Nova Pro, Nova Pro Wless, GameBuds |
| `0x27` | volume limiter (Nova 5, GameBuds, Nova Elite) / high gain (Nova Pro) | — |
| `0x2E` | EQ preset id 0..18 | Nova Pro, Nova Pro Wless |
| `0x33` | custom EQ (10 × float32) / EQ band data | all |
| `0x37` | mic volume | all |
| `0x39` | sidetone | all |
| `0x3A` | volume limiter | Nova 4, Nova 7 |
| `0x49` | software ChatMix status | Nova Pro, Nova Pro Wless |
| `0x80` | UX settings (read) | Nova Pro, Nova Pro Wless |
| `0x83` | dim timer | Nova Pro, Nova Pro Wless |
| `0x85` | OLED brightness | Nova Pro, Nova Pro Wless |
| `0x93` | **draw bitmap** | Nova Pro, Nova Pro Wless |
| `0x95` | reload display | Nova Pro, Nova Pro Wless |
| `0xA3` | **auto-off timer** | Nova 4, Nova 5, Nova 7 |
| `0xAE` | muted-mic brightness | Nova 4, Nova 5, Nova 7 |
| `0xB0` | headset status (read) / wireless settings / headset settings | Nova 4/5/7, Nova Pro Wless, GameBuds |
| `0xB2` / `0xB3` | Bluetooth startup / call default | Nova 7, Nova Pro Wless |
| `0xB7` | battery status (read) | Nova Pro Wless |
| `0xC1` | **power inactivity timer** | Nova Pro Wless, Nova Elite, GameBuds |
| `0xC9` | button mapping | GameBuds |
| `0xFD` | restore factory default | GameBuds, Nova Elite, Nova 7 Gen 2 |

**GG 125.** The name "Scala" no longer appears in the specifications. **Derived:** the device GG 80
called Scala is the Arctis GameBuds (`base_arctis_gamebuds_dongle`, dongle `0x230A`): the commands
listed for it above (`0xB0` headset settings, `0xC1`, `0xC9`, `0xFD`) are the GameBuds dongle's. GG 125 adds the Nova Elite
(`base_arctis_nova_elite_tx`, report id `0x01` instead of `0x06`), the Nova 3 Wireless and the Nova 7
Gen 2. A wireless headset is two device ids: the transmitter (`_tx`, the USB dongle or base station)
takes every setting; the receiver (`_rx`, the headset on its own cable) only answers firmware
versions and firmware updates.

The value ranges differ per family — mic volume is `0..7` on the Nova 4/7, `0..15` on the
Nova 5 and `1..10` on the Nova Pro; sidetone is `0..3` on the Nova 4/7 and `0..10` on
the Nova 5.

**Observed:** the Nova Pro OLED is drawn with `0x93`, report id `0x06`, feature report
**521** bytes (Nova Pro) or **1024** bytes (Nova Pro Wireless):

```
report_id 0x06 | command 0x93 | x u8 | y u8 | width u8 | height u8 | screen_buffer
```

`hp = align(height, 8)`, the picture is `width × hp / 8` bytes. **GG 125:** the API sends it as
`1 + size / 520` feature reports, each carrying the next 520 bytes of the picture
(`chunk-loop` over `sub-payload`, in both `base_arctis_nova_pro` and
`base_arctis_nova_pro_wireless`), then `0x95` shows it. (The GG 80 version of this file described a
split into two halves of `width/2` columns.) The buffer is column-packed with the LSB y-flipped.

**Observed:** `i2c_tunnel` (`0x50`, HIDIO 65) is how GG reaches the chips on the
headset's internal I2C bus — a combined write+read transaction:

```
report_id | command 0x50 | i2c_address u8 | write_count u8 | read_count u8 | buffer[60]
```

with the answer carrying the address, the size and up to 61 bytes read back. An older
dialect (report id `0x06`, `i2c_tunnel_config 0x81`, HIDIO 39) and a 1-Wire tunnel
(`0x60`) exist on the Arctis 5.

### 9.4 The flash namespaces

The wireless keyboard family reaches **two separate flash parts** — the receiver's and
the keyboard's — through the same USB interface, so every flash frame carries a
namespace byte that selects which part to talk to:

| role | read namespace | write namespace |
|---|---|---|
| dongle | `1` | `1` (dongle namespace) / `3` (keyboard namespace) |
| keyboard | `3` | `3` |
| Bluetooth | `0xFF` (unsupported) | `0xFF` |

On the wire a read is `[report_id][0x83][namespace][fs_id][size u16][offset u32]`; a
write first sends a standalone `[report_id][0x02][namespace][fs_id]` "select namespace"
frame, then the data chunks.

## 10. The key bindings

GG keeps the bindings of a keyboard in **two tables of the same bindings**, and both are needed.

| where | entry | bytes | addressed by |
|---|---|---|---|
| **in the on-board profile** | `function` + four key codes | **5** | the profile **slot** of the key |
| **live on the device** | HID code + `function` + four key codes | **6** | the **HID code** of the key |

The profile table does not store the HID code of the key: the slot implies it. GG's own key table
decides the slot, and that table is **per model** (see §10.1). The live table carries the HID code in
every entry and is ordered by it.

### 10.1 The key tables, per model

Every legacy-family device file declares a 256-entry lookup from HID code to profile slot
(`device-offset-lookup-table`) and a filter that removes the keys a model does not have
(`offset-table-lookup-filter`). The **include order** of the device file decides which table and which
filter apply:

| model | table | filter | keys |
|---|---|---|---|
| Apex 7 (`0x1612`), Apex 5 2024 (`0x1650`), Apex 7 2024 (`0x1652`) | `base_apex_legacy` | identity | 120 |
| Apex Pro (`0x1610`), Apex Pro 2024 (`0x1640`) | `base_apex_pro` | identity | 120 |
| Apex Pro TKL (`0x1614`), Apex 7 TKL (`0x1618`) | `base_apex_pro` / `base_apex_legacy` | drops HID `0x46..0x48` and `0x53..0x63` (print screen, scroll lock, pause and the keypad) | 100 |

The 2022+ family works the other way round: it declares `device-key-idx-to-hid`, the **firmware's own
key table**, as the slot table of its profile, and a device-specific set of HID codes it does not
bind.

| model | firmware slots | bindable keys | feature report |
|---|---|---|---|
| Apex Pro TKL 2022/2023 (`0x1628`), Apex Pro TKL 2024 (`0x1642`) | 100 | 91 | 645 |
| Apex 9 TKL (`0x1634`) | 104 | 91 | 513 |
| Apex Pro Mini (`0x161E`), Apex 9 Mini (`0x1620`) | 70 | 68 | 513 |

**Derived:** the first seventy firmware slots of the `0x1628` are the analog keys, two of them hold
no key, and the six the device ignores sit in the last six slots - they carry the OLED navigation
bindings the device regenerates on every write.

**Derived:** the table of the Apex 7 is the one the repo already carried as
`protocol::macho::profile::OFFSET_TO_HID`, and the two agree byte for byte - the table the USBPcap captures
yielded and GG's own specification are the same table. The same holds for the wired 2023: the repo's
`WIRED_2023_PROFILE_SLOTS`, the sixty-eight slots its captures yielded, are exactly the analog
slots of GG's own table. The repo now keeps the tables of every model in
`src/devices/keyboards/protocol/macho/key_tables.rs` and `protocol/apex_2022/key_tables.rs`, generated from the specifications.

The eight slots the legacy table leaves empty are the ones GG does not bind; the slots 120..127 carry
the `0xF1..0xF8` codes, which are not keys but the wheel and media bindings of the profile.

### 10.2 The function vocabulary

The `function` byte is GG's, and the same in both families (`base_apex_legacy`, `base_apex_2022_wired`):

| byte | legacy name | 2022+ name | meaning |
|---|---|---|---|
| `0x00` | deactivating button | UNBOUND | the key does nothing |
| `0x01`..`0x08` | left/right/middle mouse button, 4..8 | MOUSE_BUTTON_1..8 | a mouse button |
| `0x30` | CPI | CPI | the sensitivity control |
| `0x31` / `0x32` | wheel scroll up / down | MOUSE_WHEEL_UP / DOWN | the wheel |
| `0x33` / `0x34` | ac_pan_left / right | AC_PAN_LEFT / RIGHT | the tilt |
| `0x51` | combo key | KEYBOARD | one or more keyboard keys |
| `0x61` | media key | CONSUMER | a HID consumer-page key |
| `0x62` | META | META | the META key |
| `0x71` | macro key | MACRO | an on-board macro |
| `0x72` | — | EXTERNAL | hand-off to external software (2022+ only) |

The four key codes carry what the action does:

- **`0x51` (KEYBOARD)**: the HID usages of the keys to press. A single code is a plain remap, several
  are a combination. GG's own window allows **at most three modifiers** (HID 224..231) plus the key
  itself, which is exactly the four codes the field holds. A modifier in any slot but the last one, or
  a non-modifier in a modifier slot, is refused.
- **`0x61` (CONSUMER)**: the consumer usage in the first code. GG's window offers six: mute `226`,
  next `181`, play/pause `205`, previous `182`, volume up `233`, volume down `234`. Those are the very
  codes GG writes into the profile slots 94..99 of the 2022+ family.
- **`0x71` (MACRO)**: the reference of the macro, in the key codes.
- **`0x00` (UNBOUND)**: the key codes are unused.

**Observed:** GG's firmware sometimes stores "this key does nothing" as a keyboard binding with no key
codes at all (`51 00 00 00 00`); GG reads that back as an unbound key
(`base_apex_2022_wired`, `fix-disabled-mappings`).

### 10.3 The live frames

| family | write | read | feature report | chunking |
|---|---|---|---|---|
| legacy Apex (`base_apex_legacy`) | `00 63 <layer> <count> [hid fn k0..k3]` | `00 E3 <layer> <count> [hid 00 00 00 00]` | 643 | **two frames**: 95 entries, then the rest |
| 2022+ (`base_apex_2022_wired`) | `00 36 <layer> <count> [hid fn k0..k3]` | `00 B6 <layer> <count> [hid 00 00 00 00]` | 645 (513 on the small boards) | the feature report, `floor((size - 5) / 6)` entries |

The **layer byte** is the layer of the bindings: `0x00` the binding a key has on its own, `0x01` the one
it has while the META key is held, `0x02` the one that fires past the second actuation point. The 2022+
*wireless* family numbers the last one `0x03`.

The read request names the keys it wants filled in; the answer carries them behind a header the family
declares (five bytes on the 2022+ family, one on the legacy one).

### 10.4 The META bitmap

After the frames of a layer, GG writes the bitmap of the keys the META layer binds: an output report
`00 4D <32 bytes>` on the legacy family, `00 3C <32 bytes>` on the 2022+ one, one bit per HID code. A
key counts as meta-mapped when its META binding is not unbound and is not an empty keyboard binding. The
same bitmap sits in the profile, in the lighting block (`meta_keys_phys_hids_msk`).

The two families differ in that second exception: the 2022+ family does not count an empty keyboard
binding, the legacy one counts every bound key.

### 10.4.1 The order GG writes in

The live path of a keyboard is a sequence, not a single frame:

1. the frames of the base layer;
2. the frames of the META layer;
3. the frames of the second actuation layer (2022+ only: the analog keys);
4. the macro blob, in chunks of 600 bytes (legacy: 600 too, under the command `0x71`);
5. the bitmap of the keys the META layer binds, one output report.

The on-board profile of the 2022+ family is written in its own sequence: the slot is erased
(`00 02 01 <file>`), the 25 chunks of 500 bytes go in (`00 03 01 <file> <size> <offset>`), the profile is
validated (`00 B1 <slot>`) and the slot is deployed (`00 B2 <slot>`).

### 10.5 The macros

The macro block is **opaque in the specifications**: 9600 bytes, written in chunks with `00 37
<offset/4 u16> <len/4 u16>` on the 2022+ family (`00 71` on the legacy one) and read back with `00 B7`
(`00 F1`). The offsets and the lengths are in **four-byte units**.

The format itself is known from the captures and from GG's own window: a record starts with the
marker `0x77`, carries a mode and a length, and holds events of four bytes each - a press, a release
or a delay. A key bound to a macro stores the reference of the record in its key codes.

**Two layers, two references.** GG's own database names a macro by its **UUID** (the `macros` table)
and the configuration refers to it in the `bindings` table; the **device** names it by the **ordinal
of the record times seven**, in the third code byte of the binding. The engine is what converts one
into the other, and the stride of seven is what the captures of the Apex 7 measured: every binding a
read carried resolved by `index / 7`.

**Not in the specifications:** how a binding's key codes name the record. The repo's own captures say
the third code byte carries an index whose ordinal is the index divided by seven
(`protocol::macho::profile::MACRO_INDEX_STRIDE`), while GG's window stores a sixteen-bit offset in the last two
code bytes. The two readings are compatible - a record every seven units - but the specifications do
not settle it.

### 10.6 The configuration of a profile, and the blob it becomes

GG holds the configuration of a profile — the JSON in its database — and turns it into the blob the
keyboard stores whenever a setting changes. **The keyboard is never read back, so the configuration
is the truth.** The conversion is in the specifications:

```lisp
;; base_apex_2022_wired.edevice.lisp
(define (convert-config-to-onboard configId config) ...)
(define (config-to-onboard-button-mapping mappings) ...)
(define (convert-config-to-onboard-sensitivity-pairs sensitivities) ...)
(define (config-to-onboard-release-mode keys) ...)
(define (convert-config-to-onboard-actuation-v2 schema onboard configId config ...) ...)
(define (convert-config-to-onboard-rapid-tap onboard config) ...)

;; apex_pro_tkl_2022.edevice.lisp
(define (convert-config-to-onboard-device-specific onboard configId config ...) ...)
```

The mapping is **by HID code, not by slot**: `hid-to-device-key-idx` gives the slot of a key, and the
entry of that slot takes the function and the key codes of the configuration. The device-specific part
appends the six OLED navigation keys (`205 181 182 226 233 234`, function 97) to the table of the
bindings.

The defaults of a new profile, the ones GG writes:

| what | value |
|---|---|
| the keys | bound to themselves (`function` 81, the key code of the key) |
| the actuation point | 1.8 mm (`h` 47 / `l` 42) |
| the release mode | 0 (off) |
| the rapid trigger sensitivity | 2 |
| the protection | 500 ms / 20 (the values of the firmware) |
| the zone levels | 4 / 4 / 4 |
| the Rapid Tap | on, with the pair `04 07` (A and D) |
| the META key | `240` (`0xF0`) |
| the GUID | a new one for every profile |

**The macro block is not converted.** GG's engine converts the macros of its database with a function of
its own (`convertOnboardMacroBindings`), and that function is not in the specifications: a profile with
macros loses them when the configuration becomes a blob.

`src/devices/keyboards/protocol/apex_2022/profile_config.rs` implements the conversion.

## 11. The Apex Pro family - on-board schemas A..F (`0x000A` .. `0x000F`)

Section 4 described the Gen3 `0x1628` blob. The Apex Pro family (Apex Pro, Apex Pro TKL, Apex Pro
2024 and their 2024 siblings) is a **different** platform: it speaks the legacy "macho" frames of
`base_apex_legacy`, but its payload is not the Apex 7's. The schema word at payload offset 0 names
the layout; it does not merely name a revision of one layout.

### 11.1 Which schema a firmware gets

`base_apex_pro.lisp:19-30` (observed). The map is a first-match chain, so each range means
"from this version up to the next threshold":

| Schema | Firmware | Payload bytes | Struct in `base_apex_pro.lisp` | Adds |
|---|---|---:|---|---|
| `0x000A` | `< 4.3.0` | 11,788 | `profile_all_settings_struct` (:140) | sensitivity block |
| `0x000B` | `>= 4.3.0` | 12,348 | `_schema_b_struct` (:186) | dual actuation |
| `0x000C` | `>= 4.6.1` | 12,348 | reuses B | Rapid Trigger (`release_mode`) |
| `0x000D` | `>= 4.8.0` | 12,508 | `_schema_d_struct` (:252) | adaptive + protection |
| `0x000E` | `>= 4.15.6` | 12,508 | reuses D | - |
| `0x000F` | `>= 4.16.0` | **12,560** | `_schema_f_struct` (:325) | Rapid Tap |

The sizes are observed: `11788` at `base_apex_pro.lisp:135`, `12348` at `:181`; D and F are
`pred(struct-incoming-size)` at `:309` and `:386`. The write API dispatch is at `:1148-1157`: B and
C share `write_onboard_profile_schema_b_*`, D and E share `..._schema_d_*`, F uses
`..._schema_f_*`, A uses `write_onboard_profile_*`.

The Apex 7's schema A remains 11,648 (`base_apex_legacy.lisp:127`, `apex_7.lisp:33`). The Pro's
schema A is **11,788**: the difference is the two 70-byte sensitivity arrays at 2025..2164, the two
flag bytes at 2165..2166, and the CRC padding shrinking from 3 bytes to 1 (net +140). Confusing the
two layouts places the macro block 140 bytes early.

An Apex Pro 2024 (`0x10381640`, HID `0x1640`, GG name `apex_pro_2024`) reports firmware
`4.16.8/4.16.8` in the engine database, so it gets `0x000F` (`4.16.8 >= 4.16.0`). In GG 80 the
specification declared `fw_version_supported "4.16.6/4.16.6"`; **GG 125** declares `"4.16.8/4.16.8"`
and ships that firmware (`apps/engine/firmware/272111168/`: `keyboard-app.bin`, `lighting-app.bin`,
`layout.bin`, and the 1 MiB full image).

### 11.2 Schema F - the full payload

`base_apex_pro.lisp:325-384` (observed). Offsets are **FS offsets**: the payload's leading `id`
byte is not in the file system and is not counted. A complete image is `12,560` payload bytes plus
the `id` byte.

| Offset | Len | Field |
|---:|---:|---|
| 0-1 | 2 | `schema` = `0x000F` (u16 LE) |
| 2-25 | 24 | `name` |
| 26 | 1 | `name_null_terminator` (0) |
| 27-83 | 57 | `lighting_profile` |
| 84 | 1 | `meta_toggle_hid` (240 / `0xF0` on the observed device) |
| 85-724 | 640 | `button_mappings` 128 x 5 |
| 725-1074 | 350 | `button_second_actuation_mappings` 70 x 5 |
| 1075-1084 | 10 | `wheel_mappings` 2 x 5 |
| 1085-1724 | 640 | `button_meta_mappings` 128 x 5 |
| 1725-1734 | 10 | `wheel_meta_mappings` 2 x 5 |
| 1735-2374 | 640 | `oled_pixels` (128 x 40 column packed) |
| 2375-2444 | 70 | `sensitivity_h` |
| 2445-2514 | 70 | `sensitivity_l` |
| 2515 | 1 | `is_per_key_hall_sens` (1) |
| 2516 | 1 | `global_hall_sens_percent` (10) |
| 2517-2586 | 70 | `second_actuation_sensitivity_h` |
| 2587-2656 | 70 | `second_actuation_sensitivity_l` |
| 2657-2726 | 70 | `release_mode` (0 = off, 2 = suppress retrigger) |
| 2727-2796 | 70 | `adaptive_trigger_sensitivity_distance` |
| 2797-2800 | 4 | `protection_mode_duration` (u32 LE, default 500) |
| 2801-2870 | 70 | `protection_mode_sensitivity` (default 20) |
| 2871-2886 | 16 | `protection_mode_enabled_bitmask` |
| 2887 | 1 | `rapid_tap_enable` (0/1) |
| 2888-2937 | 50 | `rapid_tap_pairs` 10 x 5 |
| 2938-12537 | 9600 | `macro_data` |
| 12538-12553 | 16 | `guid` |
| 12554-12555 | 2 | `crc_padding` (zero) |
| **12556-12559** | **4** | **`crc` (u32 LE)** |

A Rapid Tap pair is five bytes (`base_apex_legacy.lisp:1583-1589`):

```
hid_1 | hid_2 | mode_plus_report_both_keys | reserved_1 | reserved_2
```

`mode = byte & 0x7f` (0..3), `report_both_keys = byte & 0x80`. The live API uses the same pair
semantics (`0x1B`, see 11.4); the on-board table does not store the 1-based index the live frame
carries.

### 11.3 CRC and transfer geometry

CRCs are computed over the FS bytes **before** the checksum field and stored as a little-endian
u32 (`base_apex_pro.lisp:1019-1027`, schema F write):

1. `payload-without-crc = payload[1 .. len-5]` - skip the `id` byte, stop before the 4 CRC bytes.
   For F this is FS `0..12555`, i.e. 12,556 bytes.
2. `crc32 = stm32-crc(payload-without-crc)` - CRC-32/MPEG-2: poly `0x04C11DB7`, init
   `0xFFFFFFFF`, no reflection, no final XOR. The engine's Go symbol is `defStm32Crc`; OpenGG's
   `profile_checksum` implements the same variant.
3. Append the CRC and pad to `profile_size` (`0xA000` = 40,960) with zeros.
4. Write 40 windows of 1,024 bytes. Each window is two 512-byte `HIDFEATURE 643` writes
   (`macho-write-payload` at offsets 0 and 512) followed by one `HIDIO 65` push
   (`macho-push-payload`, command `0x05`).
5. Open/erase the file with `0x88 0x00` + `uint16(0x0201 + slot)`; validate with `0xEB` +
   `slot + 1`.

Reads use the same window: one 1,024-byte pull, then two 512-byte `HIDFEATURE 643` reads
(`base_apex_pro.lisp:996-1003`). The chunk count is `ceil((payload + 1023) / 1024)`, so F needs
**13** pulls and reads 13,312 bytes; only the first 12,560 are the payload. The schema F read API
actually names the **schema D** specifiers (`base_apex_pro.lisp:989`) - a harmless slip, because D
(12,508) and F (12,560) both round up to 13 chunks.

`verify-config` does **not** check the CRC on import (`base_apex_legacy.lisp:1758-1762`, an explicit
`TODO`). The write path always computes it. A reader that ignores it can accept a corrupt image; an
encoder that gets it wrong bricks the profile.

### 11.4 Live bindings vs on-board bindings

Both paths carry the same logical mapping, encoded differently:

- live entry: 6 bytes `[hid_code, function, key_codes x 4]` (`base_apex_legacy.lisp:358-361`);
- on-board entry: 5 bytes `[function, key_codes x 4]` (`base_apex_legacy.lisp:333+`); the
  `hid_code` is implied by the slot.

Live writes (observed):

| Frame | Content | Shape |
|---|---|---|
| `0x63 0x00` | normal mappings | 2 frames: 95 + 25 entries (570 + 150 B) |
| `0x63 0x01` | META mappings | 2 frames: 95 + 25 entries |
| `0x63 0x02` | second actuation | 1 frame: 68 entries (408 B) |
| `0x71` | macros | 16 x 600 B, `[00,71,u16(off/4),u16(150),data]` |
| `0x4D` | META bitmask | 32 B, one bit per `hid_code` |

The `num` byte of a `0x63`/`0xE3` frame is the **entry count**, not a byte count. Reads are
`0xE3 0x00/0x01/0x02` with placeholder `[hid,0,0,0,0,0]` entries
(`base_apex_legacy.lisp:401-431`, `base_apex_pro.lisp:1211-1217`).

Per-key features, all over `HIDFEATURE 643`, all with 71 entries of 3 or 2 bytes (the last three
entries have no analog HID and are padding):

| Command | API | Entry |
|---|---|---|
| `0x31` | `hall_thresholds` | `[hid, h, l]` |
| `0x33` | `second_actuation_thresholds` | layer `0x02`, then `[hid, h, l]` |
| `0x32` | `release_mode` | `[hid, mode]`, mode 0 or 2 |
| `0x35` | `protection_mode` | `[hid, mode]`, mode 0 or 1 |
| `0x34` | `rapid_trigger_sensitivity` | `[hid, sensitivity]` |
| `0x1A` | `rapid_tap_enable` | `enabled` (on `HIDIO`, not feature) |
| `0x1B` | `rapid_tap_pairs` | count, then 6 B/pair: `index, hid_1, hid_2, mode|0x80, 0, 0` |

Sources: `base_apex_pro.lisp:1171-1203` (thresholds), `:1362-1403` (release / protection /
sensitivity), `base_apex_legacy.lisp:2356-2397` (Rapid Tap). The deploy order is fixed:
`hall_thresholds`, `second_actuation_thresholds`, `mappings`, then `meta_toggle_hid`
(`base_apex_pro.lisp:128-133`).

### 11.5 HID to slot table

`base_apex_pro.lisp:93-126` (observed). 256 entries, 120 valid (`!= 255`), 120 unique slots, max
127. Missing slots: `39, 41, 42, 47, 116, 117, 118, 119`. The 68 analog HIDs occupy exactly slots
`48..115`, so the 70-byte sensitivity/second-actuation arrays use offsets `0..67` and leave two
bytes unused. The META bitmask is **not** slot-indexed: its bit is `hid_code` (0..255) directly.

The Pro table is not the Apex 7 table. Example: HID `0x04` is slot **11** in
`base_apex_legacy.lisp:186-219` and slot **77** in the Pro table. Using the legacy table on a Pro
shifts most bindings.

Conversions (`base_apex_pro.lisp:476-496`, `:667-758`):

- normal / META mappings: direct `slot` index;
- second actuation, sensitivities, release mode, adaptive, protection sensitivity: `slot - 48`;
- protection enabled bitmask: full mapping slot (128 bits), not `slot - 48` or HID code;
- the left Windows key (`hid 227`) gets fixed `h=0x3f, l=0x3a` regardless of config
  (`base_apex_pro.lisp:706-709`, "add constant value for left windows key"; also in GG 125). This
  is why the owner's captures never show GG changing that key's first point.

### 11.6 Frontend and engine evidence

The frontend does not hard-code the layout. `render__757.js/modules/m17546.js` derives
`hasMetaLayer` / `hasDualActuation` from the **presence** of `button_meta_mappings` /
`button_second_actuation_mappings`, and `FAKE_META_LAYER_PAGE` / `FAKE_DUAL_ACTUATION_PAGE` are
synthetic trigger pages for the extra layers. `m50040.js` holds the actuation/Rapid Tap constants:
`baseDefaultActuation = 1.8`, `baseDefaultSecondActuation = 255`,
`defaultRapidTrigger = false`, `defaultRapidTriggerSensitivity = 2`, mode map
`{r0:0, lb:1, MZ:2, Lm:3}`, and ten default pairs. The on-board UI lives in `m63062.js` and
`m17672.js` (`writeConfigToAdvancedOnboardSlot`, `copyConfigToOnboardProfileSlot`); `m90784.js`
reads `onboard_profile_slot` on the configuration page.

The frontend module names above are from GG 80 and were not re-checked in GG 125. The native
engine (`SteelSeriesEngine.exe`, Go; seen in 80.0.0.0, and every name below is still present in
111.0.0) exposes the primitives
`defStm32Crc`, `SetOnboardProfileConfig`, `GetOnboardProfileSlot`,
`ConvertOnboardMacroBindings`, `WriteConfigToOnboardSlot`, `GetInitialOnboardProfileConfigs`,
`IsOnboardProfileDevice`, `defSupportOnboardProfiles`. It does not compile the layout: it
interprets the `.lisp` specifications, so the tables above remain the authoritative source.

### 11.7 What OpenGG currently does, and does not

- `validate_apex_pro_2024_observation` is correct: identity, `0x000F`, length, coverage, CRC at
  `0x310C` (`protocol/macho/profile.rs`).
- Apex Pro 2024 reads use thirteen raw pulls (`13,312` bytes); backups use forty (`40,960`).
  Raw assembly preserves FF-prefixed pages instead of replacing them with zeros.
- `ApexProOnboard::write_plan` is intentionally blocked after the `0x000F` write caused random
  keyboard input. This document does not change that.
- `apex_pro/gen3/schema_f.rs` decodes schema F at the exact offsets above, requiring a valid CRC.
  The report includes 128 base/META mappings, 70 second-actuation mappings (68 assigned),
  raw analog arrays, effective global/per-key hall thresholds, protection bitmap, Rapid Tap,
  opaque OLED/macro bytes, GUID and padding. Unknown values are retained, not clamped.
  GG's actuation migration is not applied to raw thresholds. Invalid global levels have no
  guessed effective thresholds and carry an explicit note.
- Pro A..E decoding is refused rather than falling back to the Apex 7 layout. Pro JSON encoding
  remains disabled. The GUI can inspect a verified backup slot without opening a HID handle;
  imported schema F reports are marked read-only, with hardware writes refused.

## 12. Open questions

1. **Answered upstream** (fw 1.19.7, 2026-11-10: all five slots, CRC matching; tested upstream, not here): yes. Does the `0x1628` answer a profile **read-back**? The file defines the whole pull
   path (`00 83 01 …`, 25 chunks), but the repo's Frida trace saw zero GET_FEATURE
   transfers. Either GG never calls it or the firmware ignores it.
2. What does the device answer to `00 B1`, `00 02 01 <id>` and `00 B2 <slot>`? The
   capture shows a `38 00 66` shaped reply; no answer struct exists in the files.
3. What are the `0x38` and `0x1F` **device-command prefix bytes**? The files use them
   without ever naming them.
4. Does the `0x40` frame replace every key or patch only the first `length` blocks? The
   files always write whole zones.
5. Brightness: this family has **no brightness command**; the direct frame carries
   absolute RGB, and the profile only stores the lock-key and meta-key brightness.
6. `zone_levels` (3 × u32) and `zone_key_subscriptions` (70 B) are never named.
7. `protection_dur_ms` / `protection_dist_10` semantics are undocumented.
8. `idle_timeout`, `idle_mode_dimmer` and `lock_key_color` exist as **stubs** on
   `0x1628`; their wire opcodes for that family are unknown.
