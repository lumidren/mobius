"""Render SVGs (or an HTML sheet) to PNG with the Edge or Chrome already installed.

    py tools/brand/render.py sheet.html out.png WIDTH HEIGHT
"""
import subprocess
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from mobius.lab.browser import find_browser  # noqa: E402


def shot(page: Path, png: Path, w: int, h: int) -> None:
    with tempfile.TemporaryDirectory() as prof:
        subprocess.run([find_browser(), "--headless", "--disable-gpu", f"--user-data-dir={prof}", "--hide-scrollbars",
                        "--default-background-color=00000000", f"--window-size={w},{h}", f"--screenshot={png.resolve()}",
                        page.resolve().as_uri()], capture_output=True, timeout=120)


if __name__ == "__main__":
    shot(Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]))
    print("wrote", sys.argv[2])
