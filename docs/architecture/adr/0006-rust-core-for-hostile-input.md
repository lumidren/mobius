# ADR 0006: A Rust core for the paths that read hostile input

**Status:** accepted (upgrade in progress; the Python paths remain the reference)

## Context
Two parts of Mobius read text an attacker controls, at volume: the five log parsers that every event passes through (`blue/normalize.py`), and the lab perimeter's WAF signatures and virtual patches (`lab/base.py`). Both run on Python's `re`, a backtracking engine, where a crafted pattern and input can take exponential time (ReDoS). A virtual patch is written quickly during an incident, which is exactly when nobody reviews it for ReDoS.

## Decision
Move those paths into `core/`, a Rust crate with no dependencies and `#![forbid(unsafe_code)]`, and keep the Python code as the reference and fallback.

- **Its own regex engine** with Python `re` syntax and semantics: a memoised backtracker (each instruction and position visited at most once) with a Pike VM for very long inputs. Both are linear in the input, whatever the pattern.
- **A separate process** that speaks a framed protocol over stdin/stdout. No FFI, so no `unsafe`, and a fault in the core cannot corrupt the platform: the bridge (`mobius/core/native.py`) marks the core broken and Python carries on.
- **Three answers only:** a result identical to Python's, "Python would also return None", or **defer** (outside the proven scope: non-ASCII text, a value Python would raise on, an unusual date format). Defer runs the Python code, so switching the core on can change speed and hardening, never results.

## How "identical" is proven
- `tools/core_diff.py` runs every simulator and perimeter log line plus hundreds of thousands of mutants through both, and fails on any difference (CI: 0 mismatches required).
- The detection model is trained with the core on and off: the dataset hash and every metric are identical (F1 0.9785, precision 0.9956, recall 0.962, AUC 0.9925).
- The 147 platform tests run with the core switched on.
- `core/tests/fuzz.rs` checks that the two regex engines agree on every match and capture group, and that no parser or protocol input can make the core panic.

## Consequences
- A second language and a build step for the fast path. Without a Rust toolchain nothing changes: Mobius runs on Python alone (`MOBIUS_NATIVE=0`, the default until the upgrade completes).
- Scope is deliberately narrow: what the core cannot prove identical, it defers.
- The machine-learning model stays in Python, where it is short, readable and exact.
