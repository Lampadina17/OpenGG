# ➕ Adding support for your SteelSeries device

OpenGG needs measured protocol evidence before controlling an unsupported device.
Capture tools are not bundled: record official SteelSeries GG traffic manually with
[Wireshark](https://www.wireshark.org/) and [USBPcap](https://desowin.org/usbpcap/).

## Record a capture (Windows)

1. Install Wireshark and USBPcap from their official sources. USBPcap requires
   administrator rights; reboot if its installer asks.
2. Connect the device over USB (a wireless dongle counts). Record its model, VID/PID,
   firmware, GG version and date.
3. In Wireshark, select the USBPcap interface for the device's hub and start capturing.
   Close and reopen GG if you need its initialization traffic.
4. Change one setting at a time in GG. Note the timestamp, old value and new value
   for each change. Include idle intervals to distinguish periodic traffic.
5. Stop capturing and filter to the device's USB bus/address. Export the displayed
   packets to a separate capture; a display filter alone does not sanitize the
   original file. Check the address again after reconnecting the device.

**Privacy:** USB captures can include typed keys, mouse activity and traffic from
other devices on the hub. Do not type passwords or private text while recording.
Review and sanitize captures before sharing them; nothing is automatically filtered
or redacted.

## Share the evidence

Open an [issue](https://github.com/Ven0m0/steelseriesgg-rs/issues/new) with the device
details, timestamped actions and a sanitized capture or download link. State which
settings were tested and which remain unknown.

## From capture to code

1. Compare reports before and after each setting change. Document the interface,
   report type, length, byte layout and open questions in
   `docs/reconstructed/captures/<device>.md`.
   [The Apex Pro TKL 2023 notes](../../reconstructed/captures/apex-pro-tkl-2023.md) are an example.
2. Register the PID in `src/devices/mod.rs`. A keyboard gets its class, frame and interface as one row of
   `KEYBOARD_MODELS` in `src/devices/keyboards/models.rs`; other devices are wired in `src/devices/discovery.rs`.
   Build reports with typed helpers in `src/devices/hid_reports.rs`, not guessed bytes.
3. Add critical regression tests for report layouts, invalid inputs and safety gates.
   Label unqualified paths `[EXPERIMENTAL]`; see [protocol-status.md](../reference/protocol-status.md).
4. Run formatting, Clippy and the relevant tests as described in
   [workflow.md](workflow.md). A capture-specific probe belongs in `src/bin/`
   and needs the `dev-tools` feature, so it stays out of normal builds and installers.

A capture proves what official GG sends, not that OpenGG can safely replay it.
Do not write on-board profiles or firmware based on incomplete layouts or unknown
checksums. Preserve existing safety gates, including the Apex Pro profile-write block.
