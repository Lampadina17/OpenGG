# Tests

The suite protects state and hardware, not style. A test belongs here when a failure
could corrupt a profile, address the wrong device, bypass a security boundary, leave a
key stuck or perform an action the user did not consent to.

## What the suite covers

| Area | Examples |
|------|----------|
| Hardware report layouts | Frame geometry, checksums, HID field widths, slot mapping. |
| Safety gates | Write authorisation, recovery block, keybind scope, ambiguous device refusal. |
| Profile integrity and recovery | Decode/encode round trips, backup manifest verification, torn-read refusal. |
| Filesystem security | Permission tightening, path containment, `fs_security.rs`. |
| HTTP and IPC security | GameSense CORS and loopback policy, input validation. |
| Input release and escape | Remapper release paths, escape chord, stuck-key prevention. |
| Privileged consent | CPU sensor setup refuses without explicit confirmation. |
| Frontend safeguards | Upload handling, write-failure states, concurrency and stale-response guards. |

## What is deliberately excluded

- Constructor, getter and setter checks with no possible failure mode.
- Visual styling, layout and navigation coverage.
- Performance assertions that depend on the host.
- Live telemetry or sensor probes.
- Any test that writes to a connected keyboard, requests elevation or loads a driver.

Passing this suite is **not** hardware validation and does not qualify a blocked write.

## Running the suite

From any directory:

```bat
scripts\test.cmd
```

```bash
bash scripts/test.sh
```

The script runs `cargo test --workspace --locked` first, then the frontend tests. Rust
uses the committed lockfile. Frontend tests need Node.js 22+ or Bun and install nothing.
Arguments after the script name are forwarded to `cargo test`.

Run Rust only:

```bash
cargo test --workspace --locked
```

## Layout

| Path | Contents |
|------|----------|
| `src/**` | Unit tests beside the implementation. |
| `tools/cpu-sensors/src/**` | Unit tests of the workspace helper. |
| `fs_security.rs` | Public file API, asynchronous error paths and Unix symlinks. |
| `frontend/*.test.cjs` | Browser behaviour grouped by component. |
| `frontend/helpers.cjs` | Loads the real frontend scripts into isolated VM contexts. Each suite supplies only its own mocks. |
| `fixtures/profile/` | Captured regression inputs: images and their decoded JSON. |

The fixtures are not decoration. A synthetic encode/decode round trip can stay green
while a change breaks compatibility with real captured data. Keep the fixture files and
update them only with a new capture.

`src/bin/benchmark_*.rs` and the other probes are manual measurement tools, built with
`--features dev-tools`. They are not correctness tests and are never bundled.

## Focused checks

```text
cargo test --workspace --locked
cargo test --locked --no-default-features
cargo test --locked --features sonar
cargo test --locked --features dev-tools
cargo test --locked --test fs_security
bun test tests/frontend
node --test "tests/frontend/*.test.cjs"
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
```

On Linux, after installing the desktop and PulseAudio development libraries, also run
`cargo test --workspace --locked --all-features`. Do not use `--all-features` on Windows:
`audio` and `remap` bring Linux-only dependencies.

## Rules for test code

1. Use owned temporary directories, never fixed paths or the user's configuration.
2. Prefer injected timestamps and clocks over real sleeps.
3. Mock only at the boundary the test is about; do not replace the code under test.
4. Name the failure: the test should say which state or device could be damaged.
5. Hardware experiments stay in `examples/` or `src/bin/`, outside the automated suite.
6. Never weaken a safety gate to make a test pass.

See [the architecture notes](../docs/opengg/development/architecture.md) for the boundaries these
tests defend and [the workflow guide](../docs/opengg/development/workflow.md) for the local check
sequence.
