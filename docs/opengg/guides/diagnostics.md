# 🩺 Diagnostics and benchmarks

OpenGG has two kinds of diagnostics:

- **read-only inspection** — `devices`, `status`, `hid-logs`, `bug-report`;
- **hardware tests** — `validate`, `test-device`, `verify-performance` and the
  `performance` family. These send frames to the connected keyboard.

Read the warnings before running the second group on hardware you care about.

## Inspect

### `opengg devices`

One row per physical device, with name, type, product ID, serial and battery when the
device answers. Use it to:

- confirm the keyboard is visible before any write;
- find a product ID for `--device`;
- see whether a wireless mouse appears as a wired device, a receiver, or both.

### `opengg status`

```text
opengg status [--device all|keyboard|headset] [--refresh <ms>]
```

Continuously prints connection state. Defaults: all devices, 1000 ms. A device that
disappears and returns is reported again; the daemon is the component that restores its
state.

### `opengg hid-logs`

```text
opengg hid-logs [--file] [--device <keyboard|headset>]
```

Turns on HID logging and filters the stream. With `--file`, the log is also written to
`logs/opengg_hid_diagnostics_<timestamp>.log` in the configuration directory.

For a complete capture, start with `--debug-hid` as well:

```bash
opengg --debug-hid hid-logs --file
```

The summary printed at exit includes framing statistics and the log path.

### `opengg bug-report`

```text
opengg bug-report [--output <file>] [--include-hid-logs] [--include-performance]
```

Collects system information, connected devices and configuration state into JSON. The
default output is `opengg_bug_report.json`.

- `--include-hid-logs` embeds the HID log. Do this only when a maintainer asks; it can
  contain device paths and raw traffic.
- `--include-performance` is accepted but performance metrics are not collected yet. The
  command warns and omits them.

Review the JSON before sharing it. Serial numbers, user paths and device names can be
present.

## Hardware tests

> [!CAUTION]
> These commands open the keyboard and send lighting or probe frames. Exit SteelSeries
> GG first. Do not run them on a device whose recovery path you do not know.

### `opengg validate`

```text
opengg validate [--benchmark] [--timeout <seconds>] [--output <file>] [--json]
```

Runs the RGB validator against every connected keyboard:

- opens each device and records capabilities (zone or per-key RGB);
- sends effect and colour tests;
- measures response time, with extra benchmarks when `--benchmark` is given;
- prints a health score and failed tests;
- optionally writes a text or JSON report.

The default timeout is 30 seconds per operation. A report is a snapshot of that run, not
a hardware qualification.

### `opengg test-device`

```text
opengg test-device <device-name-or-path> [--benchmark] [--verbose]
```

Runs automated responsiveness tests on one device. `--verbose` also prints passing
tests.

### `opengg verify-performance`

```text
opengg verify-performance [--duration <seconds>] [--effect <name>] [--output <file>]
```

Runs an animated effect and samples frame timing for the given duration (default 30 s,
effect `breathing`). The JSON output is suitable for comparing two builds on the same
machine.

### `opengg performance`

```text
opengg performance stats [--monitor <seconds>] [--output <file>] [--json]
opengg performance enable
opengg performance disable
opengg performance cleanup
opengg performance benchmark [--duration <seconds>] [--output <file>]
```

- `stats` prints counters collected by the optimization layer; `--monitor` keeps
  refreshing.
- `enable` and `disable` toggle those optimizations for the process; they are not
  persisted.
- `cleanup` clears caches.
- `benchmark` runs a fixed workload (default 10 s).

## Offline tests are separate

The automated suite is not a hardware test. It covers report layouts, profile integrity
and recovery, filesystem security, key release and privileged-action consent, and it
never writes to a connected keyboard, requests elevation or loads sensors.

```bash
cargo test --workspace --locked
```

See [tests/README.md](../../../tests/README.md) for the layout, focused checks and
platform-specific commands.

## What to include in an issue

1. `opengg --version` and host OS.
2. `opengg devices` output.
3. The exact command and its stderr.
4. `opengg bug-report` JSON, reviewed.
5. HID log only if requested.

Protocol claims in an issue need evidence: model, PID, firmware and whether the result
was observed on the device. See [Protocol status](../reference/protocol-status.md).
