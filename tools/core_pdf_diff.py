"""Differential test of the PDF reader: the Rust core against pdftext.py.

    py -3.12 tools/core_pdf_diff.py DIR [DIR ...] [--limit 200] [--mutants 10]

Every PDF under the given folders (and a set of generated hostile files: a
zip bomb, truncated and corrupted streams, deep page trees) is read by both
readers. The Rust answer must be DEFER or exactly Python's answer: the same
page texts, or the same PDFError message. Exit status 1 on any mismatch.
"""
from __future__ import annotations

import argparse
import os
import random
import sys
import time
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
os.environ.setdefault("MOBIUS_NATIVE", "1")

from mobius.core import native  # noqa: E402
from mobius.grc import pdftext  # noqa: E402


def python_answer(data: bytes):
    try:
        return pdftext.extract_pages_python(data)
    except pdftext.PDFError as e:
        return str(e)
    except Exception as e:  # noqa: BLE001 - Rust must defer where Python crashes
        return ("raise", type(e).__name__)


def obj(n: int, body: bytes) -> bytes:
    return b"%d 0 obj\n" % n + body + b"\nendobj\n"


def flate_obj(n: int, payload: bytes, extra: bytes = b"") -> bytes:
    z = zlib.compress(payload)
    return obj(n, b"<</Length %d/Filter/FlateDecode%s>>stream\n" % (len(z), extra) + z + b"\nendstream")


def generated() -> list[tuple[str, bytes]]:
    base = (obj(1, b"<</Type/Catalog/Pages 2 0 R>>") + obj(2, b"<</Type/Pages/Kids[3 0 R]>>")
            + obj(3, b"<</Type/Page/Parent 2 0 R/Resources<</Font<</F1 5 0 R>>>>/Contents 4 0 R>>"))
    content = b"BT /F1 12 Tf 72 700 Td (Hello \\(world\\) \\101\\102) Tj 0 -14 Td [(Kern)-250(ed)] TJ T* <48656c6c6f> Tj ET"
    cmap = (b"/CIDInit /ProcSet findresource begin 1 begincmap begincodespacerange <00> <FF> endcodespacerange "
            b"2 beginbfchar <48> <0048> <65> <0065> endbfchar 1 beginbfrange <6c> <6f> <006c> endbfrange endcmap")
    font = obj(5, b"<</Type/Font/Subtype/Type1/ToUnicode 6 0 R>>")
    good = b"%PDF-1.7\n" + base + flate_obj(4, content) + font + flate_obj(6, cmap)
    out = [("generated-good", good), ("generated-no-cmap", b"%PDF-1.4\n" + base + flate_obj(4, content))]
    bomb = zlib.compress(b"\0" * (80 * 1024 * 1024), 9)
    out.append(("zip-bomb", b"%PDF-1.4\n" + base + obj(4, b"<</Filter/FlateDecode>>stream\n" + bomb + b"\nendstream")))
    out.append(("truncated-stream", good[: len(good) // 2]))
    deep = b"%PDF-1.4\n" + obj(1, b"<</Type/Catalog/Pages 10 0 R>>")
    for i in range(10, 1210):
        deep += obj(i, b"<</Type/Pages/Kids[%d 0 R]>>" % (i + 1))
    out.append(("deep-tree", deep))
    out.append(("not-a-pdf", b"hello"))
    out.append(("no-objects", b"%PDF-1.4\nnothing here"))
    out.append(("objstm", b"%PDF-1.5\n" + obj(1, b"<</Type/Catalog/Pages 2 0 R>>")
                + flate_obj(7, b"2 0 3 40 <</Type/Pages/Kids[3 0 R]>>    <</Type/Page/Contents 4 0 R>>", b"/Type/ObjStm/N 2/First 9")
                + flate_obj(4, b"BT 1 0 0 1 10 10 Tm (inside an object stream) Tj ET")))
    return out


def mutate(rng: random.Random, data: bytes) -> bytes:
    b = bytearray(data)
    for _ in range(rng.randint(1, 8)):
        if not b:
            break
        roll, pos = rng.random(), rng.randrange(len(b))
        if roll < 0.4:
            b[pos] = rng.randrange(256)
        elif roll < 0.6:
            del b[pos:pos + rng.randint(1, 64)]
        elif roll < 0.8:
            b[pos:pos] = rng.choice([b"endobj", b" 0 R", b"stream\n", b"(", b")", b"<<", b">>", b"/Type/Page", b"\\", b"9" * 20])
        else:
            del b[pos:]
    return bytes(b)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("dirs", nargs="*")
    ap.add_argument("--limit", type=int, default=200)
    ap.add_argument("--mutants", type=int, default=4)
    ap.add_argument("--seed", type=int, default=419)
    args = ap.parse_args()
    core = native.core()
    if core is None:
        sys.exit("the Rust core is not available")
    files = []
    for d in args.dirs:
        for p in sorted(Path(d).rglob("*.pdf")):
            if ".git" not in p.parts and p.stat().st_size < 6 * 1024 * 1024:
                files.append(p)
    rng = random.Random(args.seed)
    rng.shuffle(files)
    cases = generated() + [(str(p), p.read_bytes()) for p in files[: args.limit]]
    report = {"files": 0, "deferred": 0, "pages": 0, "refused": 0, "mismatches": []}
    t_py = t_rs = 0.0
    for name, data in cases:
        for n in range(args.mutants + 1):
            blob = data if n == 0 else mutate(rng, data)
            t = time.perf_counter()
            rs = core.pdf_pages(blob)
            t_rs += time.perf_counter() - t
            report["files"] += 1
            if rs is native.DEFER:
                report["deferred"] += 1
                continue
            t = time.perf_counter()
            py = python_answer(blob)
            t_py += time.perf_counter() - t
            if isinstance(rs, list):
                report["pages"] += len(rs)
            else:
                report["refused"] += 1
            if py != rs:
                report["mismatches"].append((name, n, repr(py)[:300], repr(rs)[:300]))
    print(f"documents   {report['files']} ({len(cases)} originals)  deferred {report['deferred']}  refused {report['refused']}")
    print(f"pages       {report['pages']}   time: Python {t_py:.1f} s, Rust {t_rs:.1f} s")
    print(f"mismatches  {len(report['mismatches'])}")
    for m in report["mismatches"][:6]:
        print("  MISMATCH", m)
    sys.exit(1 if report["mismatches"] else 0)


if __name__ == "__main__":
    main()
