# ADR 0006: A Rust core for the paths that read hostile input

**Status:** accepted. The Python paths remain the reference and the fallback.

## Context
Several parts of Mobius read input an attacker controls: every HTTP request to the console port, the five log parsers that every event passes through (`blue/normalize.py`), the correlation rules over those events (`blue/rules.py`), the lab perimeter's WAF signatures and virtual patches (`lab/base.py`), and the PDF reader for uploaded regulations (`grc/pdftext.py`, whose `zlib` call had no size limit). The text paths run on Python's `re`, a backtracking engine, where a crafted pattern and input can take exponential time (ReDoS). A virtual patch is written quickly during an incident, which is exactly when nobody reviews it for ReDoS.

## Decision
Move those paths into `core/`, a Rust crate with no dependencies and `#![forbid(unsafe_code)]`, and keep the Python code as the reference and fallback.

- **An HTTP gateway** takes the console port and moves the Python API behind it on a private loopback port. It refuses what HTTP servers disagree on (the raw material of request smuggling) and bounds headers, bodies, connections and idle time.
- **The PDF reader** caps decompression at 64 MiB per stream and 256 MiB per file. The Python reader got the same caps, so both refuse a zip bomb with the same message.

- **Its own regex engine** with Python `re` syntax and semantics: a memoised backtracker (each instruction and position visited at most once) with a Pike VM for very long inputs. Both are linear in the input, whatever the pattern.
- **A separate process** that speaks a framed protocol over stdin/stdout. No FFI, so no `unsafe`, and a fault in the core cannot corrupt the platform: the bridge (`mobius/core/native.py`) marks the core broken and Python carries on.
- **Three answers only:** a result identical to Python's, "Python would also return None", or **defer** (outside the proven scope: non-ASCII text, a value Python would raise on, an unusual date format). Defer runs the Python code, so switching the core on can change speed and hardening, never results.

## How "identical" is proven
- `tools/core_diff.py` runs every simulator and perimeter log line plus hundreds of thousands of mutants, and real and mutated rule windows, through both, and fails on any difference (CI: 0 mismatches required). `tools/core_pdf_diff.py` does the same for PDFs.
- The detection model is trained with the core on and off: the dataset hash and every metric are identical (F1 0.9785, precision 0.9956, recall 0.962, AUC 0.9925).
- The 147 platform tests run with the core switched on.
- `core/tests/fuzz.rs` checks that the two regex engines agree on every match and capture group, and that no parser or protocol input can make the core panic.

## What stays in Python, on purpose
Red's campaigns, the GRC engine, Purple's loop and the detection model are orchestration and arithmetic over data the core has already parsed. They do not read raw hostile input, and the model must stay short and exact for its explanations. Porting them would add risk without removing any attack surface, so they stay in Python. The Python versions of the ported paths are not deleted either: they are the reference the differential tests compare against, and the fallback for every deferred input.

## Consequences
- A second language and a build step for the fast path. Without a Rust toolchain nothing changes: Mobius runs on Python alone. With the core built, it is used automatically (`MOBIUS_NATIVE=auto`, the default).
- Scope is deliberately narrow: what the core cannot prove identical, it defers.
- The machine-learning model stays in Python, where it is short, readable and exact.
