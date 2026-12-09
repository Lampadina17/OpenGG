# 💾 On-board profiles

An on-board profile lives in the keyboard's flash. Unlike a local profile written by
`opengg profile save`, it survives a reboot and is used by the keyboard itself,
including when OpenGG is not running.

OpenGG speaks a reverse-engineered protocol for on-board profiles. The frames are
confirmed on hardware only on the **Apex 7 (`0x1612`)**. Treat every other model as
read-only research material.

## Which keyboards answer

A keyboard answers the on-board profile protocol when it is built as a class with a
codec:

| Family | Product IDs | Codec |
|--------|-------------|-------|
| Apex 7 | `0x1612`, `0x1618`, `0x1652` | Apex 7 payload layout |
| Apex Pro | `0x1610`, `0x1614`, `0x1640` | Apex Pro payload layout |
| Apex Pro TKL 2023 and its wireless variants (`0x1628`, `0x1630`, `0x1632`) | — | **No codec**. The `0x1628` has a read of its own, `opengg onboard gen3-read` (`[EXPERIMENTAL]`, unsafe mode) |
| Everything else | — | No codec |

`opengg onboard` selects the keyboard itself. With one candidate it uses it; with more
than one it refuses and asks for `--device <PID>`. Two keyboards of the same model cannot
be told apart and stay ambiguous. Pass the product ID as hex (`1612` or `0x1612`).

`onboard backup` is currently restricted to the **Apex Pro 2024 (`0x1640`)**. The read
works on other codec families, but the full-region backup path is intentionally limited
to the model whose schema `0x000F` layout is documented and checksum-verified.

## Read

```text
opengg onboard read [--profile <n>] [--device <pid>] [--out <json>] [--bin <file>]
                    [--report <json>] [--hex] [--verify]
```

- `--profile` is GG's **config number**, 1-based. The default is `1`. The family maps it
  to a slot and rejects an out-of-range number in its own words.
- `--out` writes the decoded profile JSON. Without it, the profile name returned by the
  read is sanitized into the current directory (`Config 1` → `config_1.json`).
- `--bin` also writes the assembled profile image bytes.
- `--report` writes the read record: per-pull chunk headers, framing statistics, image
  hash and the first image bytes. This is capture diagnostics, not the profile.
- `--hex` dumps the image.
- `--verify` reads twice and compares the two images.

The read is **read-only**: it changes nothing on the keyboard.

```bash
opengg onboard read --profile 1 --out config_1.json --bin config_1.bin --verify
```

## Decode

```text
opengg onboard decode <file> [--out <json>] [--hex] [--hex-from <n>] [--hex-len <n>]
```

Turns a saved image into the same JSON report. It never opens a device. The default
output name is derived from the profile name in the image. `--hex-from` and `--hex-len`
control the optional hex slice; the defaults are `0` and `64` bytes.

```bash
opengg onboard decode config_1.bin --out config_1.json
opengg onboard decode config_1.bin --hex --hex-from 256 --hex-len 32
```

## Encode

```text
opengg onboard encode <file> [--out <bin>] [--check <bin>] [--hex]
                      [--hex-from <n>] [--hex-len <n>]
```

Turns a decode report back into profile payload bytes, file-only. The geometry comes
from the decoder's layout table and the checksum is computed here; the stored checksum
word in the JSON is ignored.

Encoding a whole Apex Pro 2024 schema `0x000F` profile is blocked after an unsafe hardware result. Offline
inspection is available; the Keybind page changes single, verified fields instead.

- `--out` defaults to the input file name with `.bin`.
- `--check <image>` compares the result with an image and reports the first difference,
  or that they are identical. Use the `--bin` of the read the JSON came from.

```bash
opengg onboard encode config_1.json --check config_1.bin
```

## Back up

```text
opengg onboard backup --out <dir> [--device <pid>] [--pulls <n>] [--verify]
```

Reads every slot and writes:

- one raw image per slot;
- `manifest.json` — format tag, creation time, product ID and name, firmware, window
  count, slot entries with file name, size, SHA-256, schema word and CRC result;
- `manifest.sha256` — a hash of the manifest itself, to detect accidental corruption.

`--pulls` is the number of 1024-byte resource windows per slot. The whole region needs
`40`; a legacy payload needs `12`; schema `0x000F` needs `13`. The CLI default is `40`.
`--verify` is enabled by default and reads every slot twice; a mismatch refuses the
backup. The manifest is written last.

The directory is created when missing. Existing files are not overwritten: the GUI
reserves a fresh `OpenGG-Apex-backup-<timestamp>-<nn>` directory instead.

```bash
opengg onboard backup --out backups/apex2024
```

A backup is off the device: a factory reset or a failed write cannot erase it. It is raw
profile slots, **not** a firmware dump and not a separate lighting file.

## Write

```text
opengg onboard write [<json>] [--bin <file>] --profile <n> [--device <pid>]
                     [--dry-run] [--yes]
```

A write rewrites one slot's stored profile and then makes the keyboard run that slot.

- Source: a decode report (`<json>`), encoded here, or `--bin` payload bytes written as
  they are. The two are mutually exclusive.
- `--profile` is required. There is no default: a write names the slot.
- `--dry-run` prints the frames in wire order and stops. **No keyboard is opened.**
- `--yes` is the authorisation. Without it, nothing is sent.
- `--device` selects the keyboard when more than one answers.

```bash
opengg onboard write config_1.json --profile 2 --dry-run
opengg onboard write config_1.json --profile 2 --yes
```

> [!DANGER]
> A write is the operation most likely to leave a keyboard unusable. A whole-profile write to the Apex Pro
> Gen 3 2024 (`0x1640`) once left it sending random input. The only write path for that model is the Keybind
> page's: it changes only bytes verified against GG captures, never in the
> running slot, and checks each write by reading it back. Do not add a bypass. Keep official SteelSeries GG available as a
> possible recovery aid; its ability to recover a particular failure or restore an
> OpenGG backup has not been established.

## Deploy a slot

```text
opengg onboard load --profile <n> [--device <pid>]
```

Sends GG's deploy frame (`0x89`) to make the keyboard run the chosen slot. It changes
what the keyboard is using **right now**; it does not rewrite a slot. Confirmed on the
Apex 7.

## Safety model

The gates are deliberate and fail closed:

1. **Selection** — an ambiguous keyboard is refused, never guessed.
2. **Write authorisation** — `--yes`, or an explicit confirmation in the app.
3. **Write planning** — the frame plan is built before anything is sent; a geometry the
   model cannot represent is an error.
4. **Read-back** — after a restore, the slot is read back and compared; a difference is
   reported.
5. **Backup verification** — manifest format, plain file names, path containment, length,
   SHA-256, schema word and (for `0x000F`) CRC-32/MPEG-2.
6. **Recovery gate** — restore and deploy from a backup are disabled until an explicitly
   authorised hardware canary qualifies the writer. The constant is `false`.

Restoring a backup, deploying a restored slot and writing a whole Apex Pro 2024 profile are
therefore **not supported operations**, not "untested features you can try anyway". The Keybind page's
verified changes are the exception, described in [Desktop app](desktop-app.md#keybind-page).

## Recovery readiness for Apex Pro 2024

An intact backup is essential but is **not itself a working recovery procedure**.
Before any future hardware write can even be considered, establish all of the following:

- A complete, independently verified off-device backup of every slot, with its
  manifest, slot hashes and CRC checked again; keep a separate copy. Historical
  backups do not establish the keyboard's current state or prove their own origin.
- A separate working mouse and a way to operate the PC if the keyboard stops working.
- The active and boot slots, established by a method qualified for the exact device
  and firmware; neither can be inferred from a backup's slot number.
- A demonstrated recovery method for the failure being considered. SteelSeries GG
  and factory reset may be useful, but neither has been shown here to restore an
  OpenGG backup or recover every failure. Reset can erase device settings.
- An explicitly authorized, hardware-qualified writer and recovery path, including
  complete read-back and a functional check. No such qualification exists today.

The existing recovery journal records diagnostics and snapshots, but does not
automatically discover unfinished sessions or resume recovery after restart.
Its file sync calls and tests do not prove durability against power loss. A failed
snapshot can leave partial files; do not treat those files as a verified backup.

If a future operation fails after a write may have started, treat the device state
as unknown. Do not automatically retry, deploy, reset or overwrite the journal;
preserve the logs and backup and assess recovery separately.

## In the desktop app

The desktop app does not make or restore backups; use the commands above. Its Keybind page reads every config
twice before it shows it, and writes the changes listed in [Desktop app](desktop-app.md#keybind-page).

## Related

- [File formats](../reference/file-formats.md) — decode report and manifest fields.
- [Protocol status](../reference/protocol-status.md) — command evidence per model.
- [Apex 7 capture](../../reconstructed/captures/apex-7.md),
  [Apex Pro TKL 2023 capture](../../reconstructed/captures/apex-pro-tkl-2023.md).
- [GG device specifications](../../reconstructed/specifications.md) — schema layouts.
