"""Regenerate OpenGG's icons from src-tauri/icons/opengg.svg.

Run from the repository root:  python tools/icons/make_icons.py
Needs the Tauri CLI (`cargo install tauri-cli`), which renders the SVG.

Writes:
  src-tauri/icons/black/  32x32, 128x128, 256x256, 512x512 PNG and icon.ico  (tray and window on a light taskbar)
  src-tauri/icons/white/  the same set                                         (bundle, executable, installer; tray
                                                                               and window on a dark taskbar)
  src-tauri/frontend/opengg-mark.svg                                          (title-bar mark, used as a mask)
"""

import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ICONS = ROOT / "src-tauri" / "icons"
SOURCE = ICONS / "opengg.svg"
MARGIN = 0.047  # transparent border on each side of the square icons

# Tauri's file name -> ours.
BLACK = {"32x32.png": "32x32.png", "128x128.png": "128x128.png", "128x128@2x.png": "256x256.png",
         "icon.png": "512x512.png", "icon.ico": "icon.ico"}
WHITE = BLACK


def square(svg: str) -> str:
    """Centre the artwork in a square viewBox with a margin."""
    match = re.search(r'viewBox="([^"]+)"', svg)
    x, y, w, h = (float(v) for v in match.group(1).split())
    side = max(w, h) / (1 - 2 * MARGIN)
    box = f'viewBox="{x + (w - side) / 2:.2f} {y + (h - side) / 2:.2f} {side:.2f} {side:.2f}"'
    return svg[: match.start()] + box + svg[match.end():]


def render(svg: str, files: dict, target: Path, work: Path) -> None:
    source = work / "source.svg"
    source.write_text(svg, encoding="utf-8")
    out = work / "out"
    done = subprocess.run(["cargo", "tauri", "icon", str(source), "-o", str(out)], cwd=ROOT,
                          capture_output=True, text=True)
    if done.returncode != 0:
        sys.exit(f"cargo tauri icon failed:\n{done.stderr}")
    if target.exists():
        shutil.rmtree(target)
    target.mkdir(parents=True)
    for theirs, ours in files.items():
        shutil.copyfile(out / theirs, target / ours)


def main() -> int:
    svg = SOURCE.read_text(encoding="utf-8")
    sq = square(svg)
    white = sq.replace("<svg ", '<svg fill="#ffffff" ', 1)
    with tempfile.TemporaryDirectory() as tmp:
        (Path(tmp) / "b").mkdir()
        (Path(tmp) / "w").mkdir()
        render(sq, BLACK, ICONS / "black", Path(tmp) / "b")
        render(white, WHITE, ICONS / "white", Path(tmp) / "w")
    shutil.copyfile(SOURCE, ROOT / "src-tauri" / "frontend" / "opengg-mark.svg")
    print("icons written to", ICONS)
    return 0


if __name__ == "__main__":
    sys.exit(main())
