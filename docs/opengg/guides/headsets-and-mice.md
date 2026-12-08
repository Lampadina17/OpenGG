# Headsets and mice

> [!IMPORTANT]
> No headset and no mouse is on OpenGG's whitelist of devices tested end to end
> (`src/devices/whitelist.rs`), so every command below is **refused** today. The code and this page stay for
> whoever tests a model end to end and adds it to the whitelist.

Both command families are `[EXPERIMENTAL]` and **untested on hardware**. They exist
because the protocol is known, not because a device in this repository has confirmed it.
Do not assume a value was accepted because the command exited zero; check the device.

## Headsets

Only the **Arctis Nova 7 family** speaks the implemented protocol. Other Arctis headset
product IDs are detected and listed by `opengg devices`, but the headset commands refuse
to write to them.

```text
opengg headset status
opengg headset sidetone <0-100>
opengg headset auto-off <minutes>
opengg headset mic-volume <0-100>
```

| Command | Meaning |
|---------|---------|
| `status` | Battery, connection state, charging state and ChatMix. Missing values are reported as unknown/unsupported. |
| `sidetone` | 0–100, mapped onto the headset's four hardware steps. Values in between are rounded to the nearest step. |
| `auto-off` | Inactivity timeout in minutes; `0` disables it. |
| `mic-volume` | 0–100, mapped onto the headset's eight hardware steps. |

ChatMix is read-only in the CLI. Audio routing is either the optional `audio` feature
(PulseAudio/PipeWire) or SteelSeries Sonar through the `sonar` feature.

The family includes several SKUs and dongle/wired PIDs; their behaviour table is in the
code (`src/devices/headsets/nova7.rs`). A PID being listed does not mean its protocol
answers identically.

## Mice

The **Modern family**: Aerox 3/5/9, Prime Mini and Prime Wireless, Rival 3 Gen 2,
Rival 5. The table of per-model capabilities is in `src/devices/mice/modern.rs`.

```text
opengg mouse status
opengg mouse dpi <value>
opengg mouse poll-rate <125|250|500|1000>
opengg mouse color <name-or-hex>
```

| Command | Meaning |
|---------|---------|
| `status` | Battery level on a wireless model; "unknown or not a wireless model" otherwise. |
| `dpi` | DPI. Range and step are model-specific: for example 100–18000 in steps of 100. Out-of-range values are rejected by the model's table. |
| `poll-rate` | The mouse's **own** USB polling rate. This is not `opengg pollrate`, which changes the operating system's kernel parameter. |
| `color` | Sets every LED zone to one colour. |

Wireless mice appear twice: once as the wired PID and once as the 2.4 GHz receiver.
`opengg devices` shows both collections; the driver sets a dongle flag internally. If a
command behaves differently over the receiver, that is a protocol difference, not a
selection mistake.

Colour parsing is the same as for keyboards: `RRGGBB`, `#RRGGBB` or a colour name.

## DPI and polling-rate limits

- DPI tables are per model. A value that is valid on an Aerox 5 may be invalid on a
  Rival 3 Gen 2.
- `mouse poll-rate` accepts 125, 250, 500 or 1000 Hz.
- `opengg pollrate mouse <rate>` changes the **OS** setting and can accept up to 4000 Hz,
  but Linux cannot set above 1000 Hz through the kernel parameter and the command says
  so.

## Related

- [Supported devices](../reference/supported-devices.md) — PIDs and families.
- [Protocol status](../reference/protocol-status.md) — what is confirmed.
- [Command line](command-line.md) — full option lists.
