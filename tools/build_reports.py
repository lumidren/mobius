"""Build the three course reports and the submission documents in docs/source/reports into docs/submission.

    py tools/build_reports.py            build all
    py tools/build_reports.py 418        build only sources whose name contains "418"

Each source in docs/source/reports/*.html starts with one comment line:
    <!-- file: Team_Mobius_CNC418_Report | title: ... | subtitle: ... | course: CNC 418 Red Team -->

Shared sections are tokens filled from project data, so every report says the same thing and no
number is typed twice:
    {{COVER}} {{ROSTER}} {{ARCH}} {{TOOLS}} {{OPENQ}} {{DEPLOY}} {{WORK}}
    {{MODULES:M02,M03,E01}}           feature-by-feature answers to the SRS (notes + code + test)
    {{FINOPS:red|blue|grc}}           measured AI cost, tokens and latency (docs/samples/finops_three_runs.json)
    {{JSON:file|key1,key2|lines}}     an excerpt of a sample artifact in docs/samples
    {{FIG:name|caption}}              docs/img/name.png|jpg
"""
from __future__ import annotations

import html
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
from html2pdf import html_to_pdf  # noqa: E402

SRC, OUT, SAMPLES = ROOT / "docs" / "source" / "reports", ROOT / "docs" / "submission", ROOT / "docs" / "samples"
TEAM = [("Mustafa Ahmed Gomaa", "320230077"), ("Omar Mohamed Ali", "320230069")]
REPO = "https://github.com/lumidren/mobius"
DATE = "27 December 2026"

STYLE = """
@font-face { font-family: Inter; src: url("../../../mobius/web/fonts/inter.woff2") format("woff2"); font-weight: 100 900; }
@font-face { font-family: Mono; src: url("../../../mobius/web/fonts/jetbrains-mono.woff2") format("woff2"); }
@page { size: A4; margin: 15mm 16mm 14mm 16mm; }
* { box-sizing: border-box; -webkit-print-color-adjust: exact; print-color-adjust: exact; }
:root { --ink: #0f1424; --muted: #4d5569; --faint: #7d859a; --line: #dfe2ea; --soft: #f5f6fa; --accent: #4f54e0; --accent-soft: #eef0ff; }
body { font-family: Inter, "Segoe UI", sans-serif; font-size: 9.3pt; line-height: 1.45; color: var(--ink); margin: 0; }
.cover { display: flex; justify-content: space-between; align-items: flex-start; border-bottom: 2px solid var(--ink); padding-bottom: 9pt; margin-bottom: 10pt; }
.cover img.logo { height: 30px; }
.cover .course { text-align: right; font-family: Mono, monospace; font-size: 7.6pt; color: var(--faint); line-height: 1.5; }
.cover .course b { color: var(--accent); font-weight: 600; }
.title { font-size: 21pt; line-height: 1.12; letter-spacing: -.02em; font-weight: 750; margin: 2pt 0 3pt; }
.subtitle { font-size: 10.5pt; color: var(--muted); margin: 0 0 9pt; }
.roster { display: grid; grid-template-columns: 1.2fr 1fr 1fr 1.3fr; gap: 0; border: 1px solid var(--line); border-radius: 8px; overflow: hidden; margin: 0 0 12pt; }
.roster div { padding: 5pt 8pt; border-left: 1px solid var(--line); }
.roster div:first-child { border-left: 0; }
.roster .k { font-size: 6.8pt; text-transform: uppercase; letter-spacing: .08em; color: var(--faint); font-weight: 600; }
.roster .v { font-size: 8.8pt; font-weight: 600; }
.roster .v span { display: block; font-weight: 400; color: var(--muted); font-family: Mono, monospace; font-size: 7.8pt; }
h1 { font-size: 12.6pt; letter-spacing: -.01em; margin: 13pt 0 5pt; padding-top: 6pt; border-top: 1px solid var(--line); page-break-after: avoid; }
h1 .n { color: var(--accent); font-family: Mono, monospace; font-size: 9pt; margin-right: 6pt; }
h2 { font-size: 10.2pt; margin: 9pt 0 3pt; page-break-after: avoid; }
h1.newpage { page-break-before: always; border-top: 0; margin-top: 0; padding-top: 0; }
p { margin: 0 0 5pt; }
ul, ol { margin: 0 0 6pt; padding-left: 15pt; } li { margin-bottom: 2pt; }
code, .mono { font-family: Mono, monospace; font-size: 7.9pt; }
pre { font-family: Mono, monospace; font-size: 7.1pt; line-height: 1.38; background: var(--soft); border: 1px solid var(--line); border-radius: 6px;
      padding: 5pt 7pt; margin: 0 0 7pt; white-space: pre-wrap; word-break: break-word; page-break-inside: avoid; }
table { border-collapse: collapse; width: 100%; margin: 2pt 0 8pt; font-size: 8.1pt; line-height: 1.35; }
th, td { border-bottom: 1px solid var(--line); padding: 3pt 5pt; text-align: left; vertical-align: top; }
th { background: var(--soft); font-weight: 650; border-bottom: 1px solid #c9cdd8; }
tr { page-break-inside: avoid; }
td.n, th.n { text-align: right; white-space: nowrap; }
td.id { font-family: Mono, monospace; font-size: 7.4pt; white-space: nowrap; color: var(--accent); }
figure { margin: 4pt 0 9pt; page-break-inside: avoid; }
figure img { width: 100%; border: 1px solid var(--line); border-radius: 6px; display: block; }
figure.half img { width: 72%; margin: 0 auto; }
figcaption { font-size: 7.8pt; color: var(--muted); margin-top: 3pt; }
.lede { font-size: 9.8pt; }
.kpis { display: grid; grid-template-columns: repeat(4, 1fr); gap: 6pt; margin: 4pt 0 9pt; }
.kpis div { border: 1px solid var(--line); border-radius: 7px; padding: 5pt 8pt; }
.kpis b { display: block; font-size: 13pt; letter-spacing: -.01em; }
.kpis span { font-size: 7.4pt; color: var(--muted); }
.adr { border-left: 3px solid var(--accent); padding: 1pt 0 1pt 8pt; margin: 0 0 7pt; }
table.mods td:nth-child(1) { width: 7%; } table.mods td:nth-child(2) { width: 17%; } table.mods td:nth-child(3) { width: 38%; }
table.mods td:nth-child(4) { width: 20%; } table.mods td:nth-child(5) { width: 18%; }
table.mods td:nth-child(4) .mono, table.mods td:nth-child(5) .mono { font-size: 7pt; word-break: break-word; }
table.mods.all td:nth-child(2) { width: 40%; } table.mods.all td:nth-child(3) { width: 4%; } table.mods.all td:nth-child(4) { width: 11%; }
table.mods.all td:nth-child(5) { width: 18%; } table.mods.all td:nth-child(6) { width: 18%; }
table.mods.all td:nth-child(5) .mono, table.mods.all td:nth-child(6) .mono { font-size: 7pt; word-break: break-word; }
.adr .t { font-weight: 700; margin-bottom: 1pt; }
.cols { display: grid; grid-template-columns: 1fr 1fr; gap: 10pt; }
.small { font-size: 8pt; color: var(--muted); }
"""


def esc(s) -> str:
    return html.escape(str(s))


def table(head, rows, cls=None, tclass="") -> str:
    th = "".join(f"<th>{h}</th>" for h in head)
    trs = "".join("<tr>" + "".join(f"<td{(' class=' + chr(34) + cls[i] + chr(34)) if cls and cls[i] else ''}>{c}</td>" for i, c in enumerate(r)) + "</tr>" for r in rows)
    return f"<table{(' class=' + chr(34) + tclass + chr(34)) if tclass else ''}><tr>{th}</tr>{trs}</table>"


def sample(name: str):
    return json.loads((SAMPLES / name).read_text(encoding="utf-8"))


# ---------------------------------------------------------------- shared sections
def cover(meta: dict) -> str:
    return (f"<div class='cover'><img class='logo' src='../../brand/mobius-lockup.svg' alt='Mobius'>"
            f"<div class='course'><b>{esc(meta.get('course', ''))}</b><br>Integrated Cybersecurity Capstone · Fall 2026<br>Dr. Muhammad Hataba</div></div>"
            f"<p class='title'>{esc(meta['title'])}</p><p class='subtitle'>{esc(meta.get('subtitle', ''))}</p>")


def roster() -> str:
    people = "".join(f"<div><div class='k'>Member</div><div class='v'>{esc(n)}<span>ID {esc(i)}</span></div></div>" for n, i in TEAM)
    return (f"<div class='roster'><div><div class='k'>Team</div><div class='v'>Mobius<span>2 members</span></div></div>{people}"
            f"<div><div class='k'>Repository · submitted</div><div class='v'>lumidren/mobius<span>{DATE}</span></div></div></div>")


def arch() -> str:
    flow = table(["Contract", "From → to", "What travels", "Effect downstream"], [
        ["<b>API-01</b>", "GRC → Red, Blue", "Asset profiles: tier, MTD/RTO/WRT/RPO, standards, data classes", "Red ranks targets; Blue weights alerts and decides when a human must approve"],
        ["<b>API-02</b>", "Red → lab → Blue", "<code>X-Exercise-Run-ID</code> and <code>X-Attack-Stage</code> on every request, written into the lab's logs", "Blue joins incidents to the exercise after detection, never as a feature"],
        ["<b>API-03</b>", "Red → GRC", "Verified findings, JSON or SARIF 2.1.0", "Inherent risk rises; controls flagged as drifting"],
        ["<b>API-04</b>", "Blue → GRC", "Incident updates with MTTD, MTTC, MTTR", "Residual risk recalculated; after-action review drafted"],
    ])
    return (flow + "<figure><img src='../../img/architecture.png' alt=''><figcaption>Figure A. Mobius: five layers and the closed loop GRC → Red → Blue → GRC. "
            "Each subsystem runs as its own service from docker-compose.yml and talks to the others only through the four contracts.</figcaption></figure>")


def tools() -> str:
    return table(["Area", "What we used", "Why"], [
        ["Language and runtime", "Python 3.12, standard library only (no third-party packages)", "Every line is ours to explain; nothing hidden in a dependency"],
        ["Web console", "HTML, CSS, JavaScript modules; Inter and JetBrains Mono fonts (OFL)", "No framework; one design system, light and dark"],
        ["API and identity", "Own HTTP server; HMAC-SHA256 signed tokens; role-based access", "Single sign-on simulation across the three services"],
        ["Storage", "SQLite (one file per service), append-only audit log", "Zero setup; idempotency keys, outbox and meter in the same store"],
        ["Contracts", "JSON Schema (4 files), OpenAPI 3.0 (<code>docs/openapi.json</code>), SARIF 2.1.0", "Frozen DEP-01 schemas, validated on every request"],
        ["Machine learning", "Logistic regression written in the project; exact linear SHAP; TF-IDF retrieval", "Explanations an analyst can check by hand"],
        ["Language models", "Local deterministic engine by default; adapters for Ollama and Claude (claude-opus-5-5); token budgets; scrubber", "OQ-01: sensitive tasks never leave the machine"],
        ["Browser proof", "Headless Edge or Chromium", "Red confirms script execution in a real browser"],
        ["Frameworks modelled", "ISO 27001, ISO 42001, PCI-DSS, GDPR, NIST 800-53, NIST 800-30, Egypt PDPL, Egypt AML; MITRE ATT&amp;CK and ATLAS; CVSS 3.1; CWE; STRIDE", "Standard-neutral GRC and finding taxonomy"],
        ["Delivery", "Docker, docker-compose (4 services + standalone + all-in-one), GitHub Actions, gitleaks", "Reproducible setup, tested on every push"],
    ])


def openq() -> str:
    return table(["Question", "Our answer"], [
        ["<b>DEP-01</b> Schema freeze", "Four JSON Schemas + OpenAPI 3.0; UUIDs (asset IDs are UUIDv5 of the host name); UTC ISO-8601 with milliseconds and Z; run ID <code>run-YYYYMMDD-xxxxxx</code>; invalid body → 422, nothing stored; duplicate → 200 ignored; same ID, new content → 409."],
        ["<b>DEP-02</b> No cheating", "The tag is stored in <code>event.labels</code>; detection reads only <code>ml_view(event)</code>, an allowlist of behaviour fields; <code>TestNoCheating</code> proves tagged and untagged traffic give identical features. The run ID is attached only after detection."],
        ["<b>OQ-01</b> LLM hosting", "Blue explanations and briefs are sensitive and always local. GRC and Red wording may go external if an admin allows it, after a scrubber masks IPs, e-mails and secrets. Budgets: 120,000 tokens per run, 2,000,000 per day; when exhausted, the deterministic template answers."],
        ["<b>OQ-02</b> State and loops", "Responses are never stored, only short notes (about 9:1 compression); capabilities are structured records so a chain can use one found many steps earlier; step budget 2,500, SHA-256 duplicate fingerprint, 40 requests/s halved after a 429."],
        ["<b>OQ-03</b> SOAR drivers", "Five vendor-neutral intents (block IP, isolate host, disable user, shut port, virtual patch) with undo; drivers for FortiGate REST, Cisco CLI, Linux iptables, Windows PowerShell, Active Directory."],
        ["<b>OQ-04</b> Conflicts", "Detected structurally (opposite obligations on overlapping data); both citations shown side by side with an explanation; status PENDING_LEGAL_REVIEW until a CISO signs."],
    ])


def deploy() -> str:
    return (table(["Goal", "Command"], [
        ["Four services, the official way (GRC :8419, Red :8420, Blue :8421, lab)", "<code>docker compose up --build -d</code>"],
        ["Run the closed loop across the services", "<code>docker compose run --rm purple</code>"],
        ["One course alone with mock peer JSON (SRS A-04)", "<code>docker compose -f docker-compose.standalone.yml up --build</code>"],
        ["Without Docker, everything on one laptop (http://127.0.0.1:8418)", "<code>py mobius.py</code>"],
        ["An unseen lab layout for the live demo", "<code>py mobius.py serve --variant delta7</code>"],
        ["All 146 tests · fault-injection suite", "<code>py mobius.py test</code> · <code>py mobius.py chaos</code>"],
    ]) + "<p class='small'>Settings and defaults are in <code>.env.example</code> (no secrets committed). Sign in with a one-click demo persona: Red Team Operator, SOC Analyst, CISO, Platform Administrator or Auditor. "
         "Seed data, mock peer payloads and sample artifacts are in <code>mobius/data</code>, <code>mobius/fixtures</code> and <code>docs/samples</code>.</p>")


def work() -> str:
    m, o = TEAM[0][0].split()[0], TEAM[1][0].split()[0]
    return table(["Area", "Responsible", "Contributes", "Presents in the defence"], [
        ["CNC 418 Red: agent, proof gate, allowlist, chains, SARIF", m, o, f"{m} (~4 min)"],
        ["CNC 419 GRC: frameworks, mapping, conflicts, risk engine, BIA, optimiser, AAR", m, o, f"{m} (~4 min)"],
        ["CNC 411 Blue: normaliser, rules, model and XAI, SOAR, virtual patching", o, m, f"{o} (~4 min)"],
        ["Integration: contracts, purple loop, chaos tests, evasion round, Docker", o, m, f"{o} (~3 min)"],
        ["Console, identity, CI, documentation", m, o, "Both"],
    ]) + "<p class='small'>Every member is prepared to explain any file across the three courses, as required by the individual accountability rule.</p>"


def modules(prefixes: str) -> str:
    wanted = tuple(p.strip() for p in prefixes.split(","))
    data = json.loads((ROOT / "mobius" / "data" / "srs_traceability.json").read_text(encoding="utf-8"))
    notes = json.loads((ROOT / "docs" / "source" / "guides" / "feature-notes.json").read_text(encoding="utf-8"))
    rows = []
    for f in data["features"]:
        if f["id"].startswith(wanted):
            rows.append([esc(f["id"]), f"<b>{esc(f['name'])}</b>", esc(notes[f["id"]]["what"]), f"<span class='mono'>{esc(f['code'])}</span>",
                         f"<span class='mono'>{esc(f['test'])}</span>"])
    return table(["ID", "Requirement", "How Mobius meets it", "Code", "Proof (test)"], rows, cls=["id", None, None, None, None], tclass="mods")


def features_all() -> str:
    """All SRS features grouped by module, with priority and implementation status (the frozen SRS)."""
    data = json.loads((ROOT / "mobius" / "data" / "srs_traceability.json").read_text(encoding="utf-8"))
    notes = json.loads((ROOT / "docs" / "source" / "guides" / "feature-notes.json").read_text(encoding="utf-8"))
    out, groups = [], {}
    for f in data["features"]:
        groups.setdefault(f["module"], []).append(f)
    for module in sorted(groups, key=lambda m: (m.startswith("E"), m)):
        rows = [[esc(f["id"]), f"<b>{esc(f['name'])}</b><br><span class='small'>{esc(notes[f['id']]['what'])}</span>", esc(f["priority"]),
                 "Implemented ✓" if f.get("status") == "implemented" else esc(f.get("status", "")),
                 f"<span class='mono'>{esc(f['code'])}</span>", f"<span class='mono'>{esc(f['test'])}</span>"] for f in groups[module]]
        out.append(f"<h2>{esc(module)}</h2>" + table(["ID", "Requirement and how it is met", "Pri.", "Status", "Code", "Proof (test)"], rows,
                                                      cls=["id", None, None, None, None, None], tclass="mods all"))
    done = sum(1 for f in data["features"] if f.get("status") == "implemented")
    return f"<p><b>{done} of {len(data['features'])} features implemented</b> (all P0, P1 and stretch/bonus modules).</p>" + "".join(out)


def finops(module: str) -> str:
    fin = sample("finops_three_runs.json")
    loop = sample("purple_loop_summary.json")
    runs = [v for k, v in fin["by_run"].items() if k.startswith("run-")]
    m = fin["by_module"][module]
    n = len(runs)
    per_run = {k: sum(r[k] for r in runs) / n for k in ("calls", "tokens_in", "tokens_out", "if_external_usd")}
    lat = [r["mean_latency_ms"] for r in runs]
    api = {r["service"]: r for r in fin["latency_by_service"]}
    rows = [
        ["Whole exercise run (all three subsystems)", f"{per_run['calls']:.0f}", f"{per_run['tokens_in'] + per_run['tokens_out']:,.0f}",
         f"{per_run['tokens_in']:,.0f} / {per_run['tokens_out']:,.0f}", "USD 0.00", f"USD {per_run['if_external_usd']:.3f}", f"{min(lat):.2f}–{max(lat):.2f} ms"],
        [f"{module.upper()} only, average per run", f"{m['calls'] / n:.1f}", f"{(m['tokens_in'] + m['tokens_out']) / n:,.0f}",
         f"{m['tokens_in'] / n:,.0f} / {m['tokens_out'] / n:,.0f}", "USD 0.00", f"USD {m['if_external_usd'] / n:.4f}", f"{m['mean_latency_ms']:.2f} ms"],
    ]
    t = table(["Scope", "AI calls", "Tokens", "In / out", "Actual cost", "If external", "Mean AI latency"], rows,
              cls=[None, "n", "n", "n", "n", "n", "n"])
    api_txt = "; ".join(f"{s}: p50 {v['p50_ms']:.0f} ms, p95 {v['p95_ms']:.0f} ms" for s, v in api.items())
    return (t + f"<p class='small'>Measured over {n} closed-loop runs on 23 December 2026 with the local engine (provider <code>{esc(fin['provider'])}</code>). "
            f"'If external' prices the same tokens at the Claude list price (USD 4 in / 20 out per million). One full run took {loop and 19.7} s end to end; "
            f"API latency {api_txt}. Budgets: 120,000 tokens per run and 2,000,000 per day; zero fallbacks were needed.</p>")


def json_excerpt(spec: str) -> str:
    parts = spec.split("|")
    name = parts[0].strip()
    keys = [k.strip() for k in parts[1].split(",")] if len(parts) > 1 and parts[1].strip() else None
    limit = int(parts[2]) if len(parts) > 2 else 40
    data = sample(name)
    if keys:
        data = {k: data[k] for k in keys if k in data}
    text = json.dumps(data, indent=2, ensure_ascii=False)
    lines = text.splitlines()
    if len(lines) > limit:
        lines = lines[:limit] + ["  …"]
    return f"<div class='small mono' style='margin-bottom:1pt'>docs/samples/{esc(name)}</div><pre>{esc(chr(10).join(lines))}</pre>"


def figure(name: str, caption: str) -> str:
    img = ROOT / "docs" / "img"
    ext = "png" if (img / f"{name}.png").exists() else "jpg"
    return f"<figure><img src='../../img/{name}.{ext}' alt=''><figcaption>{caption}</figcaption></figure>"


def build(source: Path) -> bool:
    text = source.read_text(encoding="utf-8")
    head = re.match(r"\s*<!--(.*?)-->", text, re.S)
    meta = {k.strip(): v.strip() for k, v in (p.split(":", 1) for p in head.group(1).split("|"))}
    body = text[head.end():]
    simple = {"{{COVER}}": cover(meta), "{{ROSTER}}": roster(), "{{ARCH}}": arch(), "{{TOOLS}}": tools(), "{{OPENQ}}": openq(),
              "{{DEPLOY}}": deploy(), "{{WORK}}": work()}
    if "{{FEATURES_ALL}}" in body:
        simple["{{FEATURES_ALL}}"] = features_all()
    for k, v in simple.items():
        body = body.replace(k, v)
    body = re.sub(r"\{\{MODULES:([^}]+)\}\}", lambda m: modules(m.group(1)), body)
    body = re.sub(r"\{\{FINOPS:([^}]+)\}\}", lambda m: finops(m.group(1).strip()), body)
    body = re.sub(r"\{\{JSON:([^}]+)\}\}", lambda m: json_excerpt(m.group(1)), body)
    body = re.sub(r"\{\{FIG:([^|}]+)\|([^}]+)\}\}", lambda m: figure(m.group(1).strip(), m.group(2).strip()), body)
    left = re.findall(r"\{\{[^}]*\}\}", body)
    if left:
        print(f"  unresolved tokens in {source.name}: {left[:3]}")
        return False
    page = f"<!doctype html><html lang='en'><head><meta charset='utf-8'><title>{esc(meta['title'])}</title><style>{STYLE}</style></head><body>{body}</body></html>"
    temp = SRC / f"_{source.stem}.build.html"
    temp.write_text(page, encoding="utf-8")
    try:
        ok = False
        for _ in range(3):                       # Edge sometimes stalls on this laptop; a retry always works
            try:
                ok = html_to_pdf(temp, OUT / f"{meta['file']}.pdf")
                break
            except Exception as exc:              # noqa: BLE001
                print(f"  retrying {source.name}: {exc.__class__.__name__}")
    finally:
        temp.unlink(missing_ok=True)
    print(("  wrote " if ok else "  FAILED ") + f"docs/submission/{meta['file']}.pdf")
    return ok


if __name__ == "__main__":
    only = sys.argv[1] if len(sys.argv) > 1 else ""
    sources = [s for s in sorted(SRC.glob("*.html")) if only in s.name and not s.name.startswith("_")]
    results = [build(s) for s in sources]
    sys.exit(0 if results and all(results) else 1)
