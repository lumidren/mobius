"""Benchmark: Python parsers vs the Rust core on the same lines.

    py -3.12 tools/core_bench.py [--lines 200000]

Reports lines per second for: the Python parsers, the Rust core end to end
(including the pipe and json.loads on the Python side), and the Rust core's
own parse rate (measured inside the core).
"""
from __future__ import annotations

import argparse
import os
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(ROOT / "tools"))
os.environ.setdefault("MOBIUS_NATIVE", "1")

import core_diff  # noqa: E402
from mobius.blue import normalize  # noqa: E402
from mobius.core import native  # noqa: E402


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--lines", type=int, default=200_000)
    args = ap.parse_args()
    base = [(s, r.rstrip("\r\n")) for s, r in core_diff.corpus(6)]
    items = (base * (args.lines // len(base) + 1))[:args.lines]
    core = native.core()

    t = time.perf_counter()
    for s, r in items:
        normalize.PARSERS[s](r)
    py_s = time.perf_counter() - t

    t = time.perf_counter()
    for start in range(0, len(items), 5000):
        core.parse_many(items[start:start + 5000])
    rs_s = time.perf_counter() - t

    repeat = max(1, args.lines // len(base))
    fields = [str(repeat).encode()] + [x.encode() for pair in base for x in pair]
    status, body = core.call(b"B", fields)
    inner = float(body.decode()) if status == native.ST_OK else None

    n = len(items)
    print(f"lines                    {n}")
    print(f"Python parsers           {n / py_s:>12,.0f} lines/s")
    print(f"Rust core, end to end    {n / rs_s:>12,.0f} lines/s   ({py_s / rs_s:.2f}x)")
    if inner:
        print(f"Rust core, inside core   {inner:>12,.0f} lines/s   ({inner / (n / py_s):.2f}x)")


if __name__ == "__main__":
    main()
