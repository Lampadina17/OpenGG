# GG capture analysis

`gg_capture.py` reads a USBPcap capture of SteelSeries GG writing to an Apex Pro 2024 (1038:1640) and names
every profile byte GG changed, with GG's own schema F layout. It is how the Key bindings write was verified
(`rshift-prntscr.pcapng`: one entry, `51 e5 00 00 00 -> 51 46 00 00 00`, plus the CRC), and how the other
Keybind tabs get verified before OpenGG writes them.

```
python -I tools/gg-capture/gg_capture.py CAPTURE.pcapng [--backup SLOTn.bin] [--all-frames]
```

Needs Wireshark (tshark) and USBPcap. Nothing here talks to a keyboard.

## Making a capture

One change per capture, made and then undone, so the capture holds two profile writes whose difference is
exactly that change.

1. Quit OpenGG (tray included): it would talk to the keyboard during the capture.
2. Open GG on the config you will change. GG rewrites that config, as it always does.
3. In Wireshark, start capturing on the USBPcap interface of the keyboard's hub (the analyses so far had it on
   bus 2: `USBPcap2`).
4. Wait 3 s. Make **one** change in GG. Wait 10 s.
5. Undo it in GG. Wait 10 s.
6. Stop and save the capture as `Desktop\REA\<name>.pcapng`. Write down exactly what was changed.

## Captures that unlock the read-only tabs

| File | Change in GG (then undo) | Unlocks |
|---|---|---|
| ~~`meta-j.pcapng`~~ | done: `metabindingset` / `metabindingreset` (META + RShift → Play/Pause) | Meta bindings: written since 2026-12-07 |
| ~~`actuation-a.pcapng`~~ | done: `A.pcapng`, `attuazione.pcapng`, `ognistep.pcapng` | Actuation point: written since 2026-12-07 (LWin excluded: GG never stores it) |
| ~~`rapid-trigger-a.pcapng`~~ | done: `RT.pcapng` (off and on for every key: 61 keys, LWin included) | Rapid Trigger on/off: written since 2026-12-08 |
| `rt-sensitivity-a.pcapng` | Rapid Trigger sensitivity of A → 1.0 mm | Rapid Trigger sensitivity |
| `protection-s.pcapng` | Protection Mode on for S | Protection Mode (does GG rewrite duration and sensitivity?) |
| `rapid-tap.pcapng` | Rapid Tap on, then pair A+D → Neutral with "report both keys" | Rapid Tap |
| ~~`dual-binding-a.pcapng`~~ | done: `C.pcapng` (RShift → Mute at 4.0 mm), `D.pcapng` (removed), `E.pcapng` (point → 2.0 mm) | Dual binding to a media key, with its second point: written since 2026-12-07. `0.pcapng` / `1.pcapng`: the second point stands on its own (every key at 4.0 mm: 61 keys, LWin included) |
| `dual-key.pcapng` | Dual binding: RShift, second action B (a keyboard key) | Dual binding to a keyboard key |
| `keybind-media.pcapng` | Key bindings: J → Volume up | Non-key targets in Key bindings |
