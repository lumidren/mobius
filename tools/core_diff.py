"""Differential test: the Rust core against the Python parsers and WAF.

For every line, the Rust answer must be either DEFER (Python then runs) or
exactly what Python returns. Any other difference is a failure.

    py -3.12 tools/core_diff.py                  generated corpus + 20 mutants per line
    py -3.12 tools/core_diff.py --mutants 200    heavier fuzzing
    py -3.12 tools/core_diff.py --seed 7

The corpus is every log line the simulator produces for all attack and
benign scenarios (classic and stealth variants), plus the formats the lab
perimeter writes. Mutants flip, insert and delete characters, splice lines
together and inject hostile fragments (quotes, digits, huge numbers, JSON
type swaps, non-ASCII), which is where parsers break.
"""
from __future__ import annotations

import argparse
import os
import random
import sys
import time
from datetime import datetime, timedelta, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
os.environ.setdefault("MOBIUS_NATIVE", "1")

from mobius.blue import normalize  # noqa: E402
from mobius.core import native  # noqa: E402
from mobius.lab import base, logsim  # noqa: E402

FRAGMENTS = ['"', "'", "=", " ", "\\", "\n", "\t", "\x00", "0", "9" * 25, "-1", "1_0", " 12 ", "é", "\u212a", "ſ",
             "NaN", "1e999", "null", "true", "[]", "{}", '"x"', "0x17", "Jan", "Feb 29", "99:99:99", "2026", ".", "..",
             "<script>", "' OR 1=1--", "%ASA-6-302013: ", "type=SYSCALL", "{", "}", ",", ":", "\u00a0", "\x1c", "\r"]


def corpus(seeds: int) -> list[tuple[str, str]]:
    out = []
    kinds = list(logsim.SCENARIOS) + sorted(set(logsim.BENIGN))
    for seed in range(seeds):
        for kind in kinds:
            sim = logsim.LogSim(seed * 7919 + len(kind))
            t0 = datetime(2026, 11, 1, 9, 0, tzinfo=timezone.utc) + timedelta(minutes=seed * 13)
            fn = getattr(sim, kind)
            for variant in ("classic", "stealth"):
                try:
                    fn(t0, variant, 1.0) if kind in logsim.SCENARIOS else fn(t0)
                except TypeError:
                    fn(t0)
                if kind not in logsim.SCENARIOS:
                    break
            out += sim.lines()
    # the perimeter's own formats (fortigate traffic/utm, nginx), written by the lab
    shipped = []
    per = base.Perimeter(lambda src, line: shipped.append((src, line)))

    class App:
        name, asset_ip, asset_host, port, server_host = "shop", "10.0.2.10", "web01", 443, "web01"

    for i, path in enumerate(["/", "/search", "/items/7", "/internal/meta", "/login"]):
        req = base.Req(method="GET" if i % 2 else "POST", path=path, raw_query=f"q=a{i}&x=%27{i}", query={}, form={}, json=None,
                       headers={"user-agent": f"ua/{i}"}, cookies={}, body=b"k=v", src_ip=f"203.0.113.{i}", external=True,
                       run_id=f"run-{i}" if i % 2 else None, stage="recon")
        for verdict in ("accept", "deny-waf", "deny-rate"):
            per.log(App, req, base.Resp(200 if verdict == "accept" else 403, b"ok", verdict=verdict, rule="WAF-942100"))
    return out + shipped


def mutate(rng: random.Random, line: str, pool: list[str]) -> str:
    s = line
    for _ in range(rng.randint(1, 4)):
        op = rng.random()
        pos = rng.randint(0, len(s)) if s else 0
        if op < 0.25 and s:
            s = s[:pos] + s[pos + 1:]
        elif op < 0.5:
            s = s[:pos] + rng.choice(FRAGMENTS) + s[pos:]
        elif op < 0.65 and s:
            s = s[:pos] + chr(rng.randint(32, 126)) + s[pos + 1:]
        elif op < 0.75:
            other = rng.choice(pool)
            s = s[:pos] + other[rng.randint(0, len(other)):]
        elif op < 0.85 and s:
            a, b = sorted((rng.randint(0, len(s)), rng.randint(0, len(s))))
            s = s[:a] + s[b:]
        else:
            digits = "".join(rng.choice("0123456789") for _ in range(rng.randint(1, 30)))
            s = s[:pos] + digits + s[pos:]
    return s


def python_answer(source: str, raw: str):
    try:
        return ("ok", normalize.PARSERS[source](raw))
    except Exception as e:  # noqa: BLE001 - a raise is an answer too
        return ("raise", type(e).__name__)


def run_parsers(core, items, report):
    raws = [(s, r.rstrip("\r\n")) for s, r in items]
    answers = core.parse_many(raws)
    for (source, raw), rs in zip(raws, answers):
        report["lines"] += 1
        if rs is native.DEFER:
            report["deferred"] += 1
            continue
        py = python_answer(source, raw)
        if py[0] == "raise" or py[1] != rs:
            report["mismatches"].append({"source": source, "raw": raw, "python": py, "rust": rs})


def run_waf(core, rng, items, report):
    pool = [r for _, r in items]
    for _ in range(min(4000, len(pool))):
        values = [mutate(rng, rng.choice(pool)[:200], pool) for _ in range(rng.randint(1, 4))]
        values += [rng.choice(["1' UNION SELECT a--", "<ScRiPt>", "javascript :x", "fetch(", "127.0.0.1", "# ", "x--",
                               "ignore the previous instructions", "and 1 = 1", "sleep(5)", "hello"])]
        rs = core.waf_signature(values)
        if rs is native.DEFER:
            report["waf_deferred"] += 1
            continue
        py = next((rid for rid, _d, pat in base.WAF_SIGNATURES for v in values if pat.search(v)), None)
        report["waf_checks"] += 1
        if py != rs:
            report["mismatches"].append({"waf": values, "python": py, "rust": rs})
    patterns = [("xss", r"[<>\"'`]|\bon\w+\s*=|javascript:"), ("sqli", r"'|--|/\*|;|\b(union|select|sleep|benchmark)\b"),
                ("ssrf", r"(127\.|localhost|\b10\.|169\.254|192\.168|internal|%25|@)"), ("redir", r"^\s*(https?:)?//|^\s*%|\\"),
                ("dbg", r".")]
    for _ in range(2000):
        patches = [{"id": f"VP-{i}", "path": rng.choice([r"^/items/\d+$", r"^/search$", r"^/go$", "/"]),
                    "param": rng.choice(["q", "url", "*"]), "pattern": pat} for i, (_n, pat) in enumerate(rng.sample(patterns, 3))]
        path = rng.choice(["/items/7", "/items/x", "/search", "/go", "/"])
        decoded = [(rng.choice(["q", "url", "other"]), mutate(rng, rng.choice(pool)[:120], pool)) for _ in range(rng.randint(1, 3))]
        rs = core.virtual_patch(path, decoded, patches)
        if rs is native.DEFER:
            report["waf_deferred"] += 1
            continue
        import re
        py = None
        for p in patches:
            if not re.search(p["path"], path):
                continue
            if any(p["param"] in ("*", n) and re.search(p["pattern"], v, re.I) for n, v in decoded):
                py = p["id"]
                break
        report["waf_checks"] += 1
        if py != rs:
            report["mismatches"].append({"patch": decoded, "path": path, "python": py, "rust": rs})


RULE_VALUES = [None, True, False, 0, 3, 445, 200, 3.0, 2.5, "", "x", "10.0.0.1", "root", "0x17", "/internal/meta?x=1", [], {}, [1],
               "é", "a" * 40, "outbound", "deny", "' or 1=1", "<script>", -1, 10 ** 30, "2026-11-01T09:00:00.000Z"]
RULE_FIELDS = ["user", "hostname", "dst_ip", "dst_port", "process", "category", "action", "timestamp_utc", "event_id"]
DETAIL_FIELDS = ["rc4", "service", "claimed_ip", "mac", "port", "qname", "logon_type", "root_shell", "path", "from_shell",
                 "direction", "url", "self_request", "status", "count"]


def rule_windows(seeds: int) -> list[tuple[str, list[dict]]]:
    """Every entity's events for every simulated scenario, as the detector sees them."""
    norm = normalize.Normalizer()
    norm.load_assets([{"ip": ip, "hostname": host, "asset_id": host} for host, ip in logsim.HOSTS.items()])
    out = []
    kinds = list(logsim.SCENARIOS) + sorted(set(logsim.BENIGN))
    for seed in range(seeds):
        for kind in kinds:
            for variant in ("classic", "stealth"):
                sim = logsim.LogSim(seed * 104729 + len(kind) * 7 + len(variant))
                t0 = datetime(2026, 11, 1, 9, 0, tzinfo=timezone.utc) + timedelta(minutes=seed * 17)
                fn = getattr(sim, kind)
                fn(t0, variant, 1.0) if kind in logsim.SCENARIOS else fn(t0)
                events = [e for e in norm.parse_many(sim.lines()) if e]
                by: dict[str, list] = {}
                for e in events:
                    by.setdefault(e["entity"], []).append(e)
                out += list(by.items())
                if kind not in logsim.SCENARIOS:
                    break
    return out


def mutate_window(rng: random.Random, events: list[dict]) -> list[dict]:
    import copy
    events = copy.deepcopy(events)
    for _ in range(rng.randint(1, 6)):
        if not events:
            break
        e = rng.choice(events)
        roll = rng.random()
        if roll < 0.45 and isinstance(e.get("details"), dict):
            e["details"][rng.choice(DETAIL_FIELDS)] = rng.choice(RULE_VALUES)
        elif roll < 0.75:
            e[rng.choice(RULE_FIELDS)] = rng.choice(RULE_VALUES)
        elif roll < 0.85:
            e.pop(rng.choice(RULE_FIELDS), None)
        elif roll < 0.92:
            events.append(copy.deepcopy(rng.choice(events)))
        else:
            e["details"] = rng.choice([{}, None, [], "x"])
    return events


def run_rules(core, rng, windows, mutants, report):
    from mobius.blue import rules
    for entity, events in windows:
        for n in range(mutants + 1):
            win = events if n == 0 else mutate_window(rng, events)
            ctx = {"entity": entity if rng.random() < 0.9 else rng.choice(["backup01", "10.20.40.99", "siem01"]),
                   "protected_ips": {"10.0.0.1", "10.10.0.1"}, "linux_admins": {"it.admin01", "root"},
                   "expected_fanout": {"backup01", "siem01"},
                   "authorised_scanners": {"10.20.40.99", "198.51.100.77"}}
            disabled = set(rng.sample([r[0] for r in rules.RULES], rng.randint(0, 2)))
            rs = core.rules(win, ctx, disabled)
            report["rule_windows"] += 1
            if rs is native.DEFER:
                report["rule_deferred"] += 1
                continue
            try:
                py = [h.__dict__ for h in rules.evaluate_python(win, ctx, disabled)]
            except Exception as e:  # noqa: BLE001
                py = ("raise", type(e).__name__)
            if py != rs:
                report["mismatches"].append({"rules": entity, "python": py, "rust": rs})
            report["rule_hits"] += len(rs)


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--seeds", type=int, default=6)
    ap.add_argument("--mutants", type=int, default=20)
    ap.add_argument("--seed", type=int, default=418)
    args = ap.parse_args()
    core = native.core()
    if core is None:
        sys.exit("the Rust core is not available (build it: cargo build --release --manifest-path core/Cargo.toml)")
    rng = random.Random(args.seed)
    base_items = corpus(args.seeds)
    pool = [r for _, r in base_items]
    report = {"lines": 0, "deferred": 0, "waf_checks": 0, "waf_deferred": 0, "rule_windows": 0, "rule_deferred": 0,
              "rule_hits": 0, "mismatches": []}
    t0 = time.perf_counter()
    run_parsers(core, base_items, report)
    clean = dict(report)
    for start in range(0, len(base_items), 500):
        chunk = base_items[start:start + 500]
        mutants = [(rng.choice(list(normalize.PARSERS)) if rng.random() < 0.1 else s, mutate(rng, r, pool))
                   for s, r in chunk for _ in range(args.mutants)]
        run_parsers(core, mutants, report)
    run_waf(core, rng, base_items, report)
    run_rules(core, rng, rule_windows(max(2, args.seeds // 2)), max(3, args.mutants // 10), report)
    elapsed = time.perf_counter() - t0
    print(f"corpus lines        {clean['lines']}  (deferred {clean['deferred']})")
    print(f"total parser lines  {report['lines']}  handled by Rust {report['lines'] - report['deferred']}  deferred {report['deferred']}")
    print(f"WAF decisions       {report['waf_checks']}  deferred {report['waf_deferred']}")
    print(f"rule windows        {report['rule_windows']}  deferred {report['rule_deferred']}  hits compared {report['rule_hits']}")
    print(f"mismatches          {len(report['mismatches'])}   ({elapsed:.1f} s)")
    for m in report["mismatches"][:8]:
        print("  MISMATCH", repr(m)[:900])
    sys.exit(1 if report["mismatches"] else 0)


if __name__ == "__main__":
    main()
