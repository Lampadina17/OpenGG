# Backlog and historical validation

This file preserves the existing backlog and dated test records. Older entries may use previous
binary names or removed tooling; they are not current build instructions. Use the root README
for building and [workflow.md](workflow.md) for local development checks.

Single backlog for OpenGG (repository `steelseriesgg-rs`). Replaces the old `PLAN.md`, `TODO.md` and
`handoff.md`. Last reviewed 2026-10-21 against branch `feat/backlog-2026-10` (software-only round:
everything below marked "untested" has no hardware result yet).

Read [workflow.md](workflow.md) and [protocol-status.md](../reference/protocol-status.md) before protocol changes.
Protocol facts for the Apex Pro TKL 2023 are in the development notes and
[apex-pro-tkl-2023.md](../../reconstructed/captures/apex-pro-tkl-2023.md); this file only tracks work.

## Baseline (verified 2026-10-15, Windows)

### Apex Pro 2024 Keybind page (2026-12-07, hardware-verified by the owner)

- The Keybind page reads the five configs and writes four kinds of change:
  key bindings, META bindings, actuation point, dual actuation (second action and second point). Each change
  touches only the bytes a GG capture showed, checked byte for byte against GG's images in the tests; each
  write runs off the active config and is read back (`src/devices/keyboards/apex_pro/gen3/editor.rs`).
- "Every key" follows the layout the keyboard reports (`0xF4`): 60 keys on ANSI for the first point, 61 for the
  second. On the owner's board the query gets no answer yet; the page then draws ANSI. A log line lists the
  reports seen.
- Rapid Trigger on/off per key (2026-12-08, tested on the owner's `0x1640` the same day): release mode `2`/`0`, byte-exact with
  `RT.pcapng`; "every key" is the second point's 61 keys, LWin included. The release modes `3`/`4` OpenGG named
  before were guesses: GG's schema F holds only `0` and `2`.
- Next: Rapid Trigger sensitivity (1..40 = 0.1..4.0 mm at `2727 + i`), Protection Mode (bit per slot at 2871,
  with duration 500 and sensitivity 20) and Rapid Tap (2887..2937): known from GG's spec and UI, need captures.
- The document editor (local libraries, GG import, files, macros, Rapid Tap panels) and the GUI backup,
  restore and recovery checks were removed from the window. Backups remain in `opengg onboard backup`.

### Apex Pro 2024 recovery work (2026-11-13, software only)

The GUI parts below (backup inspector, recovery check) were removed on 2026-12-07; the CLI parts remain.

- Writer audit fixes: common Pro deploy refusal covers CLI/direct calls; cooperative VID/PID
  OS-file leases serialize complete on-board transactions across updated OpenGG handles/processes
  and exclude ordinary packet I/O while a transaction owns the model. They cannot exclude official GG,
  older OpenGG versions or non-cooperating software.
- ACK waits now use wall-clock deadlines (5 seconds for erase/open), propagate transport failures and
  do not count unrelated input reports as retries. Commit performs the descriptor's pacing read plus
  settle; deploy retains its post-send 250 ms wait. These changes are software-tested, not HW-qualified.
- GUI recovery checks have a synced journal for failures as well as successes. Any future permitted
  erase requires a synced pre-write snapshot/hash and a persisted "state unknown until verified" entry.
  Read-back requires exact full-region equality and complete raw record coverage.
- Active/boot slot discovery and canary authorization are **not implemented or inferred**. An independent
  executor gate refuses missing facts even if `RESTORE_HARDWARE_QUALIFIED` were changed. No writer
  or deploy was enabled, and no device transfers were executed during these fixes.

- Added the dedicated read-only schema F decoder and GUI backup-slot inspector.
  CRC checked before interpretation; no legacy fallback, no Pro encoder. Synthetic tests cover all
  truncated lengths, block boundaries, Pro HID identity, analog `slot - 48` indexing, full-slot
  protection bits, reserved bytes and GUI normalization. All five owner backup images decoded offline
  and checked independently against the raw bytes and the shipped lookup table.

- Implemented raw profile-slot backup: bounded 1..40-window reads, five slots in the GUI,
  independent double reads, CRC check for schema F, per-image SHA-256 and manifest hash.
  Destination must be empty; existing backups are not overwritten. Separate lighting files and
  firmware are **not** captured. The active/boot slot is unknown, not inferred.
- GUI recovery check is mouse-only, validates the full-region backup and compares two device reads.
  Logs are saved and opened with the platform text viewer. An identical slot is a no-write success.
- **[HW / blocked]** Changed-slot restore and recovery deploy remain fail-closed through
  `RESTORE_HARDWARE_QUALIFIED = false`; the normal Pro writer also remains blocked.
  Offline tests do not qualify a hardware writer. Do not use this as the sole recovery method yet.
  Next: authorize a separate canary procedure, establish a known-working source/target slot and
  recovery via official GG before enabling any write. No device transfers were executed by this work.

- `cargo clippy-ci` (alias for `clippy --all-targets --locked -- -D warnings`): clean.
- `cargo test --locked`: 303 passed, 2 ignored (Windows, branch `feat/backlog-2026-10`, 2026-10-21); 311 passed, 2
  ignored on Linux with `--features remap` (WSL Ubuntu, before the last review-fix commit).
- Linux `cargo clippy --all-targets -- -D warnings`, also with `--features sonar`: clean (WSL, 2026-10-15).
- `cargo report future-incompatibilities --id 1`: "no reports are currently available".
- `cargo test --locked --features audio`: fails to link on Windows (no libpulse). Expected; not a code bug. The
  workflows that existed at the time covered `audio` on Linux for clippy and release build; those workflows have
  since been removed, so check the feature on Linux locally.

## How to work this list

- Items marked **[HW]** need the physical device. The owner has an Apex Pro TKL 2023 wired (`0x1628`) on Windows 11
  with SteelSeries GG installed. Other devices need an outside tester (named per item).
- Hardware steps: prepare the build and the exact commands, then ask the user to run them and report what the
  keyboard shows. Do not claim a result the user did not confirm.
- Stop GG before any `ssgg rgb` test on Windows (kill every `SteelSeries*` process); GG overwrites lighting at ~19 fps.
- Protocol labels: anything not confirmed on hardware stays `[EXPERIMENTAL]` / `[PLACEHOLDER]`. Promotion needs a
  commit naming the device model and test date.
- Run `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D warnings` and `cargo test --locked` after code changes. `cfg(unix)`
  code does not compile on Windows; check it in WSL (`CARGO_TARGET_DIR` outside `/mnt/c`).

---

## P1. Apex Pro TKL 2023 wired (`0x1628`): finish lighting

Lighting is the only part replayed from `ssgg` so far (one solid red, 2026-10-14).

1. **[HW] Lighting test matrix**, GG stopped, `.\target\debug\ssgg.exe`:
   - `rgb color 00FF00`, `rgb color 0000FF`, `rgb color FFFFFF` (all keys, correct colour?)
   - `rgb off`
   - `rgb brightness 50` then `rgb brightness 100` (does the brightness path scale RGB for this model, or send a
     command the keyboard ignores? GG does software scaling only.)
   - `rgb effect breathing`, `rgb effect spectrum`, `rgb effect wave` (animated effects need a running loop; note
     whether the CLI returns immediately)
   - `rgb perkey ...` (read `PerKeyAction` in `src/cli.rs` for syntax): set W, A, Esc, F1, arrow keys. Esc, F-row and
     nav cluster are in `WIRED_2023_KEYS` for lighting even though they have no profile slot.
   - Capture one run with USBPcap to confirm frames still match the GG layout (filter in [workflow.md](workflow.md#verification-tooling-windows)).
   Fix whatever fails. If brightness sends a no-op command for `0x1628`, implement it as RGB scaling in the 2023
   direct path (matches GG behaviour).
   Code state (2026-10-21): `rgb perkey` on `0x1628` sends the GG-layout 84-key frame, merged onto the last frame
   `ssgg` itself sent (`per_key_color`/`save_last_frame`/`load_last_frame` in `apex_pro/tkl_2023/mod.rs`) so unlisted
   keys keep their previous colour instead of going black; falls back to black with a warning when no frame was
   saved yet. `[HW] confirmed 2026-10-21`: `rgb perkey set-key W red` lit W red, other keys unaffected by the fix
   (prior behaviour, also confirmed same day: without a saved frame, unlisted keys went dark - this is why,
   see `docs/reconstructed/captures/apex-pro-tkl-2023.md`). Branch `feat/backlog-2026-10`: on direct-protocol
   models `rgb brightness` no longer sends `00 22 <level>`; it scales the frame colours in software (as GG does) and
   resends the last saved frame. Untested on hardware. Limit: the level lives in the running process only (see the
   `shortcut:` note on `set_direct_brightness`), so a later `ssgg rgb color` run sends full-brightness colours;
   persisting it needs the daemon to stop pre-scaling through `RgbController` first. Per-key *effects*
   (`set_per_key_effect`, `trigger_key_reactive`, `apply_per_key_effect_with_brightness`) still reach the generic
   `0x23` placeholder and `0x09` apply on direct-protocol models, but only `ssgg validate` calls them; the macro
   `impl_keyboard_with_delegation!` generates them, so overriding needs a macro split. Daemon animation on these
   models still collapses to the first zone colour (`set_zone_colors`); a per-key wave needs a key-position table
   the repo does not have.
2. **Extra output report before each frame.** The existing `initialize()` path sends `00 09 00 ..` as an output report
   before frames. Code comments say `0x09` makes the controller fall back to its stored profile. Check (by USBPcap
   during step 1) whether `0x1628` still sends it; if yes, test with it skipped for `0x1628` and keep whichever
   variant gives a stable frame. Code still sends it from `initialize()` for `0x1628` and `0x1642` (left alone on
   purpose: the confirmed lighting results above were obtained with it); `apply()` already suppresses it.
3. **[HW, Linux] hidraw path.** `send_feature` on Unix uses `info.path` for `0x1628`. Untested. Needs a Linux machine
   with the keyboard; record the result in the capture note.
4. **Status decision (ask the user).** After steps 1-3, ask whether to drop `[EXPERIMENTAL]` for the `0x40` lighting
   frame on `0x1628`. If yes: update `docs/opengg/reference/protocol-status.md`, the code labels and the docs in one
   commit naming "Apex Pro TKL 2023 (wired, PID 0x1628)" and the test date.

## P2. Apex Pro TKL 2023 wired: actuation and profile

**Changed 2026-12-08.** The 2026-10-21 "no-op" test of `0x2D` below went through the generic write that doubled the
report ID, so it says nothing about `0x2D`. GG's own specification has a live actuation frame (`00 38 61`) and a
profile read (`00 83 01`); upstream tested both on `0x1628` (2026-10-25, 2026-11-10) and they are ported,
`[EXPERIMENTAL]`, tested upstream and not here, unsafe mode only. Writing the profile stays unwired until a write
sequence is confirmed on hardware. The text below is the state before the port.

`ssgg actuation` sent the experimental `0x2D` command (owner, 2026-10-21: no feel or GG-visible change, report ID
doubled). GG instead rewrites the 12,500-byte on-board profile, and a live HID trace of the
engine (2026-10-21, see `docs/reconstructed/captures/apex-pro-tkl-2023.md`, "Live HID trace and engine memory
read") found **no `GET_FEATURE` transfer at all** over a minute that included the owner viewing GG's own
actuation page - GG's UI reads its cached config, never the board. This is not a gap in `ssgg`'s HID coverage;
there is nothing on the wire to read on this firmware. Writing the profile stays blocked on a read-back
command for the same reason: the checksum is solved, but there is no way to get a current blob to modify, and
none is expected to turn up without new firmware.

1. **Done 2026-10-15, still blocked:** `keyboards/apex_pro/tkl_2023/profile.rs` has the checksum, `set_actuation`
   (rejects unknown mm values and keys without a slot) and the 25-chunk split, all unit-tested. Not wired to any
   command: no read-back exists (confirmed 2026-10-21, not just undiscovered), so there is no current blob to
   modify and a write would overwrite the board's other on-board settings with a stale/synthetic blob. Leave
   unwired unless a read-back command surfaces on a firmware update.
2. ~~Actuation calibration conflict~~ resolved 2026-10-29 from GG's own millimetre-to-raw table
   (`baseActuationMapping` in the engine bundle): `.1 → 5:5`, `1 → 18:21`, `1.8 → 42:47`, `2 → 52:57`,
   `3 → 123:134`, `4 → 219:224`, and GG's default actuation for the family is **1.8 mm**. The live read
   of the owner's board (`h=47, l=42`) is the 1.8 mm point and the earlier capture's (`h=21, l=18`) is
   the 1.0 mm point: the labels of the two readings were swapped, both raw pairs were right.
   `ACTUATION_POINTS` now carries GG's own table.
3. ~~Capture GG startup to check for a read-back command~~ superseded by the 2026-10-21 live trace above: there
   is none. **Still open, needs a capture** (USBPcap, started before launching GG): the init-sequence byte
   meanings `b1`, `b2`, `34`, `38 66`, `38 67`; the profile tables at blob offsets 1080, 1224, 1590.
   `second_actuation_thresholds`'s field name is now known (2026-10-21 live read, all zero on the owner's
   board) but not its blob offset. Its meaning is now known too (2026-10-29): it is the per-key **second
   actuation point** that decides when a key fires its dual binding, and the dual binding layer is
   `mappings.button_second_actuation_mappings`.

## P3. Apex 3 TKL (`0x1622`) RGB not applied (issues #173, #257)

The code already sends `0x21` with selector `0xFF` and `R G B` per zone (OpenRGB 8-zone layout). Changed on the
branch (untested): `Apex3Tkl` no longer sends the APPLY `0x09` from `initialize()`/`apply()`, which OpenRGB's
8-zone controller never sends (checked against its source 2026-10-21) and which our own notes say reverts direct
lighting on other models. Open differences:

1. **[HW, outside tester]** `yann-morin-1998` offered to test on #257. Push a branch, post exact commands
   (`ssgg -d rgb color FF0000`, `ssgg rgb off`, `ssgg rgb brightness 50`) and ask for debug logs. Confirm with the
   user before posting on GitHub.
2. #257 duplicates #173; close #257 in favour of #173 once the test result is in (ask the user first).

## P4. Apex Pro original (`0x1610`) RGB does nothing on Linux (issue #283)

Reporter (NixOS) sees successful HID writes but no change. `0x1610` uses the generic 1-zone path.

Done 2026-10-15: ssgg sent a 65-byte `0x21` output report; OpenRGB uses a 643-byte feature
report `00 3A N [usage R G B] xN` on interface 1 with no init. `0x1610` now goes through `ApexProTkl2023` with packet
ID `0x3A`, the 112-key table, and Unix hidraw interface 1. Remaining: ask the reporter to test (confirm with the user before posting). Which
collection Windows discovery picks for `0x1610` is unknown.

## P5. GitHub close-out (ask before any GitHub write)

- #211 (Arctis Nova Pro Omni `0x2290`): now detect-only (its protocol is unknown; `GenericHeadset`'s guessed `06 xx`
  bytes are no longer sent to it). Needs a [manual USB capture](adding-a-device.md) before any support. #165 (Apex Pro
  TKL Wireless 2023 `0x1630`): registered in code with tests. Ask the reporter to confirm on hardware, then close.
- #276 (Aerox 9 Wireless `0x1858`, Arctis Nova 7 `0x22A1`, Apex M750 `0x0616`): all three now have `[EXPERIMENTAL]`
  support on the branch (mouse Modern family, Nova 7 family, M750 solid colour). Ask the reporter to test with exact
  commands; none ran on hardware.
- #280: repo link is 404. No longer needed for the checksum; decrypted `.edevice` files would still help with P2.3.
- #277 (Sonar deeplink config import): format researched 2026-10-15, see `docs/reconstructed/database.md` ("Shared config
  links"). Link = base64 CDN URL to the config JSON. Still unknown: how to create a config in Sonar (body of
  `POST /configs` or the `retrieveFromUrlHash` hash form). Scope after that is known.

## P6. Maintenance (low priority)

- CodeQL default setup fails on every push: its `c-cpp` job finds no sources (the only C file,
  `mock_udev/include/libudev.h`, is deleted in the pending commit). The REST API cannot set a language list that
  includes Rust, so untick C/C++ in Settings > Code security > CodeQL (manual, 2026-10-15).
- ~~Typed `HidCommand`s for the direct frame and `0x4B` init~~ done on the branch (`DirectFrameCommand`,
  `DirectInitCommand` in `hid_reports.rs`; bytes identical to before, covered by the existing frame tests).
- `src/main.rs` split: see the branch history (`refactor: move onboard, performance and diagnostics commands out
  of main.rs`); the active families (`cmd_rgb`, `cmd_profile`, `cmd_headset`, ...) stay in `main.rs`.

## P7. Fork imports not yet taken (analysed 2026-10-21)

Source forks: SarhanSoft/steelseriesgg-rs `linux-parity` (a parallel rewrite from 2026-09-25; nothing cherry-picks,
re-apply by hand) and JaimeMarques/steelseriesgg-rs `fix/audit-safety-and-ui`. Rules for every item: typed
`HidCommand`s (no raw byte arrays), `[EXPERIMENTAL]` labels, no setting write that also saves to the device, any
save behind `--yes` and only on a hardware-confirmed family. Fork headset data derives from HeadsetControl (GPL-3.0)
and OpenRGB (GPL-2.0): take facts, write our own code and test vectors.

- Pollrate rebind and persistence: Sarhan `src/pollrate.rs` unbinds and rebinds the SteelSeries `usbhid`
  interfaces so a changed `mousepoll`/`kbpoll` applies at once, and `--persistent` writes
  `/etc/modprobe.d/ssgg-usbhid.conf`. Ours only writes the parameter and saves to `config.toml`.
Taken on the branch (all `[EXPERIMENTAL]`, none run on hardware):
- Input remapper: feature `remap` (`src/input/`, `ssgg remap run|list`). Only key-to-key and key-to-combo, no
  macros/text/launch; escape chord LCtrl+RCtrl+LShift+RShift held 2 s. Never run against a real keyboard.
- Mice, rivalcfg "Modern" family only (24 PIDs: Aerox 3/5/9, Prime Mini/Wireless, Rival 3 Gen 2, Rival 5): DPI, poll
  rate, colour, battery via `ssgg mouse`. No save command anywhere.
- Headsets: Arctis Nova 7 family (15 PIDs) with sidetone, auto-off, mic volume, status via `ssgg headset`. No save
  `00 09` is ever sent, so sidetone may not stick on Gen 2.
- OpenRGB / fork keyboard families: Apex 9 TKL/Mini (`0x40`, 513 bytes, no init), Gen 1 `0x3A` models (Apex 5,
  Apex 7 TKL, Apex Pro TKL, Apex Pro 2024) on the direct path, Apex M750 solid colour (slot-to-key map unknown).

Still open:
- Other mice families (Prime/Prime+, Old, Rival 3, 310/TEN, wireless-old) and the rest of Sarhan's mouse table.
- Other headset families from Sarhan's `models.rs` (Arctis 1/7/9, Pro Wireless, Nova Pro Wireless, 7+, Nova 3/5):
  its `with_save` appends the save sequence to every write; strip that before using the data.
- Firmware probe: OpenRGB says Apex Pro TKL / Apex 9 switch to the Gen 3 protocol from firmware 1.19.7; ssgg does
  not probe firmware to choose the packet.
- Apex 3 (`0x161A`, tri-zone) and Old Apex (`0x1202`, `0x1206`) layouts exist in Sarhan's `protocol.rs`; not taken.
- Nova 7 Gen 2 (`0x227e`) Save `0x09` (Jaime `nova7_gen2.rs`): Save persists to the headset; not taken.
- Remapper gaps: no hot-plug (an unplugged keyboard ends the session), no LED capability on the virtual device.
- Desktop window: superseded by the Tauri window (P10); do not import the old `ssgg-gui`
  (feature `desktop`, wry + tao).
- Skipped on purpose: Sarhan engine/control API (`src/engine`, good token and Host-check design to copy), PipeWire
  mixer, rebranding; Jaime Electron app, native PipeWire RPC service (unconditional `pipewire`/`libspa`
  deps), Snap/.deb, `apex_gen3.rs` (duplicates `0x1642`), branding.

## P8. Hardware checks owed by the 2026-10-21 branch

Nothing below has run on a device. Ask whoever owns the device; record device, firmware and date; promote a status
only per `docs/opengg/reference/protocol-status.md`.

- **[HW, owner, GG stopped]** Apex Pro TKL 2023 `0x1628`: `rgb color 00FF00`, `rgb brightness 50` then `100` (frame
  dims and restores?), then `rgb color` again in a new run (full brightness: known limit).
- **[HW, outside]** Apex 3 TKL `0x1622` (#173/#257): `ssgg -d rgb color FF0000`, `rgb off`, `rgb brightness 50` with the
  new no-APPLY behaviour.
- **[HW, outside]** #283 `0x1610`, #276 (`0x1858` `ssgg mouse`, `0x22A1` `ssgg headset`, `0x0616` `rgb color`),
  Apex 9 (`0x1634`, `0x1620`), Apex 5 / Apex 7 TKL / Apex Pro TKL / Apex Pro 2024 (`0x161C`, `0x1618`, `0x1614`,
  `0x1640`), other Nova 7 PIDs, other Modern-family mice.
- **[HW, Linux]** `ssgg remap run` on a real keyboard, including the escape chord and unplug behaviour.

---

## P9. Screen (OLED) of the keyboards: the 2022/2024 family

**The protocol is known (2026-10-26)**: the picture goes out in one feature report, `00 65 <640
bytes> 00`, and nothing else on the board is touched. Measured with GG running on an Apex Pro 2024
(`0x1640`): GG sends the frame when it deploys the configuration, and the 640 bytes are the picture
it keeps in `devices.settings.oled_display.data`, byte for byte.

- **The picture is column by column.** The byte of a pixel is its column plus the row block it
  belongs to (`column + (row / 8) * 128`) and the bit inside the byte is the row inside the block
  (`row % 8`). Decoding GG's own content that way shows the name of the model on the screen; the
  legacy platform (the Apex 7 `0x1612`) stores the picture row by row instead, which is what
  `protocol/macho/profile.rs` already says. Both layouts are in `src/screen/mod.rs` (`BitmapLayout`).
- **The bindings of GG are in its database** (`game_integration_event_bindings`, read only): the events
  of the `STATS` game (`System Monitor`) carry the icon of `screener.lisp` (27 CPU, 28 GPU, 29 RAM,
  43 TEMP) in the zone `one`, and the lines of the event: `percent` and `data` for the devices with
  room for two lines (`screened-2-lines`, `screened-3-lines-or-more-2-lines`), `title`, `percent` and
  `data` for the ones with three (`screened-3-lines-or-more-3-lines-or-more`). The title is not drawn
  on a two line screen: the icon names the event.
- **The icons of `screener.lisp` are 32 pixels wide**, one row of four bytes, and the four numbers of the
  row are the four bytes **from left to right**. The bits inside a byte are packed the other way round
  than the usual 1 bpp convention: the left pixel of a byte is its **highest** bit. Both facts are read
  out of the device specification of GG: the icon row is spliced straight into the row of the picture
  (`merge-icon-text-image-data` does `(append-bytes icon-row-data (drop 4 text-row-data))`), so its
  first byte is the leftmost one, and the rasteriser of the engine writes the picture with the left
  pixel of a byte in the highest bit. The reading was checked against the photos of the panel: the RAM
  icon is not symmetric (two pixels wide on the left, three on the right) and the photo shows it that
  way. **The earlier reading of this file was wrong**: it took 24 pixels of the row, in the reverse
  order, with the left pixel in the lowest bit, which is the mirror of the truth. `src/screen/icons.rs`
  now holds all 41 icons with the right encoding, and `draw_icon` reads them the right way round.
- **The device specifications of GG are not opaque**: the `*.edevice` files are OpenPGP messages
  (AES-128, S2K type 3) and the passphrase is in the engine (`pkg/utils.fileencryption.DecryptDeviceFile`
  builds it from two 64-byte constants at `0x140D151E4` and `0x140D15229`). All 424 decrypt and verify
  their MDC, and they are plain LISP: that is where the screen of every device is described.
- **There are two ways to write a picture on a panel, and they are not the same**:
  `oled_display` is `00 65 <640 bytes>` (the picture of the *profile*, the name of the model) and
  `gamesense_oled_display` is `00 61 <640 bytes>` (the picture of the *screener*, the System Monitor);
  `disable_gamesense_oled` is `00 69` and the 2022/2024 TKL uses `oled_direct_write` (`00 1F 81`).
  The profile sequence of GG writes the screener picture twice with `0x61` and then the profile picture
  with `0x65` and switches the feature off, which is why **the board paints its own status bar over
  the top of a profile picture and not over the screener one**. `ssgg screen show` now uses `0x61`.
- **The layout of the screener is the one of GG**: the icon in a slot of 32 pixels at column 0,
  centred in the 40 rows of the panel, the text at column 34 (`icon-width-offset + 2`) and the block of
  the lines centred in the height of the screen: the space is `(height - lines * 16) / (lines + 1)` and
  the baseline of a line is `(space + 16) * (index + 1)`, so for two lines on 128x40 the cells start at
  row 2 and row 21. The photos of the panel settle it. The old constants of `src/screen/mod.rs` (the
  ink of the first line at row 19, ten rows between the lines) were wrong.
- **The stats visualization of ssgg is the daemon** (`ssgg daemon`): the stats producer samples the machine
  every second and publishes the events, the GameSense server draws them and the screen writer puts them
  on the panel. The picture is written again every second with the figures of the moment and the
  statistic changes every five seconds, in the order of GG (CPU, GPU, RAM, TEMP). The picture goes out
  with `0x61`, so it takes the whole panel. Three things had to be fixed for that: the writer used to
  share the state lock with the RGB animation loop and waited seconds for it, it advanced its index
  even for the events the machine does not report (no GPU, no temperature sensor on Windows), and it
  wrote the picture with the command of the profile. The pictures now go to the writer over a channel
  of its own, it cycles over the events that are there, and the two cadences are separate settings
  (`[stats] screen_interval_secs` and `[stats] screen_switch_secs`).
- **There is no fullscreen mode of the OLED.** The word does not exist in the engine nor in the UI
  (outside the unrelated Moments video editor), nor in the 424 decrypted device specifications. The
  System Monitor takes the whole panel because the keyboard has a single screen zone:
  `screen-dimensions` is `{one: '(128 40)}` and `max-lines-supported-per-screen-zone` is `{one: 2}`.
  The device class of the Apex Pro 2024 is `screened-2-lines`, so the binding that applies to it draws
  the icon and two lines, and the icon names the event instead of a title. On the headsets the screener
  draws into a rectangle instead of the whole panel (`draw_bitmap`, command `0x93`, `x: 0, y: 12,
  width: 128, height: 52`).
- **The layout of the screen** (from the photos of GG's System Monitor on an Apex Pro 2024): the icon
  on the left of the picture, at column 0, centered in the height of the area below the status bar;
  the two lines of text on the right of it, from column 32, the ink of the first one at row 19 and the
  second one ten rows below.
- The renderer is 1:1 with GG: the icons of `screener.lisp` (27 CPU, 28 GPU, 29 RAM, 43 TEMP) and
  the 8x16 glyphs of GNU Unifont, the font GG ships in `apps/engine/fonts`.
- The frames of the events are the ones GG sends (captured from the engine): `title`/`percent`/`data`
  for CPU, GPU and RAM, `title`/`celsiusCPU`/`celsiusGPU` for the temperature, one decimal in the
  locale of the machine (`"14,2%"`, `"4 GHz"`), the temperatures with a dot (`"CPU: 59.4 C"`), the
  title of the temperature event `"TEMP."` and the value `0` on every event.
- **The board keeps the top of the panel for itself.** It paints the profile name and the status
  icons (battery, wireless, mute) over the picture: the picture has to stay below row 17, where GG's
  own picture for the model name starts. The board replaces the buffer (the test pattern
  `ssgg screen pattern` wipes the previous content), so no clearing is needed. The status bar cannot
  be turned off: `0x69` (the command GG sends behind the picture), `0x6a`, `0x6d`, `0x1a` and `0x1b`
  were all tried in front of and behind the picture and the bar stayed. The area below it is 23 rows
  of the 40 the panel has, and the text takes two rows of it, the icon the 32 pixels on the left.
- **Verified on the hardware** (Apex Pro 2024, 2026-10-26): the display shows the icon, the
  percentage and the data, and the status bar of the device is untouched.
- **How GG drives the screen of the 2024 family** (the platform GG calls `macho`): the profile of the
  device has a field `macho_oled_display_sequence` next to `oled_display`, and the engine fills it
  with the pictures of the screener. The device spec also has a field `enable_gamesense_oled`.
  The engine of this machine dispatches the events of the `STATS` game (the `System Monitor` app of
  `apps/engine/engineApps/system-stats` sends them every two seconds) but writes no picture to the
  keyboard: the reason is in the engine log, every command to that device failed (`0xfead7007`),
  and the one of the screener with it (`gamesense_oled_display`, `0xfeadfa11`). The full reverse of
  the feature is in `docs/reconstructed/system-monitor.md`.
- The Apex 7 (`0x1612`) has the read path and the OLED block at offset 1385, so it can also be
  written through the profile (`ssgg screen show --slot N` reads the slot, replaces the OLED block,
  fixes the checksum word and deploys the slot). That path is not needed for the 2022/2024 family
  any more.

## P10. The user interface is a native window (Tauri)

The browser editor (the profile editor (`opengg gui`), 131 kB of JavaScript) and the webview
around it (feature `desktop`, wry + tao) are gone. `opengg gui` opens one native
window (Tauri 2) with three pages: **RGB** (the lighting of the keyboard, sent
to it directly: the effect, the colour, the speed, the brightness), **Keybind**
(the board, the inspector and the on-board profile editor) and **OLED** (the
System Monitor preview and the on-board image editor). The page is HTML and CSS,
and the glass of the system (the acrylic of Windows 11) is behind it.

- The page is plain files (`src-tauri/frontend/`): no frontend bundler, no
  `node_modules`. `withGlobalTauri` gives it the calls of the program.
- The tables of the editor (the board geometry, the HID and consumer names, the
  mouse and META actions, the binding groups) were ported from the old
  `app.js` by a script, so they could not drift from it; the result is plain
  data now (`src/gui/tables.rs`), and the page receives them as JSON.
- The usage-code tables were already in the crate (`protocol::macho::profile::OFFSET_TO_HID`,
  `hid_to_offset`, `function_name`) and are not duplicated.
- The feature `gui` is on by default. On Linux it needs the system libraries
  of the webview, listed in the root README.
- The window opens at 900 by 600, its smallest size.
- The daemon owns the lighting while it runs (it also paints the overlays of
  the games), so the window tells it what to paint over a channel instead of
  painting over it. The daemon paints a frame only when the frame changed: a
  still effect is written once and the lights are left to whoever else manages
  them (OpenRGB).
- Every control of the RGB page applies itself: touching a colour or picking
  an effect paints the keyboard at once, and the page shows what the effect
  looks like on a drawing of the keyboard. The speed goes at most 1 Hz.
- *Another program manages the lights* hands the LEDs over for good
  (`[lighting] external` in the configuration): the daemon stops painting them
  and the window dims the controls.
- The daemon does not write the same frame thirty times a second, and it does
  not warn about it: the performance monitor said "degraded" on every frame
  because the frame rate is measured once a second, and the warning was the
  log the user asked to have gone.
- *Read from the keyboard* reads the on-board profile of the connected
  keyboard and opens it in the editor. The read needs a keyboard that answers
  the on-board protocol, and a keyboard whose control interface is free: the
  daemon holds it while it runs.
- **The three binding layers** (2026-10-29): the editor now edits the base
  layer, the META layer and GG's third one, the **dual bindings** (the key
  pressed past its second actuation point). Read out of GG's own engine
  bundle and its database, not guessed: `button_second_actuation_mappings` is
  the third table, the per-key `second_actuation_thresholds` are the points
  that decide when a dual binding fires, and GG's rules are enforced (at most
  eight dual bindings, a key needs a second actuation point, and it has to be
  deeper than the primary one). The dual layer appears only on the keyboards
  that have one. The editor also names the target of a binding (a key, a media
  key, a meta action) instead of asking for raw hex.
- **The actuation point of a key** (2026-10-29): the editor now shows and sets
  the depth a key has to be pressed to fire, in millimetres, the way GG shows
  it. The millimetre-to-raw tables are GG's own, one per keyboard family, read
  out of the bundle of the installed GG: the registry maps
  `"./<family>/configuration"` to the module that names the table of the
  family, and the ten families of the Apex Pro line each have their own scale.
  `src/gui/actuation.rs` holds them. The primary point and the dual point share
  the scale, and GG's rule holds between them: neither point can be moved past
  the other. A value the table of the keyboard does not hold has no distance to
  show, and the editor falls back to the raw values.
- **The release of a key** (2026-11-07): the editor now edits the per-key
  **release mode** (off, Rapid Trigger, Key Guard, both) and the **Rapid Trigger
  sensitivity** (the distance in tenths of a millimetre). The four values of the
  mode are GG's own, read out of the engine bundle (`rapidTrigger` and
  `protectionMode` share one byte), and the sensitivity is the
  `rapid_trigger_sensitivity` of GG's database (0.2 mm by default). Both go
  into the profile of the 2022+ family, at offset 1446 and 1516.
- **The Rapid Tap pairs** (2026-11-07): the editor now edits the switch and the
  pairs of the Rapid Tap (the SOCD of the keyboard), with the four modes of GG
  (`RAPID_TAP_MODE_LAST_INPUT`, `_KEY_1_WINS`, `_KEY_2_WINS`, `_NEUTRAL`) and
  GG's own rules (a pair needs two keys, a key cannot be in two pairs, and a key
  with a macro, a dual binding or the Key Guard cannot be in one). The pairs go
  into the profile of the 2022+ family (offset 2650) and into the Rapid Tap
  block of the legacy payload (schema B).
- **The Keybind page was redone** (2026-11-07): the page is now in three zones
  (the rail with the profile and the write, the board with the inspector, the
  panels of the profile on the right), the inspector ends with the **summary** of
  the selected key (what it does on the three layers and how it behaves), and
  the write to the keyboard has a button of its own in the rail.
- **The keybind path is limited to the tested keyboard and is still offline only** (2026-11-13): the page
  edits the Apex Pro Gen 3 (2024, `0x1640`) alone, the
  on-board profile write on that model is refused before the keyboard is opened
  (`ensure_profile_write_allowed`) and the codec's `write_plan` refuses too, and
  `plan_observed_2024_bindings` requires a complete 40,960-byte raw image with identity, coverage,
  schema and CRC verified. It changes only explicitly requested normal keyboard entries and CRC,
  preserving the complete original tail and macro block; it never pads missing bytes. It remains
  offline and carries the writer refusal. The separate lighting file is not modified by this planner.
  **Resolved after the re-scan**: the 350 bytes the layout adds to the legacy one are
  `button_second_actuation_mappings`, 70 entries of 5 bytes at 725..1074 (`base_apex_pro.lisp:342`);
  they are zero in every captured profile, so the association is documented but not exercised.
- **The macro block of the 2022+ family is written again** (2026-11-07): the
  blob used to leave the 9,600 bytes empty, so a key bound to a macro lost it.
  The grammar of GG was read out of the bytes a keyboard wrote (`Some rebounds`)
  and of the engine that converts the macros (`libsteelTranslateMacroToOnboard`):
  a record is `0x77 | playback 1..5 | number of events u16 | flags u16 | delay
  u16`, then events of four bytes (`0x02` key, `0x04` wait, `0x00` mouse, `0x01`
  wheel, `0x0C` tilt). **A binding names its record by the offset of the record
  in the block, in four-byte units** (0, 7, 11 and 21 in the profile with GG
  macros), not by an ordinal times a stride: the grammar of the crate was wrong
  on that point and on the size of a press, and both are fixed. The block goes
  into the blob at offset 2704.
- **The OLED page** has a Monitor view (the daemon's live screen, with the statistic
  picker and the Windows CPU sensor consent button) and an Image view (draw,
  import a bitmap, clear, invert, reset to the logo).
- **On Windows `opengg` without a command is the app**: the window opens,
  the device control and the statistics on the panel run behind it, closing the
  window hides it instead of stopping it, and the tray icon brings it back. The
  console window of a graphical run is hidden.

The details are in `docs/opengg/development/desktop-app.md`.

## Done or dropped (do not redo)

- System stats (2026-10-23): `src/stats/` (CPU, memory, GPU best-effort, temperature) + `opengg stats`
  (`--json`, `--watch`, `--interval`) + daemon producer that publishes `UPDATE-CPU-STATS`,
  `UPDATE-GPU-STATS`, `UPDATE-RAM-STATS`, `UPDATE-TEMP-STATS` under the `STATS` game, the event contract
  reversed from GG's `apps/engine/engineApps/system-stats` and its `AddGameSenseSystemStats` migration.
  Screen support was added later; see P9.
- Device registration (#276): superseded on `feat/backlog-2026-10`, which implements all three devices as
  `[EXPERIMENTAL]` (the Aerox 9 skip is lifted by user decision 2026-10-21). `0x2290` is now the detect-only one.
- Issue #120 audio hang (5 s timeout in `src/audio/pulse.rs`).
- Protocol-docs reconciliation, capability-label cleanup, Windows pollrate "unsupported on this driver" notice,
  SignalRGB research (it drives devices directly via its own plugins; no SteelSeries bytes in public docs).
- Apex Pro TKL 2023 wired: GG capture, 84-key lighting table, 645-byte frame, interface-1 path, profile slot map
  (`WIRED_2023_PROFILE_SLOTS`), GG-engine warning. Committed in `f430380`.
- Old TODO items: clippy-ci / future-incompat errors (resolved, see Baseline); `ssgg_bug_report.json` triage
  (dropped: the file was never provided); issue #6 Arch compile (closed `not_planned`).
- `docs/internals/` consolidation (2026-10-15): capture-note "Transport" section matches the 645-byte /
  `info.path` code for `0x1628`; `0x40` and `0x2D` relabelled `[EXPERIMENTAL]` with a link to the capture note;
  `protocol-keyboard.md` merged into `devices.md`; index in `docs/opengg/development/README.md`.
- Old Phase 2 task "replace placeholder `KeyAddress` values for the 2023 model": superseded for `0x1628` by the
  HID-usage table from the GG capture.

## Reference projects

- Apex RGB: OpenRGB `SteelSeriesApex8ZoneController`
  (https://gitlab.com/CalcProgrammer1/OpenRGB/-/blob/master/Controllers/SteelSeriesController/SteelSeriesApex8ZoneController/SteelSeriesApex8ZoneController.h),
  https://github.com/AstroSnail/apexctl, https://github.com/FrankGrimm/apex7tkl_linux,
  https://github.com/not-jan/apex-tux
- Sonar / audio: https://github.com/PrzemekkkYT/GGSonarRev, https://github.com/wex/sonar-rev,
  https://github.com/Mark7888/steelseries-sonar-py, https://codeberg.org/Birbwell/linuxmix,
  https://github.com/Dymstro/nova-chatmix-linux
- Forks (see P7): https://github.com/SarhanSoft/steelseriesgg-rs, https://github.com/JaimeMarques/steelseriesgg-rs
- Research only: https://github.com/flozz/rivalcfg, https://github.com/llMBQll/OmniLED,
  https://github.com/Sharper-Flow/Open-G-Hub
