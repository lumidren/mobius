"""Build the designed one-off pages in docs/source/design into PDFs.

    py tools/build_design.py            build all of them
    py tools/build_design.py slides     build only the ones whose source name contains "slides"
"""
from __future__ import annotations

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
from html2pdf import html_to_pdf  # noqa: E402

DESIGN = ROOT / "docs" / "source" / "design"
PAGES = {
    "simple-explainer.html": "docs/study/1-Simple-Explainer.pdf",
    "defence-slides.html": "docs/study/2-Defence-Slides.pdf",
    "hand-in-checklist.html": "docs/study/6-Hand-In-Checklist.pdf",
    "video-scripts.html": "docs/study/7-Video-Recording-Scripts.pdf",
    "code-exam-guide.html": "docs/study/8-Code-Exam-Guide.pdf",
    "part1-running-order.html": "docs/study/9-Part1-Running-Order.pdf",
    "business-canvas.html": "docs/submission/Team_Mobius_Business_Model_Canvas.pdf",
    "submission-index.html": "docs/submission/Team_Mobius_Submission_Index.pdf",
}


def main(only: str = "") -> bool:
    results = []
    for source, target in PAGES.items():
        if only not in source:
            continue
        ok = any(html_to_pdf(DESIGN / source, ROOT / target) for _ in range(3))   # Edge sometimes stalls; retry
        print(("  wrote " if ok else "  FAILED ") + target)
        results.append(ok)
    return bool(results) and all(results)


if __name__ == "__main__":
    sys.exit(0 if main(sys.argv[1] if len(sys.argv) > 1 else "") else 1)
