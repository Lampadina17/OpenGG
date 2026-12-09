# 🗺️ Roadmap

What is left to do, as of 2026-12-09. Read [workflow.md](workflow.md) and
[protocol status](../reference/protocol-status.md) before any protocol change.

The earlier backlog (P1–P10, with the dated hardware records up to 2026-12-07) is in the git history:
`git show c088dd3:docs/opengg/development/roadmap.md`. Hardware results that still matter are recorded in
[protocol status](../reference/protocol-status.md) and [supported devices](../reference/supported-devices.md).

## 🖥️ Desktop window

| Work | Notes |
|------|-------|
| **Mice page** | DPI and stages, polling rate, colour per zone, info; the Rival 600 save behind a confirmation dialog (in place of `--yes`) |
| **Headsets page** | Battery and status, sidetone, mic volume, auto-off |
| **Apex Pro TKL (2023) `0x1628` page** | Live actuation, device info, `rgb release`; untested settings behind a confirmation dialog |

All three need unsafe mode: none of these devices is on the whitelist.

## ⌨️ Apex Pro Gen 3 (2024) `0x1640`

| Work | Notes |
|------|-------|
| Rapid Trigger sensitivity | Shown, not written |
| Protection Mode, Rapid Tap | Not written |
| Layout query (`0xF4`) | Gets no answer on the test keyboard; the Keybind page draws ANSI |
| Brightness | OpenGG scales the frame; GG sends `0x24`. Works, kept |

## 🧪 Inherited devices

Every inherited keyboard sends the frames GG's specification gives it (2026-12-09). What is missing is hardware:
an owner of each model has to test it end to end, as the `0x1640` was, before it joins the whitelist
(`src/devices/whitelist.rs`). Start from the row of the model in
[supported devices](../reference/supported-devices.md).

| Open question | Where |
|---------------|-------|
| `0x61` or `0x21` over the cable on the Apex Pro TKL Wireless Gen 3 `0x1646` | A code note reported `0x61`; GG sends `0x21` |
| Apex 3 TKL `0x1622` RGB not applied | Issues #173, #257; the bytes match GG |
| Apex Pro `0x1610` RGB on Linux | Issue #283, reported before the output-path fix of 2026-12-08 |
| Does any `0x1628` setting survive a power cycle | Live actuation, OLED on-board image |

## 🔁 Upstream

Not ported yet from Ven0m0's repository: `4b4c9a9` (daemon animation merge base and FPS) and `8b3e572` (`0xF2` /
`0xF5` recognition). The `keymap` command and the Gen 3 profile write of the `0x1628` are upstream only.

## 🧹 Maintenance

| Work | Notes |
|------|-------|
| SteelSeries artwork | The two product pictures in `src-tauri/frontend/devices/` and the GameSense icons in `src/screen/icons.rs` come from SteelSeries; replace them with OpenGG's own |
| Rapid-trigger sensitivity bounds, second actuation shallower than the first, release mode 4, mouse battery reply | Minor input checks left open in the port |
| Flaky unsafe-mode test | The switch is process-wide and tests flip it |
