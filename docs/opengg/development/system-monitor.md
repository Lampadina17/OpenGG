# 📊 System monitor internals

How OpenGG reproduces GG's System Monitor on the OLED, and where its Windows figures come from. How GG itself does it
is in [GG's System Monitor](../../reconstructed/system-monitor.md); commands and settings are in the
[system monitor guide](../guides/system-monitor.md). Source code wins over this page.

## The screen cycle

`opengg daemon` reproduces GG's screener:

- the stats producer samples the machine and publishes GG's four events (`UPDATE-CPU-STATS`, `UPDATE-GPU-STATS`,
  `UPDATE-RAM-STATS`, `UPDATE-TEMP-STATS` of game `STATS`);
- the daemon's GameSense server draws every screen event it receives with GG's layout (icon slot of 32 pixels, text
  from column 34, Unifont 8 × 16, two lines on rows 2 and 21);
- the screen writer rewrites the picture of the statistic on the panel every `[stats] screen_interval_secs`
  (default 1 s) with the figures of the moment, and moves to the next statistic every `[stats] screen_switch_secs`
  (default 5 s), in GG's order CPU, GPU, RAM, TEMP. The switch is timed, so it does not depend on the refresh.

GG's own app refreshes a screen twice in its 5 seconds (`pollrate` 2); OpenGG refreshes it every second.

Three things were needed to make it look like GG, all found by looking at the panel:

1. The picture goes out as GG's `gamesense_oled_display`, a 643-byte feature report `00 61` + 640 bytes, not as
   `00 65`: on `0x65` the board draws its status bar over the first line of text. Confirmed on an Apex Pro 2024
   (`0x1640`), 2026-11-15.
2. Pictures travel to the writer over a channel of their own. The state lock belongs to the RGB animation loop, and
   waiting for it pushed the screen cycle past its period.
3. The writer cycles over the events the machine actually reports. A machine with no GPU source skips the GPU picture;
   one with no temperature sensor skips TEMP.

The live statistics never fall back to `0x65` or to a profile slot.

## Windows figures

GG's app reads everything through LibreHardwareMonitor 0.9.4, run elevated. OpenGG reads what the system and the display
driver already expose, and uses a driver only for the CPU temperature. Measured on the development machine on
2026-11-15 (Intel Core Ultra 7 258V, Radeon RX 6650 XT, Arc 140V iGPU) with read-only probes.

| Figure | Source | Cost |
|--------|--------|------|
| CPU load, per-core load, clock, brand, core count | system performance counters | none |
| RAM used / total | performance counters and the memory status | none |
| GPU list, load, memory used / total, clock | DXGI (`IDXGIAdapter3`, `IDXGIAdapter1`), the GPU Engine and GPU Adapter Memory counter sets | none, no driver |
| AMD GPU temperature | ADL (`atiadlxx.dll`), PMLOG snapshot (`src/stats/gpu/adl.rs`) | `LoadLibrary`, no administrator right, nothing written to the card |
| CPU temperature | the optional `tools/cpu-sensors` helper: LibreHardwareMonitor 0.9.6 with the PawnIO driver | elevation; see the [guide](../guides/system-monitor.md#windows-cpu-temperatures-and-pawnio) |
| Intel GPU temperature | not implemented | IGCL's `ctlTemperatureGet` needs a versioned `Size` that cannot be checked statically |

The AMD temperature is read only on a vendor match: ADL refuses Intel adapters (`ADL_ERR_NOT_SUPPORTED`, `-8`), and
calling it on another vendor's adapter would be a guess.

### ADL and PMLOG

`ADL2_New_QueryPMLogData_Get` fills one snapshot of every sensor of one adapter. Measured layout, which matches
LibreHardwareMonitor's `ADLPMLogDataOutput`:

```c
struct { int size; struct { int supported; int value; } sensors[256]; }  /* 2052 bytes */
```

The driver ignores the `size` passed in and writes its own (2052). Sensor ids, from ADL's enumeration:

| id | Sensor | Use |
|----|--------|-----|
| 1 | `ADL_PMLOG_CLK_GFXCLK` | cross-check |
| 2 | `ADL_PMLOG_CLK_MEMCLK` | cross-check |
| 8 | `ADL_PMLOG_TEMPERATURE_EDGE` | the reading |
| 27 | `ADL_PMLOG_TEMPERATURE_HOTSPOT` | cross-check |
| 28 | `ADL_PMLOG_TEMPERATURE_GFX` | fallback when there is no edge sensor |

On the RX 6650 XT sensor 8 read 42–47 °C, sensor 27 read 50–55 °C and sensor 2 about 2178 MHz: whole degrees, not
millidegrees. A value outside 0–150 °C is never reported.

Two traps, both measured:

- **The Overdrive calls are dead.** `ADL_Overdrive5_Temperature_Get` answers `-1` and
  `ADL_Overdrive6_Temperature_Get` `-8` on every adapter of this card. Only PMLOG answers.
- **ADL lists a physical GPU once per display output** (six times for the RX 6650 XT, all with the same values). The
  sampler requires exactly one AMD adapter in DXGI and ADL aliases that agree within 2 °C; otherwise more than one
  GPU answered and nothing is shown.

`ADL_Adapter_AdapterInfo_Get` is not bound: it needs a 1572-byte stride and reports vendor ids in decimal, which would
make the ADL-to-DXGI mapping more fragile than the alias rule.

### Missing readings

A missing sensor keeps its name and says `N/A` (`CPU: N/A`, `GPU: N/A`). The panel never shows a number that was not
measured and does not hide the line: a blank line would look like a rendering fault. GG's app prints `Unknown` in the
same place.

The telemetry path is read-only: it never starts PMLOG logging, never uses Overdrive and never writes a profile.
