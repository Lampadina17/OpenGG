# 🎧 Headsets and mice

> [!IMPORTANT]
> No headset and no mouse is on OpenGG's whitelist of devices tested end to end
> (`src/devices/whitelist.rs`), so every command below is **refused** unless unsafe mode is on (`unsafe_mode` in
> `config.toml` or the sidebar switch). The code and this page stay for whoever tests a model end to end and adds
> it to the whitelist.

Both command families are `[EXPERIMENTAL]` and **untested on hardware here**. Upstream tested a Nova 7 Gen 2
(`0x227E`), a wired Rival 3 Gen 2 (`0x1870`) and a Rival 600 (`0x1724`); no device in this repository has.
Do not assume a value was accepted because the command exited zero; check the device.

## Headsets

The headsets of the **Nova table** speak the implemented protocol: Arctis Nova 4, Nova 5 / Nova 3 Wireless,
Nova 7 (and Gen 2), Nova Pro and Arctis 7+. Other Arctis headset product IDs are detected and listed by
`opengg devices`, but the headset commands refuse to write to them.

```text
opengg headset status
opengg headset sidetone <0-100>
opengg headset auto-off <minutes>
opengg headset mic-volume <0-100>
```

| Command | Meaning |
|---------|---------|
| `status` | Battery, connection state, charging state and ChatMix. Missing values are reported as unknown/unsupported. |
| `sidetone` | 0–100, mapped onto the model's own steps (4 on a Nova 7, 11 on a Nova 5). Values in between are rounded to the nearest step. |
| `auto-off` | Inactivity timeout in minutes; `0` disables it. |
| `mic-volume` | 0–100, mapped onto the model's own steps (8 on a Nova 7, 16 on a Nova 5, 10 on a Nova Pro, 7 on an Arctis 7+). |

ChatMix is read-only in the CLI. Audio routing is either the optional `audio` feature
(PulseAudio/PipeWire) or SteelSeries Sonar through the `sonar` feature.

The family includes several SKUs and dongle/wired PIDs; their behaviour table is in the
code (`src/devices/headsets/nova7.rs`). A PID being listed does not mean its protocol
answers identically.

## Mice

The **Modern family**: Aerox 3/5/9, Prime Mini and Prime Wireless, Rival 3 Gen 2,
Rival 5. The table of per-model capabilities is in `src/devices/mice/modern.rs`. The **Rival 600** (`0x1724`,
`0x172E`) has its own protocol, from rivalcfg, in `src/devices/mice/rival600.rs`.

```text
opengg mouse status
opengg mouse dpi <dpi>... [--active <n>] [--preset <n>] [--yes]
opengg mouse poll-rate <125|250|500|1000>
opengg mouse color <name-or-hex> [--zone <n>]
opengg mouse info [--poll-rate]
opengg mouse save --yes
```

| Command | Meaning |
|---------|---------|
| `status` | Battery level on a wireless model; "unknown or not a wireless model" otherwise. |
| `dpi` | DPI. Range and step are model-specific: for example 100–18000 in steps of 100. Out-of-range values are rejected by the model's table. |
| `poll-rate` | The mouse's **own** USB polling rate. This is not `opengg pollrate`, which changes the operating system's kernel parameter. |
| `color` | Sets every LED zone, or the one `--zone` names, to one colour. |
| `info` | Model, USB id and firmware; `--poll-rate` reads the polling rate back. Wired Modern models without a wireless mode only. |
| `save` | Rival 600 only: writes the running settings to the mouse's memory, so they survive unplugging. **Persistent**; needs `--yes`. |

Several DPI values set the DPI button's stages (Rival 3 Gen 2 only, `--active` picks the stage in use). That mouse
keeps a DPI change after unplugging with no save, so `mouse dpi` needs `--yes` there. On the Rival 600 one value sets
preset 1, or the preset `--preset` names; nothing stays after a replug without `mouse save`.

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
